// Seeded property-test runner (Wave 0 spec 03, section 9, requirement R15).
//   CB_SEEDS=1,2,3        seeds to run (default 1,2,3,4,5 per commit)
//   CB_NIGHTLY=200        derive that many seeds from CB_RUN_ID (the nightly job)
//   CB_SEED=S CB_CASE=I   re-run exactly one failing case
// A failure prints: PROPERTY name seed=S case=I input=<shrunk input>, and the command to reproduce it.
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const P = require('./prng.js');

function hashName(s) { let h = 2166136261; for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); } return h >>> 0; }

function seedList() {
  if (process.env.CB_SEED) return [Number(process.env.CB_SEED)];
  if (process.env.CB_NIGHTLY) {
    const n = Number(process.env.CB_NIGHTLY), base = Number(process.env.CB_RUN_ID || 1), r = P.mulberry32(base);
    return Array.from({ length: n }, () => 1000 + Math.floor(r() * 1e9));
  }
  if (process.env.CB_SEEDS) return process.env.CB_SEEDS.split(',').map(Number);
  return [1, 2, 3, 4, 5];
}

// candidates smaller than x: halves, one element removed, letters replaced by A
function defaultShrink(x) {
  const out = [];
  if (typeof x === 'string') {
    if (x.length > 1) { out.push(x.slice(0, x.length >> 1), x.slice(x.length >> 1)); }
    for (let i = 0; i < Math.min(x.length, 40); i++) out.push(x.slice(0, i) + x.slice(i + 1));
    for (let i = 0; i < Math.min(x.length, 40); i++) if (x[i] !== 'A') out.push(x.slice(0, i) + 'A' + x.slice(i + 1));
  } else if (Array.isArray(x)) {
    if (x.length > 1) out.push(x.slice(0, x.length >> 1), x.slice(x.length >> 1));
    for (let i = 0; i < x.length; i++) out.push(x.slice(0, i).concat(x.slice(i + 1)));
  }
  return out;
}

function fails(check, input) { try { check(input); return false; } catch (e) { return e; } }

function shrink(input, check, shrinker) {
  let cur = input, steps = 0, improved = true;
  while (improved && steps < 200) {
    improved = false;
    for (const c of shrinker(cur)) {
      steps++;
      if (fails(check, c)) { cur = c; improved = true; break; }
      if (steps >= 200) break;
    }
  }
  return cur;
}

const show = x => { const s = typeof x === 'string' ? JSON.stringify(x) : JSON.stringify(x); return s && s.length > 600 ? s.slice(0, 600) + '...(' + s.length + ' chars)' : s; };

// property('name', { gen(r) -> input, check(input) throws on failure, iterations, shrink? , todo? , file })
function property(name, o) {
  const opts = { iterations: 100, shrink: defaultShrink, todo: false };
  Object.assign(opts, o);
  const run = () => {
    const only = process.env.CB_CASE != null ? Number(process.env.CB_CASE) : null;
    for (const seed of seedList()) {
      for (let i = 0; i < opts.iterations; i++) {
        if (only != null && i !== only) continue;
        const r = P.mulberry32((seed * 2654435761 + i * 40503 + hashName(name)) >>> 0);
        const input = opts.gen(r);
        const e = fails(opts.check, input);
        if (e) {
          const small = shrink(input, opts.check, opts.shrink);
          const msg = 'PROPERTY ' + name + ' seed=' + seed + ' case=' + i + ' input=' + show(small) + '\n  reproduce: CB_SEED=' + seed + ' CB_CASE=' + i + ' node --test ' + (opts.file || 'test/property/') + '\n  ' + (e && e.message);
          assert.fail(msg);
        }
      }
    }
  };
  test('property ' + name, opts.todo ? { todo: opts.todo } : {}, run);
}

module.exports = { property, defaultShrink, seedList, hashName };
