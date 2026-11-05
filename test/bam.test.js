const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { bam } = require('./helpers/bamwriter.js');
const B = require('../electron/bam.js');

let seed = 5;
const rnd = () => (seed = (Math.imul(seed, 1103515245) + 12345) >>> 0) / 4294967296;
const ref = Array.from({ length: 400 }, () => 'ACGT'[Math.floor(rnd() * 4)]).join('');
const tmp = bytes => { const p = path.join(os.tmpdir(), 'cb-test-' + process.pid + '-' + Math.floor(rnd() * 1e9) + '.bam'); fs.writeFileSync(p, bytes); return p; };
const sub = (s, pos, base) => s.slice(0, pos) + base + s.slice(pos + 1);

function scenario() {
  const reads = [];
  // 30 clean reads and 12 that carry a G>other change at one position, over 100..250
  const alt = ref[180] === 'A' ? 'C' : 'A';
  for (let i = 0; i < 40; i++) {
    let s = ref.slice(100, 250);
    if (i < 14) s = sub(s, 80, alt);                    // 14 of 40 carry the change at reference 180
    reads.push({ refID: 0, pos: 100, cigar: '150M', seq: s, name: 'r' + i, flag: i % 2 ? 16 : 0 });
  }
  // a read with soft clips, an insertion and a deletion: ref 300..330 | 5S 10M 2I 8M 3D 12M
  const s2 = 'TTTTT' + ref.slice(300, 310) + 'GG' + ref.slice(310, 318) + ref.slice(321, 333);
  reads.push({ refID: 0, pos: 300, cigar: '5S10M2I8M3D12M', seq: s2, name: 'cx' });
  // reads that must not count: duplicate, secondary, unmapped-flag, and another reference
  reads.push({ refID: 0, pos: 100, cigar: '150M', seq: ref.slice(100, 250), flag: 0x400, name: 'dup' });
  reads.push({ refID: 0, pos: 100, cigar: '150M', seq: ref.slice(100, 250), flag: 0x100, name: 'sec' });
  reads.push({ refID: 1, pos: 10, cigar: '50M', seq: ref.slice(10, 60), name: 'other' });
  // low quality base: must not count as a mismatch
  const lowq = new Array(150).fill(30); lowq[10] = 5;
  reads.push({ refID: 0, pos: 100, cigar: '150M', seq: sub(ref.slice(100, 250), 10, ref[110] === 'T' ? 'G' : 'T'), qual: lowq, name: 'lowq' });
  return { reads, alt };
}

test('BAM reader: references, coverage, filtered reads, cigar operations and variants', () => {
  const { reads, alt } = scenario();
  const file = tmp(bam([{ name: 'plasmid', length: 400 }, { name: 'second', length: 100 }], reads, 700));   // several BGZF blocks
  try {
    assert.deepStrictEqual(B.header(file).references, [{ name: 'plasmid', length: 400 }, { name: 'second', length: 100 }]);
    const a = B.analyze(file, { refSeq: ref });
    assert.strictEqual(a.name, 'plasmid');
    assert.strictEqual(a.reads, 40 + 1 + 1 + 1 + 1);                // 40 + complex + dup + secondary + low-quality (the other-reference read is not on this reference)
    assert.strictEqual(a.used, 40 + 1 + 1);                         // dup and secondary are left out
    // coverage: expected from the reads that count
    const exp = new Array(400).fill(0);
    for (let p = 100; p < 250; p++) exp[p] += 41;                   // 40 clean/changed reads + the low-quality one
    for (const [from, to] of [[300, 310], [310, 318], [321, 333]]) for (let p = from; p < to; p++) exp[p]++;
    assert.deepStrictEqual(Array.from(a.coverage), exp);
    // the variant: 14 of 41 reads at position 180
    const v = a.variants.filter(x => x.type === 'SNV');
    assert.strictEqual(v.length, 1);
    assert.deepStrictEqual([v[0].pos, v[0].ref, v[0].alt, v[0].count, v[0].depth], [180, ref[180], alt, 14, 41]);
    // deletion at 318..320 seen in one read only: below the thresholds
    assert.strictEqual(a.variants.filter(x => x.type === 'deletion').length, 0);
    // sampled reads: mismatches, insertion and end positions of the complex read
    const cx = a.sample.find(r => r.cigar === '5S10M2I8M3D12M');
    assert.deepStrictEqual([cx.pos, cx.end], [300, 333]);
    assert.deepStrictEqual(cx.insertions, [310]);
    assert.deepStrictEqual(cx.mismatches, []);
    assert.strictEqual(a.sample.filter(r => r.mismatches.length).length, 14);   // the low-quality change is not reported
    assert.strictEqual(a.sample.filter(r => r.reverse).length, 20);
    // the other reference, chosen by name
    const b = B.analyze(file, { refName: 'second' });
    assert.deepStrictEqual([b.name, b.used], ['second', 1]);
  } finally { fs.unlinkSync(file); }
});

test('BAM reader: not a BAM, a huge reference, and a sample that never exceeds the limit', () => {
  const junk = tmp(Buffer.from('this is not a BAM file at all'));
  try { assert.throws(() => B.header(junk), /not a BAM/); } finally { fs.unlinkSync(junk); }
  const big = tmp(bam([{ name: 'chr', length: 5e6 }], []));
  try { assert.throws(() => B.analyze(big, {}), /plasmid-sized/); } finally { fs.unlinkSync(big); }
  const many = [];
  for (let i = 0; i < 500; i++) many.push({ refID: 0, pos: (i * 7) % 300, cigar: '50M', seq: ref.slice((i * 7) % 300, (i * 7) % 300 + 50), name: 'm' + i });
  const file = tmp(bam([{ name: 'plasmid', length: 400 }], many));
  try {
    const a = B.analyze(file, { refSeq: ref, maxReads: 100 });
    assert.strictEqual(a.used, 500);
    assert.strictEqual(a.sample.length, 100);
    assert.deepStrictEqual(B.analyze(file, { refSeq: ref, maxReads: 100 }).sample, a.sample);      // the same file gives the same sample
  } finally { fs.unlinkSync(file); }
});

test('BAM reader: a damaged read size is an error, not an endless loop', () => {
  const zlib = require('node:zlib');
  const hdr = Buffer.concat([Buffer.from('BAM\x01', 'latin1'), Buffer.alloc(4), (() => { const b = Buffer.alloc(4); b.writeInt32LE(0); return b; })()]);
  const bad = Buffer.alloc(4); bad.writeInt32LE(-4);
  const raw = Buffer.concat([hdr, bad, Buffer.alloc(40)]);
  const def = zlib.deflateRawSync(raw);
  const head = Buffer.alloc(18); head[0] = 31; head[1] = 139; head[2] = 8; head[3] = 4; head.writeUInt16LE(6, 10); head[12] = 66; head[13] = 67; head.writeUInt16LE(2, 14); head.writeUInt16LE(18 + def.length + 8 - 1, 16);
  const tail = Buffer.alloc(8); tail.writeUInt32LE(zlib.crc32 ? zlib.crc32(raw) : 0, 0); tail.writeUInt32LE(raw.length, 4);
  const file = tmp(Buffer.concat([head, def, tail]));
  try { assert.throws(() => B.scan(file, () => {}, () => {}), /impossible size/i); }
  finally { fs.unlinkSync(file); }
});
