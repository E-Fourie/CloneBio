// Property catalogue P6, P7, P12, P13, P15, P16 (Wave 0 spec 03, section 9): file round trips, editing, PCR and assembly.
const assert = require('node:assert');
const { property } = require('../lib/property.js');
const P = require('../lib/prng.js');
const fmt = require('../../app/js/core/formats.js');
const edit = require('../../app/js/core/edit.js');
const pcr = require('../../app/js/core/pcr.js');
const dna = require('../../app/js/core/dna.js');
const asm = require('../../app/js/core/assembly.js');

const F = 'test/property/documents.test.js';
const DATE = { date: new Date(2026, 0, 1) };

// a random document in the reader's own shape, built through makeDoc
function randomDoc(r) {
  const seq = P.dnaString(r, 200, 1500), n = seq.length, feats = [];
  for (let i = 0; i < P.int(r, 0, 6); i++) {
    const len = P.int(r, 10, 120), from = P.int(r, 0, n - len), strand = P.pick(r, [1, -1]);
    const locs = r() < 0.3 && len > 40 ? [{ from, to: from + 15, strand }, { from: from + 25, to: from + len, strand }] : [{ from, to: from + len, strand }];
    const ordered = strand === -1 ? locs.slice().reverse() : locs;
    feats.push({ type: P.pick(r, ['CDS', 'gene', 'misc_feature']), name: 'f' + i, strand, locations: ordered, qualifiers: { label: ['f' + i] } });
  }
  return fmt.makeDoc({ name: 'rnd' + P.int(r, 0, 99), seq, circular: r() < 0.5, features: feats });
}
const shape = d => ({ seq: d.seq, circular: !!d.circular, f: d.features.map(f => [f.type, f.locations.map(l => [l.from, l.to, l.strand])]) });
const ext = { gbk: '.gb', embl: '.embl', gff3: '.gff3', fa: '.fa' };
const write = { gbk: d => fmt.writeGenBank(d, DATE), embl: d => fmt.writeEmbl(d), gff3: d => fmt.writeGff3(d), fa: d => fmt.writeFasta(d) };
const reread = (id, d) => fmt.parse('x' + ext[id], new Uint8Array(Buffer.from(write[id](d), 'utf8'))).docs[0];

for (const id of ['gbk', 'embl', 'gff3', 'fa']) {
  property('P6 parse(write(doc)) keeps the sequence' + (id === 'fa' ? '' : ', topology and feature locations') + ' (' + id + ')', {
    file: F, iterations: 100, gen: randomDoc, shrink: () => [],
    check: d => {
      const a = shape(d), b = shape(reread(id, d));
      assert.strictEqual(b.seq, a.seq, 'sequence');
      if (id === 'fa') return;
      assert.strictEqual(b.circular, a.circular, 'topology');
      assert.deepStrictEqual(b.f, a.f, 'features');
    },
  });
  property('P7 writing is idempotent: write(parse(write(doc))) equals write(doc) (' + id + ')', {
    file: F, iterations: 100, gen: randomDoc, shrink: () => [],
    check: d => { const once = write[id](d); assert.strictEqual(write[id](reread(id, d)), once); },
  });
}

property('P12 edit then undo restores the document, redo restores the edit', {
  file: F, iterations: 100, shrink: () => [],
  gen: r => ({ doc: randomDoc(r), ops: Array.from({ length: P.int(r, 1, 20) }, () => ({ kind: P.pick(r, ['ins', 'del']), at: r(), len: P.int(r, 1, 12), text: P.dnaString(r, 1, 12) })) }),
  check: x => {
    const h = edit.createHistory(x.doc, null);
    let cur = x.doc; const states = [x.doc];
    for (const o of x.ops) {
      const n = cur.seq.length, p = Math.floor(o.at * n);
      cur = o.kind === 'ins' ? edit.insert(cur, p, o.text) : edit.remove(cur, p, Math.min(n - 1, p + o.len));
      if (cur.seq.length === 0) return;
      h.commit(cur, null, null, o.kind); states.push(cur);
    }
    for (let i = states.length - 1; i > 0; i--) assert.deepStrictEqual(h.undo().doc, states[i - 1], 'undo step ' + i);
    for (let i = 1; i < states.length; i++) assert.deepStrictEqual(h.redo().doc, states[i], 'redo step ' + i);
  },
});

property('P13 inserting text and deleting it again is the identity, features included', {
  file: F, iterations: 100, shrink: () => [],
  gen: r => ({ doc: randomDoc(r), at: r(), text: P.dnaString(r, 1, 30) }),
  check: x => {
    const p = Math.floor(x.at * x.doc.seq.length);
    const back = edit.remove(edit.insert(x.doc, p, x.text), p, p + x.text.length);
    assert.deepStrictEqual(shape(back), shape(x.doc));
  },
});

property('P15 a PCR product from primers on the template spans exactly start to end and carries both primers', {
  file: F, iterations: 100, shrink: () => [],
  gen: r => { const seq = P.dnaString(r, 300, 1500), a = P.int(r, 0, seq.length - 120), b = a + P.int(r, 80, 119); return { seq, a, b }; },
  check: x => {
    const doc = { seq: x.seq, circular: false, features: [] };
    const f = x.seq.slice(x.a, x.a + 20), rv = dna.reverseComplement(x.seq.slice(x.b - 20, x.b));
    const out = pcr.pcr(doc, [{ name: 'F', seq: f }, { name: 'R', seq: rv }]);
    const hit = out.find(p => p.size === x.b - x.a);
    assert.ok(hit, 'a product of the expected size exists');
    assert.strictEqual(hit.seq, x.seq.slice(x.a, x.b));
    assert.ok(hit.seq.startsWith(f) && hit.seq.endsWith(dna.reverseComplement(rv)));
  },
});

// P16: parts with distinct non-palindromic four-base overhangs, chained in a ring, give one circle of the expected length
property('P16 Golden Gate style parts with matching distinct overhangs make a circle of the expected total length', {
  file: F, iterations: 60, shrink: () => [],
  gen: r => {
    const n = P.int(r, 2, 6), pool = ['AATG', 'GCTT', 'TACA', 'CCAG', 'GTAC', 'TGCC', 'ATCG', 'CAAT'].filter(o => o !== dna.reverseComplement(o));
    return { overhangs: P.subset(r, pool, n), bodies: Array.from({ length: n }, () => P.dnaString(r, 10, 80)) };
  },
  check: x => {
    const n = x.overhangs.length;
    const frags = x.bodies.map((body, i) => asm.fragmentWithEnds(body, { kind: '5', seq: x.overhangs[i] }, { kind: '5', seq: dna.reverseComplement(x.overhangs[(i + 1) % n]) }));
    const rings = asm.assembleCircular(frags, { limit: 50 });
    assert.ok(rings.length >= 1, 'at least one ring');
    const expected = x.bodies.reduce((t, b) => t + b.length, 0) + 4 * n;
    assert.ok(rings.some(ring => ring.seq.length === expected), 'a ring of ' + expected + ' bases; got ' + rings.map(q => q.seq.length).join());
  },
});
