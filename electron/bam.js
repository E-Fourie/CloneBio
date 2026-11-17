// Reads a BAM file (BGZF blocks holding the BAM records) and summarises the reads that fall on one reference: coverage, base counts for
// variant calling, and a sample of reads for the pileup. It runs in the main process, where Node's zlib is available.
//
//   header(path)                      -> { references: [{ name, length }] }
//   analyze(path, { refSeq, refIndex, refName, minBq, maxReads, minVarFreq, minVarReads, minVarDepth })
//     -> { references, refIndex, length, reads, used, coverage: Int32Array, variants[], sample[] }
//
// A read is used when it is mapped and is not secondary, supplementary or a duplicate. Coverage counts the reference positions a read's
// M / = / X cigar operations lie on (deleted bases are not covered). A base counts towards a variant only when its quality is at least minBq.
// A sampled read is { pos, end, reverse, mapq, cigar, mismatches: [[refPos, base]], insertions: [refPos] }, 0-based, `end` exclusive.
const fs = require('node:fs');
const zlib = require('node:zlib');

const MAX_REF = 2e6;
const CIGAR_OPS = 'MIDNSHP=X';
const SEQ_CODES = '=ACMGRSVTWYHKDBN';
const SKIP_FLAGS = 0x4 | 0x100 | 0x400 | 0x800;

// Yields the uncompressed content of each BGZF block of a file, reading it in pieces.
function* blocks(fd) {
  const CHUNK = 4 << 20;
  let pending = Buffer.alloc(0), eof = false;
  const more = () => {
    const b = Buffer.alloc(CHUNK), n = fs.readSync(fd, b, 0, CHUNK, null);
    if (!n) { eof = true; return; }
    pending = pending.length ? Buffer.concat([pending, b.subarray(0, n)]) : b.subarray(0, n);
  };
  for (;;) {
    while (pending.length < 18 && !eof) more();
    if (!pending.length) return;
    if (pending.length < 18 || pending[0] !== 31 || pending[1] !== 139) throw new Error('This is not a BAM file (it is not BGZF compressed).');
    const xlen = pending.readUInt16LE(10);
    let size = -1;
    for (let q = 12; q + 4 <= 12 + xlen;) {
      const slen = pending.readUInt16LE(q + 2);
      if (pending[q] === 66 && pending[q + 1] === 67) size = pending.readUInt16LE(q + 4) + 1;
      q += 4 + slen;
    }
    if (size < 0) throw new Error('This is not a BAM file (no BGZF block size).');
    while (pending.length < size && !eof) more();
    if (pending.length < size) throw new Error('The BAM file ends in the middle of a block.');
    const out = zlib.inflateRawSync(pending.subarray(12 + xlen, size - 8), { maxOutputLength: 1 << 20 });
    pending = pending.subarray(size);
    if (out.length) yield out;
  }
}

// Reads records from the decompressed stream. `onHeader(refs)` is called once; `onRecord(rec)` for each record, where rec has refID, pos, mapq,
// flag, cigar (array of [length, op]), seq (string), qual (Buffer of Phred values) and name. Return false from onRecord to stop early.
const MAX_RECORD = 64 * 1024 * 1024;
function scan(path, onHeader, onRecord) {
  // a file cut short or damaged makes a read run past its end; that is reported in plain words, never as a raw range error
  try { scanFile(path, onHeader, onRecord); }
  catch (e) { if (e instanceof RangeError) throw new Error('This BAM file is damaged or cut short.'); throw e; }
}
function scanFile(path, onHeader, onRecord) {
  const fd = fs.openSync(path, 'r');
  try {
    let data = Buffer.alloc(0), off = 0, haveHeader = false;
    for (const block of blocks(fd)) {
      data = off < data.length ? Buffer.concat([data.subarray(off), block]) : block;
      off = 0;
      for (;;) {
        if (!haveHeader) {
          if (data.length - off < 12) break;
          if (data.toString('latin1', off, off + 4) !== 'BAM\x01') throw new Error('This is not a BAM file.');
          const lText = data.readInt32LE(off + 4);
          if (lText < 0 || lText > MAX_RECORD) throw new Error('This BAM file is damaged (the header is an impossible size).');
          if (data.length - off < 12 + lText) break;
          let p = off + 8 + lText;
          const nRef = data.readInt32LE(p); p += 4;
          const refs = [];
          if (nRef < 0 || nRef > 1e6) throw new Error('This BAM file is damaged (too many reference sequences).');
          let ok = true;
          for (let i = 0; i < nRef; i++) {
            if (data.length - p < 4) { ok = false; break; }
            const ln = data.readInt32LE(p);
            if (ln < 1 || ln > 65536) throw new Error('This BAM file is damaged (a reference name has an impossible length).');
            if (data.length - p < 8 + ln) { ok = false; break; }
            refs.push({ name: data.toString('latin1', p + 4, p + 4 + ln - 1), length: data.readInt32LE(p + 4 + ln) });
            p += 8 + ln;
          }
          if (!ok) break;
          off = p; haveHeader = true;
          if (onHeader(refs) === false) return;
        } else {
          if (data.length - off < 4) break;
          const size = data.readInt32LE(off);
          if (size < 33 || size > MAX_RECORD) throw new Error('This BAM file is damaged (a read has an impossible size).');
          if (data.length - off < 4 + size) break;
          const b = off + 4;
          const lName = data[b + 8], nCig = data.readUInt16LE(b + 12), lSeq = data.readInt32LE(b + 16);
          if (lSeq < 0 || 32 + lName + nCig * 4 + ((lSeq + 1) >> 1) + lSeq > size) throw new Error('This BAM file is damaged (a read is longer than its record).');
          let p = b + 32 + lName;
          const cigar = [];
          for (let i = 0; i < nCig; i++, p += 4) { const v = data.readUInt32LE(p); cigar.push([v >>> 4, v & 15]); }
          const seqBytes = (lSeq + 1) >> 1;
          let seq = '';
          for (let i = 0; i < lSeq; i++) { const c = data[p + (i >> 1)]; seq += SEQ_CODES[i & 1 ? c & 15 : c >> 4]; }
          p += seqBytes;
          const qual = data.subarray(p, p + lSeq);
          const rec = { refID: data.readInt32LE(b), pos: data.readInt32LE(b + 4), mapq: data[b + 9], flag: data.readUInt16LE(b + 14), cigar, seq, qual, name: data.toString('latin1', b + 32, b + 32 + lName - 1) };
          off += 4 + size;
          if (onRecord(rec) === false) return;
        }
      }
    }
    if (!haveHeader) throw new Error('This is not a BAM file.');
  } finally { fs.closeSync(fd); }
}

function header(path) {
  let references = null;
  scan(path, refs => { references = refs; return false; }, () => false);
  return { references };
}

// A small deterministic generator, so the same file always gives the same sample of reads.
function rng(seed) { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; }

function analyze(path, opts) {
  const o = Object.assign({ minBq: 20, maxReads: 6000, minVarFreq: 0.05, minVarReads: 2, minVarDepth: 10 }, opts || {});
  const refSeq = o.refSeq ? String(o.refSeq).toUpperCase() : null;
  let references = null, target = -1, length = 0;
  let coverage = null, counts = null, dels = null, inss = null;      // counts: 5 per position (A C G T N)
  let reads = 0, used = 0, kept = 0;
  const sample = [], rand = rng(12345);
  const BASE = { A: 0, C: 1, G: 2, T: 3 };
  scan(path, refs => {
    references = refs;
    if (o.refIndex != null && refs[o.refIndex]) target = o.refIndex;
    else if (o.refName) target = refs.findIndex(r => r.name === o.refName);
    if (target < 0 && refSeq) target = refs.findIndex(r => r.length === refSeq.length);
    if (target < 0) target = 0;
    if (!refs.length) throw new Error('This BAM file has no reference sequences.');
    length = refs[target].length;
    if (length > MAX_REF) throw new Error('The reference "' + refs[target].name + '" is ' + length.toLocaleString('en-US') + ' bp. CloneBio\'s BAM view is made for plasmid-sized references (up to 2 Mbp).');
    coverage = new Int32Array(length); counts = new Int32Array(length * 5); dels = new Int32Array(length); inss = new Int32Array(length + 1);
  }, rec => {
    if (rec.refID !== target) return;
    reads++;
    if (rec.flag & SKIP_FLAGS) return;
    used++;
    let ref = rec.pos, q = 0;
    const mismatches = [], insertions = [];
    for (const [len, op] of rec.cigar) {
      const c = CIGAR_OPS[op];
      if (c === 'M' || c === '=' || c === 'X') {
        for (let i = 0; i < len; i++) {
          const rp = ref + i;
          if (rp < 0 || rp >= length) continue;
          coverage[rp]++;
          const base = rec.seq[q + i];
          if (rec.qual[q + i] >= o.minBq) {
            const k = BASE[base];
            counts[rp * 5 + (k == null ? 4 : k)]++;
            if (refSeq && k != null && refSeq[rp] !== base && refSeq[rp] !== 'N') mismatches.push([rp, base]);
          }
        }
        ref += len; q += len;
      } else if (c === 'I') { insertions.push(ref); if (ref >= 0 && ref <= length) inss[ref]++; q += len; }
      else if (c === 'S') q += len;
      else if (c === 'D') { for (let i = 0; i < len; i++) if (ref + i >= 0 && ref + i < length) dels[ref + i]++; ref += len; }
      else if (c === 'N') ref += len;
    }
    // keep a fair sample of at most maxReads reads (reservoir sampling)
    const entry = () => ({ pos: rec.pos, end: ref, reverse: !!(rec.flag & 16), mapq: rec.mapq, cigar: rec.cigar.map(([l, op]) => l + CIGAR_OPS[op]).join(''), mismatches, insertions });
    kept++;
    if (sample.length < o.maxReads) sample.push(entry());
    else { const j = Math.floor(rand() * kept); if (j < o.maxReads) sample[j] = entry(); }
  });
  const variants = [];
  for (let p = 0; p < length; p++) {
    const depth = coverage[p];
    if (depth < o.minVarDepth) continue;
    const total = counts[p * 5] + counts[p * 5 + 1] + counts[p * 5 + 2] + counts[p * 5 + 3];
    if (refSeq && total) {
      for (let k = 0; k < 4; k++) {
        const base = 'ACGT'[k];
        const c = counts[p * 5 + k];
        if (base !== refSeq[p] && c >= o.minVarReads && c / total >= o.minVarFreq) variants.push({ pos: p, type: 'SNV', ref: refSeq[p], alt: base, count: c, depth: total, frequency: c / total });
      }
    }
    if (dels[p] >= o.minVarReads && dels[p] / (depth + dels[p]) >= o.minVarFreq) variants.push({ pos: p, type: 'deletion', ref: refSeq ? refSeq[p] : '', alt: '-', count: dels[p], depth: depth + dels[p], frequency: dels[p] / (depth + dels[p]) });
  }
  // insertions: extra bases between position p - 1 and p, in enough of the reads covering that place
  for (let p = 1; p < length; p++) {
    const depth = Math.max(coverage[p - 1], coverage[p]);
    if (depth >= o.minVarDepth && inss[p] >= o.minVarReads && inss[p] / depth >= o.minVarFreq) variants.push({ pos: p, type: 'insertion', ref: '', alt: '+', count: inss[p], depth, frequency: inss[p] / depth });
  }
  variants.sort((a, b) => a.pos - b.pos);
  return { references, refIndex: target, name: references[target].name, length, reads, used, coverage, variants, sample };
}

// The BAM bin of the interval [beg, end) (0-based, half open): the smallest bin of the binning scheme that holds it.
// Source: SAM/BAM Format Specification Working Group, "Sequence Alignment/Map Format Specification", section 5.3 (reg2bin); Li H et al. (2009) Bioinformatics 25:2078-2079.
function reg2bin(beg, end) {
  --end;
  if (beg >> 14 === end >> 14) return ((1 << 15) - 1) / 7 + (beg >> 14);
  if (beg >> 17 === end >> 17) return ((1 << 12) - 1) / 7 + (beg >> 17);
  if (beg >> 20 === end >> 20) return ((1 << 9) - 1) / 7 + (beg >> 20);
  if (beg >> 23 === end >> 23) return ((1 << 6) - 1) / 7 + (beg >> 23);
  if (beg >> 26 === end >> 26) return ((1 << 3) - 1) / 7 + (beg >> 26);
  return 0;
}

module.exports = { header, analyze, scan, reg2bin, MAX_REF };
