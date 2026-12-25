//! A synthetic gel photograph for the screenshot scene and the tests: a port of the `gel()` helper of `main:test/gel-image.test.js`
//! (N lanes, a row of wells, bands at known rows, optional tilt and inversion, a little noise). Lane 1 holds a six-band ladder.
use super::decode::Decoded;

pub struct Synth { pub n: usize, pub w: usize, pub h: usize, pub pitch: f64, pub x0: f64, pub tilt: f64, pub invert: bool, pub seed: u32 }
impl Default for Synth { fn default() -> Self { Synth { n: 12, w: 640, h: 420, pitch: 46.0, x0: 40.0, tilt: 0.0, invert: false, seed: 5 } } }

pub struct Truth { pub cx: f64, pub bands: Vec<f64> }

/// The picture (16-bit grey) and where the lane centres and bands really are.
pub fn gel(s: &Synth) -> (Decoded, Vec<Truth>) {
    let (w, h) = (s.w, s.h); let k = h as f64 / 420.0;
    let mut sd = s.seed; let mut rnd = move || { sd = sd.wrapping_mul(1664525).wrapping_add(1013904223); sd as f64 / 4294967296.0 };
    let mut f = vec![0.08f32; w * h];
    let ladder = [90.0, 130.0, 170.0, 215.0, 260.0, 300.0];
    let mut truth = vec![];
    for l in 0..s.n {
        let cx = s.x0 + l as f64 * s.pitch; let lw = s.pitch * 0.62;
        let mine: Vec<f64> = if l == 0 { ladder.iter().map(|b| b * k).collect() } else if l % 3 == 0 { vec![] } else { vec![(140.0 + (l % 4) as f64 * 30.0) * k, 250.0 * k] };
        let (xa, xb) = ((cx - lw / 2.0 - 6.0).floor() as i64, (cx + lw / 2.0 + 6.0).ceil() as i64);
        for y in 0..h { for x in xa..=xb {
            let xs = x as f64 - -((y as f64 - h as f64 / 2.0) * (s.tilt.to_radians()).tan());
            let e = 1.0 / (1.0 + (((xs - cx).abs() - lw / 2.0) / 1.2).exp());
            let mut v = 0.0;
            if (y as f64) > 24.0 * k && (y as f64) < 36.0 * k { v += 0.5 * e; }
            for by in &mine { let dy = (y as f64 - by) / k; v += 0.55 * e * (-dy * dy / 10.0).exp(); }
            if x >= 0 && (x as usize) < w { f[y * w + x as usize] += v as f32; }
        } }
        truth.push(Truth { cx, bands: mine });
    }
    let data: Vec<u16> = f.iter().map(|&v| { let mut v = (v as f64 + (rnd() - 0.5) * 0.03).clamp(0.0, 1.0); if s.invert { v = 1.0 - v; } (v * 65535.0).round() as u16 }).collect();
    (Decoded { w, h, nc: 1, data, bits: 16 }, truth)
}

/// The gel of the screenshot scene: a 1100 x 720 photograph, 12 lanes.
pub fn demo_gel() -> Decoded { gel(&Synth { n: 12, w: 1100, h: 720, pitch: 80.0, x0: 100.0, ..Default::default() }).0 }
