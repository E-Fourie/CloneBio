// Rebuilds app/js/data/ligation-data.js from the supporting tables of Pryor et al. 2020 (PLoS ONE 15(9):e0238592,
// CC BY 4.0). Those tables are the measured ligation frequency of every pair of four-base overhangs in a one-pot
// Golden Gate reaction, one table per Type IIS enzyme.
//
//   node scripts/gen-ligation.js <folder holding pone.0238592.s001.xlsx ... s004.xlsx>
//
// The files are not kept in this repository: download them from the article (they are free, under CC BY 4.0) and
// point this script at them. S5 (SapI) is left out: SapI leaves a three-base overhang, which the fidelity code does
// not handle.
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');

// ── just enough of the .xlsx format: a zip of XML, one sheet of numbers ──
function unzip(buf) {
  const out = new Map();
  // the end-of-central-directory record, then each entry in the central directory
  let end = buf.length - 22;
  while (end >= 0 && buf.readUInt32LE(end) !== 0x06054b50) end--;
  if (end < 0) throw new Error('not a zip file');
  let p = buf.readUInt32LE(end + 16);
  const n = buf.readUInt16LE(end + 10);
  for (let i = 0; i < n; i++) {
    if (buf.readUInt32LE(p) !== 0x02014b50) throw new Error('bad central directory');
    const method = buf.readUInt16LE(p + 10), size = buf.readUInt32LE(p + 24);
    const nameLen = buf.readUInt16LE(p + 28), extraLen = buf.readUInt16LE(p + 30), commentLen = buf.readUInt16LE(p + 32);
    const local = buf.readUInt32LE(p + 42), name = buf.toString('utf8', p + 46, p + 46 + nameLen);
    const lNameLen = buf.readUInt16LE(local + 26), lExtraLen = buf.readUInt16LE(local + 28);
    const start = local + 30 + lNameLen + lExtraLen, raw = buf.subarray(start, start + buf.readUInt32LE(p + 20));
    out.set(name, method === 0 ? raw : zlib.inflateRawSync(raw, { maxOutputLength: Math.max(size * 2, 1 << 20) }));
    p += 46 + nameLen + extraLen + commentLen;
  }
  return out;
}
const unescapeXml = s => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&amp;/g, '&');
const colNumber = letters => { let n = 0; for (const ch of letters) n = n * 26 + (ch.charCodeAt(0) - 64); return n; };

function sheetGrid(file) {
  const zip = unzip(fs.readFileSync(file));
  const shared = [];
  const ss = zip.get('xl/sharedStrings.xml');
  if (ss) for (const m of ss.toString('utf8').matchAll(/<si>([\s\S]*?)<\/si>/g)) {
    let text = ''; for (const t of m[1].matchAll(/<t[^>]*>([\s\S]*?)<\/t>/g)) text += t[1];
    shared.push(unescapeXml(text));
  }
  const names = [...zip.keys()].filter(k => /^xl\/worksheets\/sheet\d+\.xml$/.test(k)).sort();
  const xml = zip.get(names[0]).toString('utf8');
  const cells = new Map();
  let maxRow = 0, maxCol = 0;
  for (const m of xml.matchAll(/<c r="([A-Z]+)(\d+)"([^>]*)>([\s\S]*?)<\/c>/g)) {
    const col = colNumber(m[1]), row = Number(m[2]), attrs = m[3], body = m[4];
    const type = (attrs.match(/ t="([^"]+)"/) || [])[1];
    const v = (body.match(/<v>([\s\S]*?)<\/v>/) || [])[1];
    let value;
    if (type === 's' && v !== undefined) value = shared[Number(v)];
    else if (type === 'inlineStr') { value = ''; for (const t of body.matchAll(/<t[^>]*>([\s\S]*?)<\/t>/g)) value += unescapeXml(t[1]); }
    else if (v !== undefined) value = v;
    else continue;
    cells.set(row + ':' + col, value);
    if (row > maxRow) maxRow = row;
    if (col > maxCol) maxCol = col;
  }
  const grid = [];
  for (let r = 1; r <= maxRow; r++) { const line = []; for (let c = 1; c <= maxCol; c++) line.push(cells.get(r + ':' + c) ?? ''); grid.push(line); }
  return grid;
}

// ── the enzymes, in the order the article's supporting tables come in ──
const SETS = [
  { id: 'bsai', file: 'pone.0238592.s001.xlsx', enzyme: 'BsaI-HFv2', names: ['BsaI', 'BsaI-HFv2', 'BsaI-HF', 'Eco31I'], cycle: '37 C and 16 C', table: 'S1' },
  { id: 'bsmbi', file: 'pone.0238592.s002.xlsx', enzyme: 'BsmBI-v2', names: ['BsmBI', 'BsmBI-v2', 'Esp3I-like'], cycle: '42 C and 16 C', table: 'S2' },
  { id: 'esp3i', file: 'pone.0238592.s003.xlsx', enzyme: 'Esp3I', names: ['Esp3I'], cycle: '37 C and 16 C', table: 'S3' },
  { id: 'bbsi', file: 'pone.0238592.s004.xlsx', enzyme: 'BbsI-HF', names: ['BbsI', 'BbsI-HF', 'BpiI'], cycle: '37 C and 16 C', table: 'S4' }
];

const dir = process.argv[2];
if (!dir) { console.error('usage: node scripts/gen-ligation.js <folder with pone.0238592.s001.xlsx ... s004.xlsx>'); process.exit(2); }

const rc = s => [...s].reverse().map(c => ({ A: 'T', T: 'A', G: 'C', C: 'G' })[c]).join('');
let order = null;
const built = [];
for (const set of SETS) {
  const grid = sheetGrid(path.join(dir, set.file));
  const cols = grid[0].slice(1).map(s => s.trim().toUpperCase());
  const rows = grid.slice(1).map(r => r[0].trim().toUpperCase());
  if (cols.length !== 256 || rows.length !== 256) throw new Error(set.file + ': expected 256 x 256, got ' + rows.length + ' x ' + cols.length);
  if (!cols.every(c => /^[ACGT]{4}$/.test(c))) throw new Error(set.file + ': a column heading is not a four-base overhang');
  if (new Set(cols).size !== 256 || new Set(rows).size !== 256) throw new Error(set.file + ': repeated overhang');
  if (order === null) order = cols;
  else if (order.join() !== cols.join()) throw new Error(set.file + ': the columns are not in the same order as the first file');
  // rows are written in whatever order the file uses; they are put into the column order here
  const byRow = new Map(grid.slice(1).map(r => [r[0].trim().toUpperCase(), r.slice(1).map(v => { const n = Number(v || 0); if (!Number.isInteger(n) || n < 0) throw new Error(set.file + ': a cell is not a whole count: ' + v); return n; })]));
  const matrix = order.map(o => { const line = byRow.get(o); if (!line) throw new Error(set.file + ': no row for ' + o); return line; });
  // the pair that belongs together must be the strongest in its row, or the file was read wrongly
  let best = 0;
  order.forEach((o, i) => { const want = order.indexOf(rc(o)); if (matrix[i][want] === Math.max(...matrix[i])) best++; });
  if (best < 250) throw new Error(set.file + ': only ' + best + ' of 256 rows peak at the reverse complement; the file was read wrongly');
  built.push({ set, matrix, best });
  console.log(set.file + ' -> ' + set.enzyme + ': 256 x 256, ' + best + '/256 rows peak at the reverse complement, total ' + matrix.reduce((t, r) => t + r.reduce((a, b) => a + b, 0), 0));
}

const header = `// Overhang pairing data for Golden Gate fidelity.
//
// STATUS: measured data, read by scripts/gen-ligation.js from the supporting tables of
//   Pryor JM, Potapov V, Kucera RB, Bilotti K, Cantor EJ, Lohman GJS.
//   "Enabling one-pot Golden Gate assemblies of unprecedented complexity using data-optimized assembly design."
//   PLoS ONE 2020, 15(9):e0238592. doi:10.1371/journal.pone.0238592
//   (c) 2020 Pryor et al., open access under the Creative Commons Attribution 4.0 licence (https://creativecommons.org/licenses/by/4.0/).
//
// Why these tables: they are measured in a one-pot Golden Gate reaction with the Type IIS enzyme present, cycled
// between 37 C and 16 C (42 C and 16 C for BsmBI-v2), 5 minutes at each temperature for 30 cycles, then 5 minutes at
// 60 C - that is, under the protocol people actually run, not a ligase-only incubation. There is one table per
// enzyme, so the numbers used follow the enzyme chosen for the assembly.
//
// A row and a column are both four-base overhangs written 5' to 3'; a cell is the number of ligation events of the
// row overhang with the column overhang, and the pair that belongs together is the column that is the row's reverse
// complement. 256 rows by 256 columns.
// Checked on entry (and again in test/cloning-fidelity.test.js): every row has 256 whole-number counts, the row and
// column labels are the same 256 overhangs, and nearly every row's largest count is with its own reverse complement.
//
// SapI (table S5 of the same article) is not here: it leaves a three-base overhang, which the fidelity code does not
// handle.
//
// To rebuild: download the article's S1 to S4 tables and run
//   node scripts/gen-ligation.js <folder>
`;

const lines = [];
lines.push(header);
lines.push('(function (root) {');
lines.push('  const order = ' + JSON.stringify(order) + ';');
lines.push('  const matrices = {');
for (const b of built) lines.push('    ' + b.set.id + ': [' + b.matrix.map(r => '[' + r.join(',') + ']').join(',') + '],');
lines.push('  };');
lines.push(`  const SETS = ${JSON.stringify(SETS.map(s => ({ id: s.id, enzyme: s.enzyme, names: s.names, cycle: s.cycle, table: s.table })), null, 2).replace(/\n/g, '\n  ')};`);
lines.push(`
  const CITATION = 'Pryor et al. 2020, PLoS ONE 15(9):e0238592, doi:10.1371/journal.pone.0238592, CC BY 4.0';
  // one data object per enzyme, each the shape core/fidelity.js expects
  const build = s => {
    const counts = {};
    const m = matrices[s.id];
    for (let i = 0; i < order.length; i++) {
      const row = counts[order[i]] = {};
      for (let j = 0; j < order.length; j++) row[order[j]] = m[i][j];
    }
    return {
      meta: {
        verified: true,
        kind: 'measured-counts',
        enzyme: s.enzyme,
        condition: s.enzyme + ' with T4 DNA ligase, cycled between ' + s.cycle + ', 5 minutes at each for 30 cycles',
        source: {
          citation: CITATION + '; table ' + s.table + ' (' + s.enzyme + ')',
          checkedAgainst: 'pone.0238592.' + s.table.toLowerCase().replace('s', 's00') + '.xlsx, the article\\'s supporting information; every cell read by scripts/gen-ligation.js',
          checkedBy: 'read from the published file by script'
        },
        note: 'Measured counts for one enzyme under a cycled Golden Gate protocol.'
      },
      model: MODEL,
      counts
    };
  };
  // weight of one base pairing in the fallback model, used four times per overhang pair (not measured; used only if \`counts\` is null)
  const MODEL = { wc: 1, wobble: 0.15, mismatch: 0.01 };
  const bySet = {};
  for (const s of SETS) bySet[s.id] = build(s);
  // The enzyme named in an assembly picks its own table; anything else falls back to the one most people use.
  const DEFAULT = 'bsai';
  function forEnzyme(name) {
    if (!name) return bySet[DEFAULT];
    const want = String(name).toLowerCase().replace(/[^a-z0-9]/g, '');
    for (const s of SETS) if (s.names.some(n => n.toLowerCase().replace(/[^a-z0-9]/g, '') === want)) return bySet[s.id];
    for (const s of SETS) if (s.names.some(n => want.startsWith(n.toLowerCase().replace(/[^a-z0-9]/g, '')))) return bySet[s.id];
    return null;
  }
  const data = Object.assign({}, bySet[DEFAULT], { sets: bySet, list: SETS, forEnzyme, model: MODEL });
  if (typeof module === 'object' && module.exports) module.exports = data;
  else (root.CloneBioData = root.CloneBioData || {}).ligation = data;
})(typeof self !== 'undefined' ? self : this);`);

const out = path.join(__dirname, '..', 'app', 'js', 'data', 'ligation-data.js');
fs.writeFileSync(out, lines.join('\n') + '\n');
console.log('wrote ' + out + ' (' + (fs.statSync(out).size / 1024).toFixed(0) + ' KB)');
