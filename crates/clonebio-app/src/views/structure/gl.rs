//! The OpenGL renderer of the structure viewer, drawn from an egui `PaintCallback` on eframe's glow context.
//!
//! The scene is drawn into an off-screen multisampled framebuffer (4x anti-aliasing), resolved into a texture, and that texture is drawn
//! into the canvas rectangle. The same path renders a PNG at any size (a second off-screen target). Atoms are ray-cast sphere
//! impostors (one instanced quad each; the fragment shader writes exact depth), bonds are instanced 12-sided cylinders, cartoon and surface
//! are triangle meshes, thin lines are GL lines. Lighting is a key light and a fill light with a hemispheric ambient term and
//! depth cueing (fog toward the background); there is no ambient-occlusion pass.
use eframe::egui;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex};

/// Vertex data of the scene, rebuilt by the view whenever something visible changes.
#[derive(Default, Clone)]
pub struct SceneGeom {
    /// per sphere: x y z radius r g b (7 floats)
    pub spheres: Vec<f32>,
    /// per stick: x0 y0 z0 radius x1 y1 z1 pad r0 g0 b0 r1 g1 b1 (14 floats)
    pub sticks: Vec<f32>,
    /// per line vertex: x y z r g b (6 floats), drawn as GL_LINES
    pub lines: Vec<f32>,
    /// opaque mesh vertices: x y z nx ny nz r g b (9 floats) and indices
    pub mesh_v: Vec<f32>,
    pub mesh_i: Vec<u32>,
    /// translucent-capable surface mesh, same layout
    pub surf_v: Vec<f32>,
    pub surf_i: Vec<u32>,
}

/// Everything about how to draw one frame.
#[derive(Clone, Debug)]
pub struct Frame {
    pub view: [f32; 16],
    pub proj: [f32; 16],
    pub bg: [f32; 3],
    pub ortho: bool,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_strength: f32,
    pub ambient: f32,
    pub diffuse: f32,
    pub specular: f32,
    pub shininess: f32,
    pub surf_alpha: f32,
    pub line_width: f32,
}

pub struct CaptureReq { pub w: u32, pub h: u32, pub frame: Frame }
pub type Captured = Result<(u32, u32, Vec<u8>), String>;

struct Target { w: i32, h: i32, msaa: glow::Framebuffer, rb_c: glow::Renderbuffer, rb_d: glow::Renderbuffer, res: glow::Framebuffer, tex: glow::Texture }

struct Progs { sphere: glow::Program, stick: glow::Program, mesh: glow::Program, line: glow::Program, blit: glow::Program }

struct Buf { vao: glow::VertexArray, vbo: glow::Buffer, ibo: Option<glow::Buffer>, n: i32 }

/// Shared between the view (which fills `pending` and the frame) and the paint callback (which owns the GL objects).
#[derive(Default)]
pub struct Gpu {
    gl: Option<Arc<glow::Context>>,
    progs: Option<Progs>,
    pub error: String,
    quad: Option<Buf>, cyl: Option<Buf>,
    spheres: Option<(glow::VertexArray, glow::Buffer, i32)>,
    sticks: Option<(glow::VertexArray, glow::Buffer, i32)>,
    lines: Option<Buf>, mesh: Option<Buf>, surf: Option<Buf>,
    target: Option<Target>,
    pub pending: Option<SceneGeom>,
    pub frame: Option<Frame>,
    pub capture: Option<CaptureReq>,
    pub captured: Option<Captured>,
    pub dirty: bool,
    pub frames_drawn: u64,
    pub info: String,
}

pub type Shared = Arc<Mutex<Gpu>>;

const COMMON: &str = r#"
uniform float u_ortho; uniform vec3 u_bg; uniform vec3 u_fog; uniform vec4 u_light; uniform vec2 u_spec;
vec3 shade(vec3 n, vec3 p, vec3 base) {
  vec3 L1 = normalize(vec3(-0.35, 0.55, 0.75)); vec3 L2 = normalize(vec3(0.65, -0.25, 0.45));
  vec3 V = u_ortho > 0.5 ? vec3(0.0, 0.0, 1.0) : normalize(-p);
  float d1 = max(dot(n, L1), 0.0); float d2 = max(dot(n, L2), 0.0);
  float hemi = 0.55 + 0.45 * n.y;
  vec3 c = base * (u_light.x * hemi + u_light.y * d1 + 0.22 * d2);
  vec3 H = normalize(L1 + V);
  c += vec3(u_light.z * pow(max(dot(n, H), 0.0), u_spec.x) * step(0.0001, d1));
  float f = clamp((-p.z - u_fog.x) / max(u_fog.y - u_fog.x, 0.001), 0.0, 1.0) * u_fog.z;
  return mix(c, u_bg, f);
}
"#;

fn head(es: bool) -> &'static str { if es { "#version 300 es\nprecision highp float;\nprecision highp int;\n" } else { "#version 330 core\n" } }

fn sphere_vs() -> String { r#"
layout(location=0) in vec2 corner; layout(location=1) in vec4 i_ctr; layout(location=2) in vec3 i_col;
uniform mat4 u_view; uniform mat4 u_proj;
out vec3 v_c; out float v_r; out vec3 v_col; out vec3 v_p;
void main() {
  vec4 c = u_view * vec4(i_ctr.xyz, 1.0); float r = i_ctr.w; float k = 1.0;
  if (u_ortho < 0.5) { float d = length(c.xyz); k = min(d / sqrt(max(d * d - r * r, 1e-3)), 6.0); }
  vec3 p = c.xyz + vec3(corner * r * k * 1.08, 0.0);
  gl_Position = u_proj * vec4(p, 1.0);
  v_c = c.xyz; v_r = r; v_col = i_col; v_p = p;
}"#.into() }
fn sphere_fs() -> String { r#"
in vec3 v_c; in float v_r; in vec3 v_col; in vec3 v_p; uniform mat4 u_proj; out vec4 o;
void main() {
  vec3 ro = u_ortho > 0.5 ? vec3(v_p.xy, 0.0) : vec3(0.0); vec3 rd = u_ortho > 0.5 ? vec3(0.0, 0.0, -1.0) : normalize(v_p);
  vec3 oc = ro - v_c; float b = dot(oc, rd); float cc = dot(oc, oc) - v_r * v_r; float disc = b * b - cc;
  if (disc < 0.0) discard;
  float t = -b - sqrt(disc); vec3 hit = ro + rd * t; vec3 n = normalize(hit - v_c);
  vec4 clip = u_proj * vec4(hit, 1.0); gl_FragDepth = clamp((clip.z / clip.w) * 0.5 + 0.5, 0.0, 1.0);
  o = vec4(shade(n, hit, v_col), 1.0);
}"#.into() }
fn stick_vs() -> String { r#"
layout(location=0) in vec3 a; layout(location=1) in vec4 i_p0; layout(location=2) in vec4 i_p1; layout(location=3) in vec3 i_c0; layout(location=4) in vec3 i_c1;
uniform mat4 u_view; uniform mat4 u_proj;
out vec3 v_n; out vec3 v_p; out vec3 v_col;
void main() {
  vec3 p0 = (u_view * vec4(i_p0.xyz, 1.0)).xyz; vec3 p1 = (u_view * vec4(i_p1.xyz, 1.0)).xyz;
  vec3 ax = p1 - p0; float len = max(length(ax), 1e-5); vec3 e = ax / len;
  vec3 up = abs(e.z) < 0.9 ? vec3(0.0, 0.0, 1.0) : vec3(1.0, 0.0, 0.0);
  vec3 u = normalize(cross(e, up)); vec3 v = cross(e, u);
  vec3 radial = u * a.x + v * a.y;
  vec3 p = p0 + ax * a.z + radial * i_p0.w;
  gl_Position = u_proj * vec4(p, 1.0);
  v_n = radial; v_p = p; v_col = a.z < 0.5 ? i_c0 : i_c1;
}"#.into() }
fn lit_fs() -> String { r#"
in vec3 v_n; in vec3 v_p; in vec3 v_col; out vec4 o; uniform float u_alpha;
void main() {
  vec3 n = normalize(v_n); vec3 V = u_ortho > 0.5 ? vec3(0.0, 0.0, 1.0) : normalize(-v_p);
  if (dot(n, V) < 0.0) n = -n;
  o = vec4(shade(n, v_p, v_col), u_alpha);
}"#.into() }
fn mesh_vs() -> String { r#"
layout(location=0) in vec3 a_p; layout(location=1) in vec3 a_n; layout(location=2) in vec3 a_c;
uniform mat4 u_view; uniform mat4 u_proj;
out vec3 v_n; out vec3 v_p; out vec3 v_col;
void main() { vec4 p = u_view * vec4(a_p, 1.0); gl_Position = u_proj * p; v_p = p.xyz; v_n = mat3(u_view) * a_n; v_col = a_c; }"#.into() }
fn line_vs() -> String { r#"
layout(location=0) in vec3 a_p; layout(location=1) in vec3 a_c;
uniform mat4 u_view; uniform mat4 u_proj; out vec3 v_col; out vec3 v_p;
void main() { vec4 p = u_view * vec4(a_p, 1.0); gl_Position = u_proj * p; v_p = p.xyz; v_col = a_c; }"#.into() }
fn line_fs() -> String { r#"
in vec3 v_col; in vec3 v_p; out vec4 o;
void main() { float f = clamp((-v_p.z - u_fog.x) / max(u_fog.y - u_fog.x, 0.001), 0.0, 1.0) * u_fog.z; o = vec4(mix(v_col, u_bg, f), 1.0); }"#.into() }
const BLIT_VS: &str = "const vec2 P[3] = vec2[3](vec2(-1.0,-1.0), vec2(3.0,-1.0), vec2(-1.0,3.0)); out vec2 uv; void main(){ vec2 p = P[gl_VertexID]; uv = p*0.5+0.5; gl_Position = vec4(p,0.0,1.0);} ";
const BLIT_FS: &str = "in vec2 uv; uniform sampler2D tex; out vec4 o; void main(){ o = texture(tex, uv); }";

unsafe fn compile(gl: &glow::Context, es: bool, vs: &str, fs: &str, common_fs: bool) -> Result<glow::Program, String> {
    let p = gl.create_program()?;
    let mut sh = vec![];
    for (kind, src) in [(glow::VERTEX_SHADER, format!("{}{}{}", head(es), COMMON, vs)), (glow::FRAGMENT_SHADER, format!("{}{}{}", head(es), if common_fs { COMMON } else { "" }, fs))] {
        // vertex shaders also use the common block (u_ortho, u_fog ...), harmless when unused
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, &src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) { return Err(format!("shader: {}", gl.get_shader_info_log(s))) }
        gl.attach_shader(p, s);
        sh.push(s);
    }
    gl.link_program(p);
    if !gl.get_program_link_status(p) { return Err(format!("link: {}", gl.get_program_info_log(p))) }
    for s in sh { gl.detach_shader(p, s); gl.delete_shader(s); }
    Ok(p)
}

fn bytes<T>(v: &[T]) -> &[u8] { unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) } }

unsafe fn upload_static(gl: &glow::Context, data: &[f32]) -> glow::Buffer {
    let b = gl.create_buffer().unwrap();
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(b));
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(data), glow::STATIC_DRAW);
    b
}

impl Gpu {
    fn init(&mut self, gl: &Arc<glow::Context>) {
        if self.gl.is_some() || !self.error.is_empty() { return }
        let ver = unsafe { gl.get_parameter_string(glow::SHADING_LANGUAGE_VERSION) };
        let es = ver.contains("ES");
        let nums: Vec<u32> = ver.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).take(2).filter_map(|x| x.parse().ok()).collect();
        let (maj, min) = (nums.first().copied().unwrap_or(0), nums.get(1).copied().unwrap_or(0));
        if (!es && (maj, min) < (3, 3)) || (es && maj < 3) { self.error = format!("The 3D viewer needs OpenGL 3.3 (this computer reports GLSL {ver})."); return }
        let r = unsafe { (|| -> Result<(Progs, Buf, Buf), String> {
            let sphere = compile(gl, es, &sphere_vs(), &sphere_fs(), true)?;
            let stick = compile(gl, es, &stick_vs(), &lit_fs(), true)?;
            let mesh = compile(gl, es, &mesh_vs(), &lit_fs(), true)?;
            let line = compile(gl, es, &line_vs(), &line_fs(), true)?;
            let blit = compile(gl, es, BLIT_VS, BLIT_FS, false)?;
            // quad for sphere impostors
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));
            let vbo = upload_static(gl, &[-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0]);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            let quad = Buf { vao, vbo, ibo: None, n: 4 };
            // unit cylinder: 12 sides, vertices (cos, sin, t)
            let sides = 12;
            let mut v = vec![]; let mut idx: Vec<u32> = vec![];
            for t in [0.0f32, 1.0] { for s in 0..sides { let a = std::f32::consts::TAU * s as f32 / sides as f32; v.extend_from_slice(&[a.cos(), a.sin(), t]); } }
            for s in 0..sides as u32 { let n = (s + 1) % sides as u32; let sd = sides as u32; idx.extend_from_slice(&[s, n, s + sd, n, n + sd, s + sd]); }
            let cvao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(cvao));
            let cvbo = upload_static(gl, &v);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
            let cibo = gl.create_buffer()?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(cibo));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&idx), glow::STATIC_DRAW);
            let cyl = Buf { vao: cvao, vbo: cvbo, ibo: Some(cibo), n: idx.len() as i32 };
            gl.bind_vertex_array(None);
            Ok((Progs { sphere, stick, mesh, line, blit }, quad, cyl))
        })() };
        match r {
            Ok((p, q, c)) => { self.progs = Some(p); self.quad = Some(q); self.cyl = Some(c); self.gl = Some(gl.clone()); self.info = format!("{} / {}", unsafe { gl.get_parameter_string(glow::RENDERER) }, unsafe { gl.get_parameter_string(glow::VERSION) }); }
            Err(e) => self.error = e,
        }
    }

    unsafe fn upload(&mut self, g: SceneGeom) {
        let gl = self.gl.clone().unwrap();
        let gl = &*gl;
        // instanced sphere buffer: attrib1 = vec4 (xyz r), attrib2 = vec3 color, stride 28
        let inst = |old: Option<(glow::VertexArray, glow::Buffer, i32)>, data: &[f32], build: &dyn Fn(&glow::Context, glow::VertexArray, glow::Buffer, u32)| -> Option<(glow::VertexArray, glow::Buffer, i32)> {
            if let Some((v, b, _)) = old { gl.delete_vertex_array(v); gl.delete_buffer(b); }
            if data.is_empty() { return None }
            let vao = gl.create_vertex_array().ok()?;
            let vbo = gl.create_buffer().ok()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(data), glow::STATIC_DRAW);
            build(gl, vao, vbo, 0);
            Some((vao, vbo, 0))
        };
        let q = self.quad.as_ref().unwrap().vbo;
        let sph = inst(self.spheres.take(), &g.spheres, &|gl, _, _, _| {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(q));
            gl.enable_vertex_attrib_array(0); gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
        });
        // the closure above bound the quad; re-bind the instance buffer and set attribs 1,2 (done below with explicit buffers)
        if let Some((vao, vbo, _)) = sph {
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(q));
            gl.enable_vertex_attrib_array(0); gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.enable_vertex_attrib_array(1); gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, 28, 0); gl.vertex_attrib_divisor(1, 1);
            gl.enable_vertex_attrib_array(2); gl.vertex_attrib_pointer_f32(2, 3, glow::FLOAT, false, 28, 16); gl.vertex_attrib_divisor(2, 1);
            self.spheres = Some((vao, vbo, (g.spheres.len() / 7) as i32));
        }
        let cy = self.cyl.as_ref().unwrap().vbo;
        let cib = self.cyl.as_ref().unwrap().ibo;
        let stk = inst(self.sticks.take(), &g.sticks, &|_, _, _, _| {});
        if let Some((vao, vbo, _)) = stk {
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(cy));
            gl.enable_vertex_attrib_array(0); gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, cib);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.enable_vertex_attrib_array(1); gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, 56, 0); gl.vertex_attrib_divisor(1, 1);
            gl.enable_vertex_attrib_array(2); gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, 56, 16); gl.vertex_attrib_divisor(2, 1);
            gl.enable_vertex_attrib_array(3); gl.vertex_attrib_pointer_f32(3, 3, glow::FLOAT, false, 56, 32); gl.vertex_attrib_divisor(3, 1);
            gl.enable_vertex_attrib_array(4); gl.vertex_attrib_pointer_f32(4, 3, glow::FLOAT, false, 56, 44); gl.vertex_attrib_divisor(4, 1);
            self.sticks = Some((vao, vbo, (g.sticks.len() / 14) as i32));
        }
        let free = |b: Option<Buf>| { if let Some(b) = b { gl.delete_vertex_array(b.vao); gl.delete_buffer(b.vbo); if let Some(i) = b.ibo { gl.delete_buffer(i) } } };
        free(self.lines.take()); free(self.mesh.take()); free(self.surf.take());
        let tri = |v: &[f32], i: &[u32]| -> Option<Buf> {
            if i.is_empty() { return None }
            let vao = gl.create_vertex_array().ok()?; let vbo = gl.create_buffer().ok()?; let ibo = gl.create_buffer().ok()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo)); gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(v), glow::STATIC_DRAW);
            for (loc, off) in [(0u32, 0i32), (1, 12), (2, 24)] { gl.enable_vertex_attrib_array(loc); gl.vertex_attrib_pointer_f32(loc, 3, glow::FLOAT, false, 36, off); }
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ibo)); gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(i), glow::STATIC_DRAW);
            Some(Buf { vao, vbo, ibo: Some(ibo), n: i.len() as i32 })
        };
        self.mesh = tri(&g.mesh_v, &g.mesh_i);
        self.surf = tri(&g.surf_v, &g.surf_i);
        if !g.lines.is_empty() {
            let vao = gl.create_vertex_array().unwrap(); let vbo = gl.create_buffer().unwrap();
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo)); gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&g.lines), glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0); gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 24, 0);
            gl.enable_vertex_attrib_array(1); gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, 24, 12);
            self.lines = Some(Buf { vao, vbo, ibo: None, n: (g.lines.len() / 6) as i32 });
        }
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        self.dirty = true;
    }

    unsafe fn make_target(&self, w: i32, h: i32, samples: i32) -> Result<Target, String> {
        let gl = self.gl.as_ref().unwrap();
        let msaa = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(msaa));
        let rb_c = gl.create_renderbuffer()?;
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb_c));
        gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, samples, glow::RGBA8, w, h);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(rb_c));
        let rb_d = gl.create_renderbuffer()?;
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb_d));
        gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, samples, glow::DEPTH_COMPONENT24, w, h);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(rb_d));
        let ok1 = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        let res = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(res));
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        let ok2 = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        let t = Target { w, h, msaa, rb_c, rb_d, res, tex };
        if !(ok1 && ok2) { self.free_target(&t); return Err("The graphics driver could not make an off-screen image of this size.".into()) }
        Ok(t)
    }
    unsafe fn free_target(&self, t: &Target) {
        let gl = self.gl.as_ref().unwrap();
        gl.delete_framebuffer(t.msaa); gl.delete_framebuffer(t.res); gl.delete_renderbuffer(t.rb_c); gl.delete_renderbuffer(t.rb_d); gl.delete_texture(t.tex);
    }

    unsafe fn draw_scene(&self, t: &Target, f: &Frame) {
        let gl = self.gl.as_ref().unwrap();
        let p = self.progs.as_ref().unwrap();
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.msaa));
        gl.viewport(0, 0, t.w, t.h);
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::CULL_FACE);
        gl.enable(glow::DEPTH_TEST);
        gl.depth_func(glow::LEQUAL);
        gl.depth_mask(true);
        gl.disable(glow::BLEND);
        gl.clear_color(f.bg[0], f.bg[1], f.bg[2], 1.0);
        gl.clear_depth_f32(1.0);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        let common = |prog: glow::Program| {
            gl.use_program(Some(prog));
            let u = |n: &str| gl.get_uniform_location(prog, n);
            gl.uniform_matrix_4_f32_slice(u("u_view").as_ref(), false, &f.view);
            gl.uniform_matrix_4_f32_slice(u("u_proj").as_ref(), false, &f.proj);
            gl.uniform_1_f32(u("u_ortho").as_ref(), if f.ortho { 1.0 } else { 0.0 });
            gl.uniform_3_f32(u("u_bg").as_ref(), f.bg[0], f.bg[1], f.bg[2]);
            gl.uniform_3_f32(u("u_fog").as_ref(), f.fog_start, f.fog_end, f.fog_strength);
            gl.uniform_4_f32(u("u_light").as_ref(), f.ambient, f.diffuse, f.specular, 0.0);
            gl.uniform_2_f32(u("u_spec").as_ref(), f.shininess, 0.0);
            gl.uniform_1_f32(u("u_alpha").as_ref(), 1.0);
        };
        if let Some((vao, _, n)) = &self.spheres { common(p.sphere); gl.bind_vertex_array(Some(*vao)); gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, *n); }
        if let (Some((vao, _, n)), Some(c)) = (&self.sticks, &self.cyl) { common(p.stick); gl.bind_vertex_array(Some(*vao)); gl.draw_elements_instanced(glow::TRIANGLES, c.n, glow::UNSIGNED_INT, 0, *n); }
        if let Some(m) = &self.mesh { common(p.mesh); gl.bind_vertex_array(Some(m.vao)); gl.draw_elements(glow::TRIANGLES, m.n, glow::UNSIGNED_INT, 0); }
        if let Some(l) = &self.lines { common(p.line); gl.line_width(f.line_width.max(1.0)); gl.bind_vertex_array(Some(l.vao)); gl.draw_arrays(glow::LINES, 0, l.n); }
        if let Some(m) = &self.surf {
            common(p.mesh);
            let pr = p.mesh;
            gl.uniform_1_f32(gl.get_uniform_location(pr, "u_alpha").as_ref(), f.surf_alpha);
            if f.surf_alpha < 0.999 { gl.enable(glow::BLEND); gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA); gl.depth_mask(false); }
            gl.bind_vertex_array(Some(m.vao)); gl.draw_elements(glow::TRIANGLES, m.n, glow::UNSIGNED_INT, 0);
            gl.depth_mask(true); gl.disable(glow::BLEND);
        }
        gl.bind_vertex_array(None);
        gl.use_program(None);
        // resolve
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(t.msaa));
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(t.res));
        gl.blit_framebuffer(0, 0, t.w, t.h, 0, 0, t.w, t.h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    }

    fn render(&mut self, info: &egui::PaintCallbackInfo) {
        let Some(gl) = self.gl.clone() else { return };
        let gl = &*gl;
        if let Some(g) = self.pending.take() { unsafe { self.upload(g) } }
        let Some(frame) = self.frame.clone() else { return };
        let vp = info.viewport_in_pixels();
        let (w, h) = (vp.width_px.max(1), vp.height_px.max(1));
        unsafe {
            let max_rb = gl.get_parameter_i32(glow::MAX_RENDERBUFFER_SIZE).max(1024);
            let max_samples = gl.get_parameter_i32(glow::MAX_SAMPLES).max(1);
            if let Some(req) = self.capture.take() {
                let (cw, ch) = ((req.w as i32).clamp(16, max_rb), (req.h as i32).clamp(16, max_rb));
                self.captured = Some(match self.make_target(cw, ch, 8.min(max_samples)) {
                    Err(e) => Err(e),
                    Ok(t) => {
                        self.draw_scene(&t, &req.frame);
                        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(t.res));
                        let mut px = vec![0u8; (cw * ch * 4) as usize];
                        gl.read_pixels(0, 0, cw, ch, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
                        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                        // flip rows: GL's origin is the bottom-left
                        let row = (cw * 4) as usize;
                        let mut out = vec![0u8; px.len()];
                        for y in 0..ch as usize { out[y * row..(y + 1) * row].copy_from_slice(&px[(ch as usize - 1 - y) * row..(ch as usize - y) * row]); }
                        self.free_target(&t);
                        Ok((cw as u32, ch as u32, out))
                    }
                });
            }
            if self.target.as_ref().is_none_or(|t| t.w != w || t.h != h) {
                if let Some(t) = self.target.take() { self.free_target(&t) }
                match self.make_target(w.min(max_rb), h.min(max_rb), 4.min(max_samples)) { Ok(t) => { self.target = Some(t); self.dirty = true; } Err(e) => { self.error = e; return } }
            }
            let t = self.target.as_ref().unwrap();
            if self.dirty { self.draw_scene(t, &frame); self.dirty = false; self.frames_drawn += 1; }
            // put the picture into the canvas
            let t = self.target.as_ref().unwrap();
            let p = self.progs.as_ref().unwrap();
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px);
            let cl = info.clip_rect_in_pixels();
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(cl.left_px, cl.from_bottom_px, cl.width_px, cl.height_px);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::BLEND);
            gl.use_program(Some(p.blit));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(t.tex));
            gl.uniform_1_i32(gl.get_uniform_location(p.blit, "tex").as_ref(), 0);
            let vao = self.quad.as_ref().unwrap().vao;
            gl.bind_vertex_array(Some(vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        let Some(gl) = self.gl.clone() else { return };
        unsafe {
            if let Some(t) = self.target.take() { self.free_target(&t) }
            for b in [self.quad.take(), self.cyl.take(), self.lines.take(), self.mesh.take(), self.surf.take()].into_iter().flatten() { gl.delete_vertex_array(b.vao); gl.delete_buffer(b.vbo); if let Some(i) = b.ibo { gl.delete_buffer(i) } }
            for s in [self.spheres.take(), self.sticks.take()].into_iter().flatten() { gl.delete_vertex_array(s.0); gl.delete_buffer(s.1); }
            if let Some(p) = self.progs.take() { for x in [p.sphere, p.stick, p.mesh, p.line, p.blit] { gl.delete_program(x) } }
        }
    }
}

/// The paint callback that draws the shared scene into `rect`.
pub fn callback(rect: egui::Rect, gpu: Shared) -> egui::PaintCallback {
    let cb = eframe::egui_glow::CallbackFn::new(move |info, painter| {
        let mut g = gpu.lock().unwrap();
        g.init(painter.gl());
        if g.gl.is_some() { g.render(&info); }
    });
    egui::PaintCallback { rect, callback: Arc::new(cb) }
}
