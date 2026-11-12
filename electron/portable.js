// The portable Windows exe: an empty file called CloneBio.portable beside the exe opts in to keeping everything CloneBio remembers on the
// same drive, in a folder next to it (CloneBioData, or the folder named on the first line of the marker). Without the marker the portable
// exe behaves like the installed one. The exe never writes next to itself unless the marker is there, and never into the temporary folder
// it unpacks itself to (the real folder is PORTABLE_EXECUTABLE_DIR).
//
//   plan(env, f)            -> { portable: false } | { portable, exeDir, dir, sessionDir }
//   prepare(plan, f)        -> { ok: true } | { ok: false, problem }       the data folder is made and tried with a small write
//   apply(app, env, f)      -> state { portable, exeDir, dir, problem }    sets userData and sessionData; call it before the app is ready
//   mapper(state, f)        -> { mapOut(path), mapIn(stored) }             a path on the exe's drive is kept as `rel:<path from the exe's folder>`
//   mapDeviceState(obj, fn) -> a copy with every path the saved arrangement holds mapped
//
// Everything here is checked on a real portable build before release (see the notes in test/e2e/README.md): that the marker is found, that
// setting the paths before ready redirects the browser profile and the single-instance lock, and what is left in the temporary folders.
const fs = require('node:fs');
const path = require('node:path');

const MARKER = 'CloneBio.portable', DEFAULT_DIR = 'CloneBioData';

function readMarkerLine(file, f) {
  let text;
  try { text = String(f.readFileSync(file, 'utf8')); } catch (_) { return ''; }
  const line = text.replace(/^﻿/, '').split(/\r?\n/).map(l => l.trim()).find(l => l && !l.startsWith('#')) || '';
  return /[\u0000-\u001f]/.test(line) ? '' : line;
}

function plan(env, f) {
  const fsi = f || fs;
  const exeDir = env && env.PORTABLE_EXECUTABLE_DIR;
  if (!exeDir) return { portable: false, reason: 'not a portable build' };
  if (!fsi.existsSync(path.join(exeDir, MARKER))) return { portable: false, reason: 'no marker file', exeDir };
  const line = readMarkerLine(path.join(exeDir, MARKER), fsi);
  const dir = path.resolve(exeDir, line || DEFAULT_DIR);
  return { portable: true, exeDir, dir, sessionDir: path.join(dir, 'Chromium') };
}

function prepare(p, f) {
  const fsi = f || fs;
  try {
    fsi.mkdirSync(p.sessionDir, { recursive: true });
    const probe = path.join(p.dir, '.write-test-' + process.pid);
    fsi.writeFileSync(probe, 'x'); fsi.unlinkSync(probe);
    return { ok: true };
  } catch (e) { return { ok: false, problem: 'The folder "' + p.dir + '" for the portable data cannot be written (' + (e && e.code ? e.code : 'error') + '). CloneBio is using its usual place for this run only.' }; }
}

function apply(app, env, f) {
  const p = plan(env, f);
  if (!p.portable) return { portable: false };
  const r = prepare(p, f);
  if (!r.ok) return { portable: false, exeDir: p.exeDir, problem: r.problem };
  app.setPath('userData', p.dir);
  app.setPath('sessionData', p.sessionDir);
  return { portable: true, exeDir: p.exeDir, dir: p.dir };
}

// is `a` on the same drive or volume as `b`? Windows compares drive letters (and shares); elsewhere the device number
function sameVolumeDefault(a, b, platform) {
  if (platform === 'win32') return path.win32.parse(a).root.toLowerCase() === path.win32.parse(b).root.toLowerCase();
  try { return fs.statSync(a).dev === fs.statSync(b).dev; } catch (_) { return path.relative(b, a).split(path.sep)[0] !== '..'; }
}

// opts: { platform, sameVolume(a, b) }
function mapper(state, opts) {
  const o = Object.assign({ platform: process.platform }, opts || {});
  if (!state || !state.portable) return { mapOut: p => p, mapIn: s => s };
  const P = o.platform === 'win32' ? path.win32 : path;
  const same = o.sameVolume || ((a, b) => sameVolumeDefault(a, b, o.platform));
  return {
    mapOut(p) {
      if (typeof p !== 'string' || !P.isAbsolute(p) || !same(p, state.exeDir)) return p;          // another drive: kept as it is, "not found" when the drive is away
      return 'rel:' + P.relative(state.exeDir, p).split(P.sep).join('/');
    },
    mapIn(s) {
      if (typeof s !== 'string' || !s.startsWith('rel:')) return s;
      return P.resolve(state.exeDir, ...s.slice(4).split('/'));
    }
  };
}

// every path in the saved arrangement (device-state.json), mapped one way or the other
function mapDeviceState(obj, fn) {
  if (!obj || typeof obj !== 'object') return obj;
  const out = JSON.parse(JSON.stringify(obj));
  for (const z of Array.isArray(out.spaces) ? out.spaces : []) for (const fo of Array.isArray(z && z.folders) ? z.folders : []) if (fo && typeof fo.path === 'string') fo.path = fn(fo.path);
  for (const t of Array.isArray(out.tabs) ? out.tabs : []) { if (t && typeof t.path === 'string') t.path = fn(t.path); if (t && typeof t.draft === 'string') t.draft = fn(t.draft); }
  for (const p of Array.isArray(out.pins) ? out.pins : []) if (p && typeof p.path === 'string') p.path = fn(p.path);
  return out;
}

module.exports = { MARKER, DEFAULT_DIR, plan, prepare, apply, mapper, mapDeviceState };
