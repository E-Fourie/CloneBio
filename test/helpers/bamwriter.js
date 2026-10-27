// Writes small BAM files for the tests (BGZF blocks around BAM records), so the reader can be checked without any outside file.
const zlib = require('node:zlib');

const TABLE = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
function crc32(buf) { let c = 0xFFFFFFFF; for (const b of buf) c = TABLE[(c ^ b) & 255] ^ (c >>> 8); return (c ^ 0xFFFFFFFF) >>> 0; }

function bgzfBlock(data) {
  const body = zlib.deflateRawSync(data);
  const out = Buffer.alloc(18 + body.length + 8);
  out.set([31, 139, 8, 4, 0, 0, 0, 0, 0, 255, 6, 0, 66, 67, 2, 0]);
  out.writeUInt16LE(out.length - 1, 16);
  body.copy(out, 18);
  out.writeUInt32LE(crc32(data), 18 + body.length);
  out.writeUInt32LE(data.length, 22 + body.length);
  return out;
}
const EOF = Buffer.from('1f8b08040000000000ff0600424302001b0003000000000000000000', 'hex');

const SEQ_CODES = '=ACMGRSVTWYHKDBN', OPS = 'MIDNSHP=X';
function record(r) {
  const name = Buffer.from(r.name + '\0', 'latin1');
  const cig = r.cigar.match(/\d+[MIDNSHP=X]/g) || [];
  const cigBuf = Buffer.alloc(4 * cig.length);
  cig.forEach((c, i) => cigBuf.writeUInt32LE((parseInt(c, 10) << 4 | OPS.indexOf(c.slice(-1))) >>> 0, 4 * i));
  const n = r.seq.length, seqBuf = Buffer.alloc((n + 1) >> 1);
  for (let i = 0; i < n; i++) { const c = SEQ_CODES.indexOf(r.seq[i]); seqBuf[i >> 1] |= i & 1 ? c : c << 4; }
  const qual = Buffer.from(r.qual || new Array(n).fill(30));
  const size = 32 + name.length + cigBuf.length + seqBuf.length + qual.length;
  const b = Buffer.alloc(4 + size);
  b.writeInt32LE(size, 0);
  b.writeInt32LE(r.refID, 4); b.writeInt32LE(r.pos, 8);
  b[12] = name.length; b[13] = r.mapq == null ? 60 : r.mapq; b.writeUInt16LE(4680, 14);
  b.writeUInt16LE(cig.length, 16); b.writeUInt16LE(r.flag || 0, 18); b.writeInt32LE(n, 20);
  b.writeInt32LE(-1, 24); b.writeInt32LE(-1, 28); b.writeInt32LE(0, 32);
  name.copy(b, 36); cigBuf.copy(b, 36 + name.length); seqBuf.copy(b, 36 + name.length + cigBuf.length); qual.copy(b, 36 + name.length + cigBuf.length + seqBuf.length);
  return b;
}

// refs: [{ name, length }]; reads: [{ refID, pos, cigar, seq, qual?, flag?, mapq?, name }]. `blockSize` makes the records span several BGZF blocks.
function bam(refs, reads, blockSize) {
  const text = Buffer.from('@HD\tVN:1.6\n');
  const parts = [Buffer.from('BAM\x01', 'latin1')];
  const l = Buffer.alloc(4); l.writeInt32LE(text.length); parts.push(l, text);
  const nr = Buffer.alloc(4); nr.writeInt32LE(refs.length); parts.push(nr);
  for (const r of refs) { const nm = Buffer.from(r.name + '\0', 'latin1'), h = Buffer.alloc(4); h.writeInt32LE(nm.length); const ln = Buffer.alloc(4); ln.writeInt32LE(r.length); parts.push(h, nm, ln); }
  for (const r of reads) parts.push(record(r));
  const all = Buffer.concat(parts), size = blockSize || 60000, out = [];
  for (let i = 0; i < all.length; i += size) out.push(bgzfBlock(all.subarray(i, i + size)));
  out.push(EOF);
  return Buffer.concat(out);
}
module.exports = { bam };
