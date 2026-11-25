#!/usr/bin/env node
// CloneBio headless command line (Wave 1 spec 03, F8). Runs the same app/js/core modules as the window, with no Electron and no
// network. Every run prints exactly one JSON document on standard output:
//   { "ok": true,  "command": "...", "result": { ... }, "warnings": [ { "code", "message" } ] }
//   { "ok": false, "command": "...", "error": { "code", "message" }, "warnings": [] }
// Exit codes: 0 done, 1 the input could not be used, 2 the command line itself is wrong.
// Positions in the output are 1-based and inclusive (start, end), as they read in a file.
//   node bin/clonebio.js help
'use strict';
const fs = require('node:fs');
const path = require('node:path');

const core = n => require('../app/js/core/' + n + '.js');
const formats = core('formats'), dna = core('dna'), digestMod = core('digest'), thermo = core('thermo'), lists = core('enzymelists'), loc = core('location'), so = core('so'), coords = core('coords');
const VERSION = require('../package.json').version;
const api = core('scripting').create({ version: VERSION });          // the documented scripting object (docs/SCRIPTING.md): require('./bin/clonebio.js').api

class CliError extends Error { constructor(code, message, exit) { super(message); this.code = code; this.exit = exit || 1; } }
const usage = (code, message) => new CliError(code, message, 2);

const HELP = [
  'clonebio <command> [arguments]',
  '  info <file>                            name, topology, length, GC, feature counts, header summary (every record)',
  '  features <file>                        every feature with type, location, 1-based span, Sequence Ontology term, qualifiers',
  '  digest <file> --enzymes A,B [--partial]  fragments and cut positions of a virtual digest',
  '  tm <seq> [--preset id] [--primer-nm n] [--mono-mm n] [--mg-mm n] [--dntp-mm n]   melting temperature with its assumptions',
  '  translate <seq-or-file> [--frame 0|1|2] [--strand + | -]',
  '  convert <in> <out> [--format id]       write the file in another format; warnings say what could not be kept',
  '  formats                                the formats convert can write',
  '  api                                    the names and arities of the scripting object (docs/SCRIPTING.md)',
  '  version',
  '  (info, features, digest, translate, convert) --molecule dna|protein   settles a sequence too short to tell; the command line never asks',
  'Output is one JSON document. Exit code 0 done, 1 input unusable, 2 usage error.'
];

// ── arguments ──────────────────────────────────────────────
const FLAGS = new Set(['partial', 'help']);
const OPTS = { info: ['record', 'molecule'], features: ['record', 'molecule'], digest: ['enzymes', 'partial', 'record', 'molecule'], tm: ['preset', 'primer-nm', 'mono-mm', 'mg-mm', 'dntp-mm'], translate: ['frame', 'strand', 'record', 'molecule'], convert: ['format', 'record', 'molecule'], formats: [], api: [], help: [], version: [] };
function parseArgs(command, argv) {
  const allowed = OPTS[command] || [], pos = [], opt = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--') { pos.push(...argv.slice(i + 1)); break; }
    if (/^--[^-]/.test(a)) {
      const eq = a.indexOf('='), key = a.slice(2, eq < 0 ? undefined : eq);
      if (!allowed.includes(key)) throw usage('USAGE_OPTION', 'The option --' + key + ' is not used by "' + command + '".');
      if (FLAGS.has(key)) opt[key] = true;
      else if (eq >= 0) opt[key] = a.slice(eq + 1);
      else if (i + 1 < argv.length) opt[key] = argv[++i];
      else throw usage('USAGE_VALUE', 'The option --' + key + ' needs a value.');
    } else pos.push(a);
  }
  return { pos, opt };
}
// --molecule dna|protein: the answer to "DNA or protein?" for a sequence too short to tell. The command line never asks; without it a short
// sequence is read as DNA and the output carries the GUESS_MOLECULE warning.
const moleculeOpt = v => {
  const m = String(v).toLowerCase();
  if (m === 'dna') return 'DNA';
  if (m === 'protein') return 'protein';
  throw usage('USAGE_VALUE', 'The option --molecule needs dna or protein, not "' + v + '".');
};
const need = (pos, n, what) => { if (pos.length < n) throw usage('USAGE_ARGUMENT', 'Missing ' + what + '.'); if (pos.length > n) throw usage('USAGE_ARGUMENT', 'Unexpected extra argument "' + pos[n] + '".'); };
const numberOpt = (opt, key) => {
  if (opt[key] === undefined) return undefined;
  const v = Number(opt[key]);
  if (!Number.isFinite(v) || v < 0) throw usage('USAGE_VALUE', 'The option --' + key + ' needs a number, not "' + opt[key] + '".');
  return v;
};

// ── helpers ────────────────────────────────────────────────
const round = (x, d) => (Number.isFinite(x) ? Math.round(x * Math.pow(10, d)) / Math.pow(10, d) : null);
function readDocs(file, io, opt) {
  let bytes;
  try { bytes = new Uint8Array(io.readFile(file)); } catch (e) { throw new CliError('READ_FAILED', 'Could not read ' + file + ': ' + (e && e.code === 'ENOENT' ? 'no such file.' : e.message)); }
  let r;
  const molecule = opt && opt.molecule !== undefined ? moleculeOpt(opt.molecule) : null;
  try { r = formats.parse(path.basename(file), bytes, molecule ? { molecule } : undefined); } catch (e) { throw new CliError('PARSE_FAILED', e.message); }
  if (!r.docs.length) throw new CliError('NO_RECORDS', 'No sequence records were found in ' + file + (r.format === 'trace' ? ' (a trace file; the command line reads sequence files).' : '.'));
  return r;
}
const pickRecord = (docs, opt) => {
  const i = opt.record === undefined ? 1 : Number(opt.record);
  if (!Number.isInteger(i) || i < 1 || i > docs.length) throw usage('USAGE_VALUE', '--record must be a whole number from 1 to ' + docs.length + '.');
  return docs[i - 1];
};
const docWarnings = docs => docs.flatMap(d => (d.meta && d.meta.warnings || []).map(w => ({ code: w.code, message: (docs.length > 1 ? d.name + ': ' : '') + w.message })));
const span = (f, n) => {
  const parts = loc.physicalParts(f.locations, n).filter(p => !loc.isSite(p));
  if (!parts.length) { const p = f.locations[0]; return p ? { start: p.from, end: p.from, length: 0 } : { start: null, end: null, length: 0 }; }
  const lo = parts.reduce((a, p) => Math.min(a, p.from), Infinity), hi = parts.reduce((a, p) => Math.max(a, p.to), 0);
  const first = coords.toGff({ from: lo, to: hi });
  return { start: first.start, end: first.end, length: parts.reduce((a, p) => a + (p.to - p.from), 0) };
};
// A reading from sequence letters typed on the command line or from the first record of a file.
function sequenceArg(arg, io, opt) {
  if (io.exists(arg)) { const r = readDocs(arg, io, opt); return { seq: r.docs[0].seq, warnings: docWarnings(r.docs), molecule: r.docs[0].molecule }; }
  return { seq: String(arg), warnings: [], molecule: null };
}

// ── commands ───────────────────────────────────────────────
const COMMANDS = {
  info({ pos, opt }, io) {
    need(pos, 1, 'a file');
    const r = readDocs(pos[0], io, opt);
    const records = r.docs.map(d => {
      const counts = {};
      for (const f of d.features) counts[f.type] = (counts[f.type] || 0) + 1;
      const types = {}; for (const k of Object.keys(counts).sort()) types[k] = counts[k];
      const m = d.meta || {};
      return { name: d.name, molecule: d.molecule, topology: d.circular ? 'circular' : 'linear', length: d.seq.length, gc: d.molecule === 'protein' ? null : round(dna.gcFraction(d.seq), 4), features: d.features.length, featureTypes: types, definition: m.definition && m.definition !== '.' ? m.definition : null, accession: m.accession && m.accession !== '.' ? m.accession : null, version: m.version || null };
    });
    return { result: { format: r.format, records: records.length, items: records }, warnings: docWarnings(r.docs) };
  },

  features({ pos, opt }, io) {
    need(pos, 1, 'a file');
    const r = readDocs(pos[0], io, opt);
    const docs = opt.record === undefined ? r.docs : [pickRecord(r.docs, opt)];
    const items = docs.map(d => ({
      name: d.name,
      features: d.features.map(f => {
        const s = span(f, d.seq.length);
        return { type: f.type, name: f.name, strand: f.strand, location: loc.formatInsdc(f, d.seq.length, { circular: d.circular }), start: s.start, end: s.end, length: s.length, soTerm: so.termForKey(f.type), soAccession: so.accessionForKey(f.type), qualifiers: f.qualifiers || {} };
      })
    }));
    return { result: { format: r.format, records: items.length, items }, warnings: docWarnings(docs) };
  },

  digest({ pos, opt }, io) {
    need(pos, 1, 'a file');
    if (!opt.enzymes) throw usage('USAGE_ARGUMENT', 'digest needs --enzymes, for example --enzymes EcoRI,HindIII.');
    const r = readDocs(pos[0], io, opt), d = pickRecord(r.docs, opt);
    if (d.molecule === 'protein') throw new CliError('NOT_DNA', 'A protein cannot be digested.');
    const want = lists.parse(opt.enzymes);
    if (!want.names.length) throw new CliError('NO_ENZYMES', 'None of the enzyme names is known: ' + want.unknown.join(', ') + '.');
    const res = digestMod.digest(d, want.names, { partial: !!opt.partial });
    const n = d.seq.length;
    const end = e => (e ? { kind: e.kind, nt: e.nt, bases: e.bases } : null);
    return {
      result: {
        record: d.name, length: n, topology: d.circular ? 'circular' : 'linear', enzymes: want.names, unknownEnzymes: want.unknown.concat(res.unknown.filter(u => !want.unknown.includes(u))),
        perEnzyme: res.perEnzyme.map(p => ({ name: p.name, sites: p.sites })),
        cuts: res.cuts.map(c => ({ after: c.pos, enzymes: c.enzymes, flags: c.flags })),
        fragments: res.fragments.map(f => ({ start: f.from + 1, end: f.to === 0 ? n : f.to, length: f.length, wraps: f.from >= f.to && !f.uncut, leftEnzyme: f.leftEnzyme, rightEnzyme: f.rightEnzyme, leftEnd: end(f.leftEnd), rightEnd: end(f.rightEnd) })),
        notes: res.notes
      },
      warnings: docWarnings(r.docs).concat(res.notes.map(m => ({ code: 'DIGEST_NOTE', message: m })))
    };
  },

  tm({ pos, opt }) {
    need(pos, 1, 'a sequence');
    const cond = {};
    if (opt.preset !== undefined) {
      const p = thermo.PRESETS[opt.preset];
      if (!p || opt.preset === 'custom') throw usage('USAGE_VALUE', 'Unknown preset "' + opt.preset + '". Presets: ' + Object.keys(thermo.PRESETS).filter(k => k !== 'custom').join(', ') + '.');
      Object.assign(cond, { preset: p.id, mono_mM: p.mono_mM, mg_mM: p.mg_mM, dntp_mM: p.dntp_mM, primer_nM: p.primer_nM });
    }
    for (const [o, k] of [['primer-nm', 'primer_nM'], ['mono-mm', 'mono_mM'], ['mg-mm', 'mg_mM'], ['dntp-mm', 'dntp_mM']]) { const v = numberOpt(opt, o); if (v !== undefined) cond[k] = v; }
    const r = thermo.tm(pos[0], cond);
    if (!Number.isFinite(r.tm)) throw new CliError('TM_UNAVAILABLE', r.warnings.join(' ') || 'No melting temperature could be calculated.');
    const words = thermo.describeConditions(r.conditions, r);
    return {
      result: { sequence: r.parts.seq, length: r.parts.seq.length, tm: round(r.tm, 2), unit: 'degC', model: r.model, preset: r.conditions.preset, conditions: { mono_mM: r.conditions.mono_mM, mg_mM: r.conditions.mg_mM, dntp_mM: r.conditions.dntp_mM, primer_nM: r.conditions.primer_nM }, energies: { dH_kcal_per_mol: round(r.energies.dH, 2), dS_cal_per_K_mol: round(r.energies.dS, 2), dG37_kcal_per_mol: round(r.energies.dG37, 2) }, footer: words.footer, assumptions: r.assumptions },
      warnings: r.warnings.map(m => ({ code: 'TM_WARNING', message: m }))
    };
  },

  translate({ pos, opt }, io) {
    need(pos, 1, 'a sequence or a file');
    const frame = opt.frame === undefined ? 0 : Number(opt.frame);
    if (![0, 1, 2].includes(frame)) throw usage('USAGE_VALUE', '--frame must be 0, 1 or 2.');
    if (opt.strand !== undefined && opt.strand !== '+' && opt.strand !== '-') throw usage('USAGE_VALUE', '--strand must be + or -.');
    const src = sequenceArg(pos[0], io, opt);
    if (src.molecule === 'protein') throw new CliError('NOT_DNA', 'That record is a protein; there is nothing to translate.');
    const c = dna.cleanDna(src.seq, { rna: true, gaps: 'n' });
    if (!c.seq.length) throw new CliError('EMPTY', 'There are no nucleotide letters to translate.');
    const warnings = src.warnings.slice();
    if (c.invalid) warnings.push({ code: 'SEQ_INVALID', message: c.invalid + ' letter' + (c.invalid === 1 ? '' : 's') + ' that are not nucleotide codes were read as N.' });
    if (c.mixedUT) warnings.push({ code: 'SEQ_RNA_MIX', message: 'The sequence has both T and U; U was read as T.' });
    const minus = opt.strand === '-', template = minus ? dna.reverseComplement(c.seq) : c.seq;
    const protein = dna.translate(template, frame);
    return { result: { strand: minus ? '-' : '+', frame, nucleotides: c.seq.length, residues: protein.length, protein, geneticCode: 'standard (table 1)' }, warnings };
  },

  convert({ pos, opt }, io) {
    need(pos, 2, 'an input file and an output file');
    const [inFile, outFile] = pos;
    if (path.resolve(inFile) === path.resolve(outFile)) throw new CliError('SAME_FILE', 'The output file is the input file; convert never overwrites its input.');
    const r = readDocs(inFile, io, opt);
    const ext = path.extname(outFile).replace(/^\./, '').toLowerCase();
    const fmt = opt.format ? formats.SAVE_FORMATS.find(f => f.id === opt.format) : formats.SAVE_FORMATS.find(f => f.exts.includes(ext));
    if (!fmt) throw new CliError('FORMAT_UNKNOWN', opt.format ? 'Unknown format "' + opt.format + '". Formats: ' + formats.SAVE_FORMATS.map(f => f.id).join(', ') + '.' : 'The extension ".' + ext + '" is not a format convert can write; give --format (' + formats.SAVE_FORMATS.map(f => f.id).join(', ') + ').');
    const d = pickRecord(r.docs, opt);
    const warnings = docWarnings(r.docs);
    if (r.docs.length > 1 && opt.record === undefined) warnings.push({ code: 'RECORDS_SKIPPED', message: 'The file has ' + r.docs.length + ' records; only the first was converted (use --record n for another).' });
    const sink = [];
    let text;
    try { text = formats.writeAs(fmt.id, d, { warnings: sink }); } catch (e) { throw new CliError('WRITE_FAILED', e.message); }
    for (const w of sink) warnings.push({ code: w.code, message: w.message });
    try { io.writeFile(outFile, text); } catch (e) { throw new CliError('WRITE_FAILED', 'Could not write ' + outFile + ': ' + e.message); }
    return { result: { input: path.basename(inFile), inputFormat: r.format, output: path.basename(outFile), outputFormat: fmt.id, record: d.name, bytes: Buffer.byteLength(text), features: d.features.length }, warnings };
  },

  formats() {
    return { result: { formats: formats.SAVE_FORMATS.map(f => ({ id: f.id, label: f.label, extensions: f.exts, nucleotideOnly: !!f.dnaOnly, proteinOnly: !!f.proteinOnly })) }, warnings: [] };
  },
  api() { return { result: api.describe(), warnings: [] }; },
  help() { return { result: { usage: HELP }, warnings: [] }; },
  version() { return { result: { version: VERSION }, warnings: [] }; }
};

// ── run ────────────────────────────────────────────────────
const realIo = {
  readFile: f => fs.readFileSync(f),
  exists: f => { try { return fs.statSync(f).isFile(); } catch (_) { return false; } },
  // written through a temporary file in the same folder, then renamed, so a failure never leaves half a file
  writeFile: (f, text) => { const tmp = f + '.tmp-' + process.pid; try { fs.writeFileSync(tmp, text); fs.renameSync(tmp, f); } catch (e) { try { fs.unlinkSync(tmp); } catch (_) { /* nothing to remove */ } throw e; } }
};

// main(argv, io?) -> { code, out }: the whole program without touching the process, so tests can run it in process.
function main(argv, io) {
  const env = io || realIo;
  const command = argv[0] === undefined || argv[0] === '--help' || argv[0] === '-h' ? 'help' : argv[0] === '--version' || argv[0] === '-v' ? 'version' : argv[0];
  const done = (obj, code) => ({ code, out: JSON.stringify(obj) + '\n' });
  try {
    if (!Object.prototype.hasOwnProperty.call(COMMANDS, command)) throw usage('USAGE_COMMAND', 'Unknown command "' + command + '". Run "clonebio help".');
    const args = parseArgs(command, argv.slice(1));
    const r = COMMANDS[command](args, env);
    return done({ ok: true, command, result: r.result, warnings: r.warnings || [] }, 0);
  } catch (e) {
    if (e instanceof CliError) return done({ ok: false, command, error: { code: e.code, message: e.message }, warnings: [] }, e.exit);
    return done({ ok: false, command, error: { code: 'INTERNAL', message: String(e && e.message || e) }, warnings: [] }, 1);
  }
}

if (require.main === module) {
  const r = main(process.argv.slice(2));
  process.stdout.write(r.out, () => process.exit(r.code));
}
module.exports = { main, COMMANDS, api };
