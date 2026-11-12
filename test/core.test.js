const test = require('node:test');
const assert = require('node:assert');
const dna = require('../app/js/core/dna.js');
const enz = require('../app/js/core/enzymes.js');
const fmt = require('../app/js/core/formats.js');
const orfs = require('../app/js/core/orfs.js');

// Deterministic pseudo-random sequence so failures reproduce.
function randomSeq(n, seed) {
  let x = seed >>> 0;
  let s = '';
  for (let i = 0; i < n; i++) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; s += 'ACGT'[x >>> 30]; }
  return s;
}

test('translation, including ambiguity codes', () => {
  assert.strictEqual(dna.translate('ATGGCCTAA'), 'MA*');
  assert.strictEqual(dna.translate('GCN'), 'A');
  assert.strictEqual(dna.translate('NNN'), 'X');
  assert.strictEqual(dna.translate('AAATGA', 3), '*');
  assert.strictEqual(dna.reverseComplement('AAGCTTN'), 'NAAGCTT');
});

test('cleaning counts letters that are not nucleotide codes', () => {
  assert.deepStrictEqual(dna.cleanDna('ac gt\n12 XQ'), { seq: 'ACGTNN', invalid: 2 });
});

test('cut positions for known enzymes', () => {
  const at = (name, seq, circ) => enz.findSites(seq, circ, enz.byName[name]);
  // EcoRI G^AATTC: top cut after G, bottom cut 4 further on (5' overhang)
  let s = at('EcoRI', 'AAGAATTCAA', false)[0];
  assert.deepStrictEqual([s.from, s.to, s.strand, s.cutTop, s.cutBottom], [2, 8, 1, 3, 7]);
  assert.strictEqual(enz.overhangKind(enz.byName.EcoRI), "5'");
  assert.strictEqual(enz.overhangSequence('AAGAATTCAA', s), 'AATT');
  // PstI CTGCA^G: 3' overhang
  s = at('PstI', 'AACTGCAGAA', false)[0];
  assert.deepStrictEqual([s.cutTop, s.cutBottom], [7, 3]);
  assert.strictEqual(enz.overhangKind(enz.byName.PstI), "3'");
  // BsaI GGTCTC(1/5) cuts downstream: forward site then the same site on the other strand
  s = at('BsaI', 'AAGGTCTCAAAAAAAAAA', false)[0];
  assert.deepStrictEqual([s.strand, s.cutTop, s.cutBottom], [1, 9, 13]);
  s = at('BsaI', dna.reverseComplement('AAGGTCTCAAAAAAAAAA'), false)[0];
  assert.strictEqual(s.strand, -1);
  assert.deepStrictEqual([s.cutTop, s.cutBottom], [18 - 13, 18 - 9]);
  // cuts before the site: MboI ^GATC on both strands, and TspRI NNCASTGNN^ with its long 3' overhang
  s = at('MboI', 'AAGATCAA', false)[0];
  assert.deepStrictEqual([s.cutTop, s.cutBottom], [2, 6]);
  s = at('TspRI', 'AAAACACTGAAAAA', false)[0];
  assert.deepStrictEqual([s.cutTop, s.cutBottom, enz.overhangKind(enz.byName.TspRI)], [4 + 7, 4 - 2, "3'"]);
  // blunt: EcoRV GAT^ATC
  s = at('EcoRV', 'AAGATATCAA', false)[0];
  assert.deepStrictEqual([s.cutTop, s.cutBottom], [5, 5]);
  assert.strictEqual(enz.overhangKind(enz.byName.EcoRV), 'blunt');
});

test('degenerate sites match every allowed base', () => {
  const hits = seq => enz.findSites(seq, false, enz.byName.HincII).length;   // GTYRAC
  assert.strictEqual(hits('AAGTTAACAA'), 1);   // GTTAAC
  assert.strictEqual(hits('AAGTCGACAA'), 1);   // GTCGAC
  assert.strictEqual(hits('AAGTAAACAA'), 0);
});

test('mirror property: reverse-complementing a sequence mirrors every cut, for every enzyme', () => {
  const seq = randomSeq(6000, 7);
  const rc = dna.reverseComplement(seq), n = seq.length;
  for (const circular of [false, true]) {
    for (const e of enz.catalog) {
      // A palindromic site is read both ways at once, so which strand it is reported on carries no meaning.
      const pal = enz.isPalindrome(e.site);
      const a = enz.findSites(seq, circular, e).map(s => [n - s.cutBottom, n - s.cutTop, pal ? 0 : -s.strand].join()).sort();
      const b = enz.findSites(rc, circular, e).map(s => [s.cutTop, s.cutBottom, pal ? 0 : s.strand].join()).sort();
      const norm = list => list.map(x => x.split(',').map((v, i) => (i < 2 && circular ? ((Number(v) % n) + n) % n : Number(v))).join()).sort();
      assert.deepStrictEqual(norm(b), norm(a), e.name + (circular ? ' circular' : ' linear'));
    }
  }
});

test('rotation property: turning a circular sequence moves every cut by the same amount', () => {
  const seq = randomSeq(3000, 11), n = seq.length, k = 1234;
  const turned = seq.slice(k) + seq.slice(0, k);
  for (const e of enz.catalog) {
    const a = enz.findSites(seq, true, e).map(s => [(s.cutTop - k + n) % n, (s.cutBottom - k + n) % n, s.strand].join()).sort();
    const b = enz.findSites(turned, true, e).map(s => [s.cutTop, s.cutBottom, s.strand].join()).sort();
    assert.deepStrictEqual(b, a, e.name);
  }
});

test('a site over the origin of a circular sequence is found; on a linear one it is not', () => {
  const circ = enz.findSites('ATTCAAAAAAGA', true, enz.byName.EcoRI);   // ...GA|ATTC... wraps
  assert.strictEqual(circ.length, 1);
  assert.deepStrictEqual([circ[0].from, circ[0].to], [10, 4]);
  assert.strictEqual(enz.findSites('ATTCAAAAAAGA', false, enz.byName.EcoRI).length, 0);
});

test('digests: fragment sizes add up to the molecule', () => {
  const seq = 'A'.repeat(100) + 'GAATTC' + 'A'.repeat(100) + 'AAGCTT' + 'A'.repeat(94);   // 306 bp
  const E = enz.enzymesNamed(['EcoRI', 'HindIII']);
  const circ = enz.digest(seq, true, E);
  assert.deepStrictEqual(circ.map(f => f.length), [106, 200]);
  assert.strictEqual(circ.reduce((t, f) => t + f.length, 0), seq.length);
  const lin = enz.digest(seq, false, E);
  assert.deepStrictEqual(lin.map(f => f.length), [101, 106, 99]);
  assert.strictEqual(lin.reduce((t, f) => t + f.length, 0), seq.length);
  assert.strictEqual(enz.digest(seq, true, enz.enzymesNamed(['EcoRI']))[0].length, seq.length);   // one cut: one linear piece
  assert.strictEqual(enz.digest(seq, true, enz.enzymesNamed(['NotI']))[0].uncut, true);
});

test('GenBank: tricky locations and wrapped qualifiers', () => {
  assert.deepStrictEqual(fmt.parseLocation('complement(join(1..5,8..10))').map(p => [p.from, p.to, p.strand]), [[7, 10, -1], [0, 5, -1]]);
  assert.deepStrictEqual(fmt.parseLocation('join(complement(1..5),8..10)').map(p => [p.from, p.to, p.strand]), [[0, 5, -1], [7, 10, 1]]);
  assert.deepStrictEqual(fmt.parseLocation('<1..>20').map(p => [p.from, p.to]), [[0, 20]]);
  assert.deepStrictEqual(fmt.parseLocation('42').map(p => [p.from, p.to]), [[41, 42]]);
  assert.strictEqual(fmt.parseLocation('J00194.1:100..202'), null);
});

test('GenBank round trip keeps sequence, topology, features, strands and qualifiers', () => {
  const seq = randomSeq(250, 3);
  const doc = fmt.makeDoc({
    name: 'rt test', seq, circular: true,
    features: [
      { type: 'CDS', name: 'geneA', strand: 1, locations: [{ from: 10, to: 100, strand: 1 }], qualifiers: { label: ['geneA'], codon_start: ['1'], note: ['x '.repeat(60).trim()] } },
      { type: 'promoter', name: 'pX', strand: -1, locations: [{ from: 120, to: 160, strand: -1 }], qualifiers: { label: ['pX'] }, color: '#112233' },
      { type: 'misc_feature', name: 'over origin', strand: 1, locations: [{ from: 240, to: 5, strand: 1 }], qualifiers: { label: ['over origin'] } },
      { type: 'misc_feature', name: 'no direction', strand: 0, locations: [{ from: 30, to: 40, strand: 0 }], qualifiers: { label: ['no direction'] } },
      { type: 'CDS', name: 'split', strand: -1, locations: [{ from: 170, to: 190, strand: -1 }, { from: 200, to: 230, strand: -1 }].reverse(), qualifiers: { label: ['split'] } }
    ]
  });
  const text = fmt.writeGenBank(doc);
  const back = fmt.parseGenBank(text)[0];
  assert.strictEqual(back.seq, seq);
  assert.strictEqual(back.circular, true);
  assert.strictEqual(back.name, 'rt_test');
  assert.strictEqual(back.features.length, 5);
  const [a, b, c, u, d] = back.features;
  assert.deepStrictEqual([u.strand, u.locations[0].strand, u.qualifiers.clonebio_direction], [0, 0, undefined]);
  assert.deepStrictEqual(a.qualifiers.note, doc.features[0].qualifiers.note);
  assert.deepStrictEqual([b.strand, b.color], [-1, '#112233']);
  // the feature that crossed the origin comes back as two joined parts covering the same bases
  assert.deepStrictEqual(c.locations.map(l => [l.from, l.to]), [[240, 250], [0, 5]]);
  assert.deepStrictEqual(d.locations.map(l => [l.from, l.to]), doc.features[4].locations.map(l => [l.from, l.to]));
  // writing again gives identical text
  assert.strictEqual(fmt.writeGenBank(back, { date: new Date(2026, 0, 1) }), fmt.writeGenBank(fmt.parseGenBank(fmt.writeGenBank(back, { date: new Date(2026, 0, 1) }))[0], { date: new Date(2026, 0, 1) }));
});

test('FASTA read and write', () => {
  const docs = fmt.parseFasta('>a first\nATGC\nAT\n>p\nMKTAYI\n');
  assert.deepStrictEqual(docs.map(d => [d.name, d.molecule, d.seq]), [['a', 'DNA', 'ATGCAT'], ['p', 'protein', 'MKTAYI']]);
  assert.strictEqual(fmt.writeFasta(docs[0]), '>a first\nATGCAT\n');   // the header text survives a re-save (spec 02, 6.5)
  assert.strictEqual(fmt.writeFasta(Object.assign({}, docs[0], { meta: {} })), '>a\nATGCAT\n');
});

// Builds a .dna file in memory, for tests only: CloneBio never writes this format.
function buildDna({ seq, circular, featuresXml, primersXml, protein }) {
  const enc = new TextEncoder();
  const packets = [];
  const pk = (type, bytes) => { const b = new Uint8Array(5 + bytes.length); b[0] = type; new DataView(b.buffer).setUint32(1, bytes.length); b.set(bytes, 5); packets.push(b); };
  pk(0x09, new Uint8Array(14));
  const body = enc.encode(protein || seq); const s = new Uint8Array(1 + body.length); s[0] = circular ? 3 : 2; s.set(body, 1); pk(protein ? 0x15 : 0x00, s);
  if (featuresXml) pk(0x0a, enc.encode(featuresXml));
  if (primersXml) pk(0x05, enc.encode(primersXml));
  pk(0x06, enc.encode('<Notes/>'));
  const out = new Uint8Array(packets.reduce((t, p) => t + p.length, 0)); let o = 0;
  for (const p of packets) { out.set(p, o); o += p.length; }
  return out;
}

test('.dna: sequence, topology, features, qualifiers and primers', () => {
  const seq = randomSeq(300, 5);
  const bytes = buildDna({
    seq, circular: true,
    featuresXml: '<Features nextValidID="3"><Feature recentID="0" name="Amp &amp; R" directionality="2" type="CDS"><Segment range="11-100" color="#7fc48f" type="standard"/><Q name="label"><V text="AmpR"/></Q><Q name="codon_start"><V int="1"/></Q></Feature>' +
      '<Feature name="split" directionality="1" type="misc_feature"><Segment range="280-300" color="#aaaaaa"/><Segment range="1-20" color="#aaaaaa"/></Feature></Features>',
    primersXml: '<Primers><Primer name="fwd" sequence="' + seq.slice(0, 20) + '"><BindingSite location="0-19" boundStrand="0" annealedBases="' + seq.slice(0, 20) + '"/><BindingSite location="100-109" boundStrand="1" annealedBases="' + seq.slice(0, 10) + '"/></Primer></Primers>'
  });
  assert.strictEqual(fmt.isLegacyDna(bytes), true);
  const r = fmt.parse('thing.dna', bytes);
  assert.strictEqual(r.format, 'dna');
  const d = r.docs[0];
  assert.deepStrictEqual([d.name, d.seq, d.circular], ['thing', seq, true]);
  assert.deepStrictEqual(d.features.filter(f => f.type !== 'primer_bind').map(f => [f.name, f.type, f.strand, f.locations.map(l => [l.from, l.to])]), [['Amp & R', 'CDS', -1, [[10, 100]]], ['split', 'misc_feature', 1, [[279, 300], [0, 20]]]]);
  // the primer's binding site is also a feature, so it is drawn and saved to GenBank
  const pb = d.features.filter(f => f.type === 'primer_bind');
  assert.deepStrictEqual(pb.map(f => [f.name, f.strand, f.locations[0].from, f.locations[0].to, f.qualifiers.note[0]]), [['fwd', 1, 0, 20, 'primer ' + seq.slice(0, 20)]]);
  // the label follows the name shown in the file
  assert.deepStrictEqual(d.features[0].qualifiers, { label: ['Amp & R'], codon_start: ['1'] });
  assert.deepStrictEqual(d.primers.map(p => [p.name, p.seq, p.binding]), [['fwd', seq.slice(0, 20), [{ from: 0, to: 20, strand: 1 }]]]);
});

test('.dna: rich-text notes become plain words', () => {
  const bytes = buildDna({ seq: 'ACGTACGTAC', circular: false, featuresXml: '<Features><Feature name="x" type="CDS" directionality="1"><Segment range="1-9"/><Q name="note"><V text="&lt;html&gt;&lt;head&gt;&lt;style&gt;p{margin:0}&lt;/style&gt;&lt;/head&gt;&lt;body&gt;&lt;p&gt;confers resistance &amp;amp; more&lt;/p&gt;&lt;/body&gt;&lt;/html&gt;"/></Q><Q name="gene"><V text="a &lt; b"/></Q></Feature></Features>' });
  const f = fmt.parse('x.dna', bytes).docs[0].features[0];
  assert.deepStrictEqual(f.qualifiers.note, ['confers resistance & more']);
  assert.deepStrictEqual(f.qualifiers.gene, ['a < b']);   // ordinary text is left alone
});

test('.prot: a protein file reads as a protein document', () => {
  const bytes = buildDna({ protein: 'MKTAYIAKQRQISFVKSHFSRQ', featuresXml: '<Features><Feature name="motif" type="misc_feature" directionality="0"><Segment range="3-8"/></Feature></Features>' });
  const r = fmt.parse('p.prot', bytes);
  const d = r.docs[0];
  assert.deepStrictEqual([r.format, d.molecule, d.seq, d.circular], ['dna', 'protein', 'MKTAYIAKQRQISFVKSHFSRQ', false]);
  assert.deepStrictEqual(d.features.map(f => [f.name, f.locations[0].from, f.locations[0].to]), [['motif', 2, 8]]);
  assert.match(fmt.writeGenBank(d), /^LOCUS\s+p\s+22 aa/m);
});

test('.dna: damaged files give a clear error, never a crash or a wrong sequence', () => {
  const good = buildDna({ seq: 'ACGTACGTAC', circular: false });
  assert.throws(() => fmt.readLegacyDna(good.subarray(0, good.length - 3)), /incomplete or damaged/);
  assert.throws(() => fmt.readLegacyDna(new Uint8Array([1, 2, 3])), /not a readable/);
});

test('format detection ignores misleading extensions', () => {
  const gb = new TextEncoder().encode(fmt.writeGenBank(fmt.makeDoc({ name: 'x', seq: 'ACGT', circular: false })));
  assert.strictEqual(fmt.parse('really.dna', gb).format, 'genbank');
  assert.strictEqual(fmt.parse('x.txt', new TextEncoder().encode('>s\nACGT\n')).format, 'fasta');
  assert.strictEqual(fmt.parse('t.ab1', new Uint8Array([65, 66, 73, 70, 0])).format, 'trace');
  assert.throws(() => fmt.parse('junk.gbk', new Uint8Array([0, 1, 2, 3, 4])), /could not tell/);
});

test('ORFs on both strands', () => {
  const fwd = 'CC' + 'ATG' + 'AAA'.repeat(4) + 'TAA' + 'CC';
  const o = orfs.findOrfs(fwd, { minCodons: 3 });
  assert.deepStrictEqual(o.map(x => [x.from, x.to, x.strand, x.codons, x.protein]), [[2, 20, 1, 6, 'MKKKK*']]);
  const rev = orfs.findOrfs(dna.reverseComplement(fwd), { minCodons: 3 });
  assert.deepStrictEqual(rev.map(x => [x.from, x.to, x.strand]), [[fwd.length - 20, fwd.length - 2, -1]]);
});

test('fast and base-by-base site finding agree, linear and circular', () => {
  const seq = randomSeq(4000, 21);
  // A copy with one ambiguity code takes the slow path; every enzyme must still find the same sites elsewhere.
  const withN = seq.slice(0, 1999) + 'N' + seq.slice(2000);
  for (const circular of [false, true]) {
    for (const e of enz.catalog) {
      const key = s => [s.from, s.strand, s.cutTop, s.cutBottom].join();
      const fast = enz.findSites(seq, circular, e).filter(s => !(s.from <= 1999 && 1999 < s.from + e.site.length)).map(key);
      const slow = enz.findSites(withN, circular, e).filter(s => !(s.from <= 1999 && 1999 < s.from + e.site.length)).map(key);
      // sites that wrap the origin cannot touch position 1999 here, so the lists must match exactly
      assert.deepStrictEqual(slow.sort(), fast.sort(), e.name + (circular ? ' circular' : ' linear'));
    }
  }
});

test('an ambiguous sequence base only matches a site letter that allows every base', () => {
  assert.strictEqual(enz.findSites('AAGAATNCAA', false, enz.byName.EcoRI).length, 0);   // N is not T
  assert.strictEqual(enz.findSites('AAGNNNNNAA', false, { name: 'x', site: 'GNNNNN', top: 1, bottom: 5 }).length, 1);
});

test('isoschizomers are grouped, with NEB preferred as the representative', () => {
  const eco = enz.prototypes.find(p => p.name === 'BsaI');
  assert.ok(eco && eco.others.length > 0);
  assert.ok(!enz.protoNames.has(eco.others[0]));
  const sites = new Set();
  for (const p of enz.prototypes) { const k = p.site + p.top + p.bottom; assert.ok(!sites.has(k), 'duplicate group ' + p.name); sites.add(k); }
  assert.ok(enz.prototypes.length < enz.catalog.length);
});

test('label columns: nothing overlaps, order is kept, and labels stay near where they want to be', () => {
  const layout = require('../app/js/core/layout.js');
  let seed = 11;
  const rnd = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  for (let t = 0; t < 100; t++) {
    const wanted = Array.from({ length: 2 + Math.floor(rnd() * 70) }, () => rnd() * 600);
    const got = layout.packColumn(wanted, 15);
    const order = wanted.map((v, i) => i).sort((a, b) => wanted[a] - wanted[b] || a - b);
    for (let k = 1; k < order.length; k++) assert.ok(got[order[k]] - got[order[k - 1]] >= 15 - 1e-6);
  }
  assert.deepStrictEqual(layout.packColumn([10, 200], 15), [10, 200]);          // room: nothing moves
  const tight = layout.packColumn([100, 100, 100], 10);
  assert.ok(Math.abs(tight[1] - 100) < 1e-6 && tight[0] === 90 && tight[2] === 110);   // a crowd is spread about its middle
});

test('ORFs over the origin of a circular sequence are found, once, with from > to', () => {
  const orf = 'ATG' + 'GCT'.repeat(8) + 'TAA';            // 10 codons, 30 bp
  const seq = orf.slice(12) + 'CCCCCCCCCCCCC' + orf.slice(0, 12);
  const lin = orfs.findOrfs(seq, { minCodons: 10, strands: [1] });
  assert.strictEqual(lin.length, 0);
  const circ = orfs.findOrfs(seq, { minCodons: 10, strands: [1], circular: true });
  assert.strictEqual(circ.length, 1);
  assert.strictEqual(circ[0].from, seq.length - 12);
  assert.strictEqual(circ[0].to, 18);
  assert.strictEqual(circ[0].codons, 10);
  // the same ORF on the other strand
  const rc = dna.reverseComplement(seq);
  const rev = orfs.findOrfs(rc, { minCodons: 10, strands: [-1], circular: true });
  assert.strictEqual(rev.length, 1);
  // a circle with no stop in a frame never gives an endless ORF
  assert.strictEqual(orfs.findOrfs('ATG' + 'GCT'.repeat(40), { minCodons: 5, strands: [1], circular: true }).length, 0);
});

test('copying a stretch carries the primers inside it, and pasting puts them back with their sequence', () => {
  const clipLib = require('../app/js/core/clip.js'), pl = require('../app/js/core/primerlist.js');
  const seq = 'ACGT'.repeat(100);
  const src = fmt.makeDoc({ name: 'src', seq, circular: false, features: [pl.primerFeature('FWD1', seq.slice(50, 72), { from: 50, to: 72, strand: 1 }), pl.primerFeature('REV1', dna.reverseComplement(seq.slice(150, 175)), { from: 150, to: 175, strand: -1 })] });
  const copy = clipLib.extract(src, { from: 40, to: 200 }, {});
  assert.deepStrictEqual(copy.features.map(f => [f.type, f.name]), [['primer_bind', 'FWD1'], ['primer_bind', 'REV1']]);
  const placed = clipLib.place(copy.features, 300);
  assert.deepStrictEqual(placed.map(f => [f.locations[0].from, f.locations[0].to]), [[310, 332], [410, 435]]);
  assert.ok(placed.every(f => /^primer [ACGT]+$/.test(f.qualifiers.note[0])));
});
