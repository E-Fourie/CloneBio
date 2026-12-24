// assembly.js: fragments with real ends, joining, rings of fragments and the product document.
// Fragments name their source documents; in the fixtures a document is its index in the case's `docs` list (null for none).
'use strict';

module.exports = ({ write, makeRng, req, run }) => {
  const { rnd, int, pick, randSeq } = makeRng(0xA55E7B);
  const A = req('assembly');
  const out = {};
  const clone = o => JSON.parse(JSON.stringify(o));

  const serFrag = (f, docs) => {
    const d = x => (x == null ? null : docs.indexOf(x));
    const seg = s => Object.assign({}, s, { doc: d(s.doc) });
    const o = f.origin ? Object.assign({}, f.origin, { doc: d(f.origin.doc) }) : null;
    return { name: f.name, top: f.top, bot: f.bot, topFrom: f.topFrom, botFrom: f.botFrom, segments: f.segments.map(seg), botSegments: f.botSegments.map(seg), origin: o };
  };

  // ── ends: every kind of end, flipping, pairing, joining ──
  const ENDS = [{ kind: 'blunt', seq: '' }, { kind: '5', seq: 'AATT' }, { kind: '3', seq: 'TGCA' }, { kind: '5', seq: 'GGAC' }, { kind: '3', seq: 'CT' }, { kind: '5', seq: 'AACC' }, { kind: '5', seq: 'GGTT' }, { kind: '5', seq: 'GATC' }, { kind: '3', seq: 'AGCT' }, { kind: '5', seq: 'A' }, { kind: '3', seq: 'ACGTAC' }, { kind: '3', seq: 'GTACGT' }];
  out.ends = [];
  const ds0 = 'ACGTTGCAAGGCTTAC';
  for (const l of ENDS.slice(0, 8)) for (const r of ENDS.slice(0, 8)) {
    const f = A.fragmentWithEnds(ds0, l, r), g = A.flip(f);
    out.ends.push({ ds: ds0, left: l, right: r, frag: serFrag(f, []), endLeft: A.endInfo(f, 'left'), endRight: A.endInfo(f, 'right'), paired: A.isPaired(f), flipped: serFrag(g, []), flipPaired: A.isPaired(g), back: (b => ({ top: b.top, bot: b.bot, topFrom: b.topFrom, botFrom: b.botFrom }))(A.flip(g)) });
  }
  for (let i = 0; i < 20; i++) {
    const ds = randSeq(int(0, 30)), l = pick(ENDS), r = pick(ENDS), extra = pick([undefined, { name: 'piece' }, { name: '' }, { origin: null }]);
    const f = run(() => A.fragmentWithEnds(ds, l, r, extra));
    out.ends.push({ ds, left: l, right: r, extra: extra || null, frag: f.threw ? f : serFrag(f, []), endLeft: f.threw ? null : A.endInfo(f, 'left'), endRight: f.threw ? null : A.endInfo(f, 'right'), paired: f.threw ? null : A.isPaired(f) });
  }
  // missing ends are blunt
  { const f = A.fragmentWithEnds('ACGT'); out.ends.push({ ds: 'ACGT', left: null, right: null, frag: serFrag(f, []), endLeft: A.endInfo(f, 'left'), endRight: A.endInfo(f, 'right'), paired: A.isPaired(f) }); }
  // a hand-made fragment whose strands do not pair
  out.unpaired = [['ACGT', 'ACGT', 0, 0], ['AC', 'GTX', 0, 0], ['ACGTN', 'NACGT', 0, 1], ['AXGT', 'TCCA', 0, 0], ['acgt', 'tgca', 0, 0], ['ACGT', 'TG', 1, 0]].map(([top, bot, topFrom, botFrom]) => {
    const f = A.makeFragment({ top, bot, topFrom, botFrom });
    return { top, bot, topFrom, botFrom, frag: serFrag(f, []), paired: A.isPaired(f) };
  });
  out.joins = [];
  for (let i = 0; i < 50; i++) {
    const a = { ds: randSeq(int(0, 14)), left: pick(ENDS), right: pick(ENDS) }, b = { ds: randSeq(int(0, 14)), left: pick(ENDS), right: pick(ENDS) };
    if (i % 3 === 0) { b.left = A.endInfo(A.flip(A.fragmentWithEnds('GG', { kind: 'blunt', seq: '' }, a.right)), 'left'); }   // a matching end
    const fa = A.fragmentWithEnds(a.ds, a.left, a.right, { name: 'a' }), fb = A.fragmentWithEnds(b.ds, b.left, b.right, { name: 'b' });
    out.joins.push({ a, b, canJoin: A.canJoin(fa, fb), joined: serFrag(A.join(fa, fb), []) });
  }

  // ── documents with features ──
  const part = n => {
    const from = int(0, n - 1), to = int(from, n), p = { from, to, strand: pick([1, 1, -1]) };
    if (rnd() < 0.15) p.openFrom = true;
    if (rnd() < 0.15) p.openTo = true;
    if (rnd() < 0.1) p.fromMax = Math.min(n, from + int(0, 3));
    if (rnd() < 0.1) p.toMin = Math.max(0, to - int(0, 3));
    if (rnd() < 0.05) p.pick = true;
    if (from === to) { p.site = true; delete p.openFrom; delete p.openTo; }
    return p;
  };
  const feature = (n, circular, id) => {
    const k = pick([1, 1, 1, 2, 3]), locations = [];
    for (let j = 0; j < k; j++) {
      const p = part(n);
      if (circular && rnd() < 0.2 && n > 4) { p.from = int(Math.floor(n / 2), n - 1); p.to = int(1, Math.floor(n / 2)); delete p.site; }
      locations.push(p);
    }
    if (rnd() < 0.3) locations.reverse();
    const f = { id, type: pick(['CDS', 'gene', 'misc_feature']), name: 'f' + id, strand: locations[0].strand, locations, locOp: pick(['join', 'order']), qualifiers: { gene: ['g' + id] }, qOrder: ['gene'] };
    if (rnd() < 0.4) { f.qualifiers.note = ['n' + id]; f.qOrder.push('note'); }
    if (rnd() < 0.1) f.qualifiers.note = 'single note';
    if (rnd() < 0.1) f.remote = 'join(1..5,X:3..9)';
    if (rnd() < 0.1) delete f.strand;
    return f;
  };
  const makeDoc = (name, seq, circular, nf) => ({ name, seq, circular, features: Array.from({ length: nf }, (_, i) => feature(seq.length, circular, i + 1)) });

  // ── a blunt piece of a document ──
  out.blunt = [];
  for (let i = 0; i < 30; i++) {
    const circular = rnd() < 0.5, n = int(1, 40), doc = makeDoc('d', randSeq(n), circular, 0);
    const from = int(0, n), to = int(0, n);
    const name = pick([undefined, 'part', '']);
    const f = run(() => A.bluntFragment(doc, from, to, name));
    out.blunt.push({ doc, from, to, name: name === undefined ? null : name, expected: f.threw ? f : serFrag(f, [doc]) });
  }

  // ── digests into fragments with ends ──
  const NAMES = ['EcoRI', 'BamHI', 'PstI', 'KpnI', 'SmaI', 'HindIII', 'XbaI', 'SacI', 'NotI', 'EcoRV', 'BsaI', 'BsmBI', 'SapI', 'BglII', 'SalI', 'XhoI', 'NcoI', 'NdeI', 'BpiI', 'FokI', 'Nope'];
  const siteOf = { EcoRI: 'GAATTC', BamHI: 'GGATCC', PstI: 'CTGCAG', KpnI: 'GGTACC', SmaI: 'CCCGGG', HindIII: 'AAGCTT', XbaI: 'TCTAGA', SacI: 'GAGCTC', NotI: 'GCGGCCGC', EcoRV: 'GATATC', BsaI: 'GGTCTC', BglII: 'AGATCT', SalI: 'GTCGAC', XhoI: 'CTCGAG', NcoI: 'CCATGG', NdeI: 'CATATG' };
  const planted = (n, names) => {
    let s = randSeq(n);
    for (const nm of names) if (siteOf[nm] && rnd() < 0.8) { const at = int(0, s.length); s = s.slice(0, at) + (rnd() < 0.5 ? siteOf[nm] : req('dna').reverseComplement(siteOf[nm])) + randSeq(int(0, 6)) + s.slice(at); }
    return s;
  };
  out.digest = [];
  for (let i = 0; i < 28; i++) {
    const names = Array.from({ length: int(0, 3) }, () => pick(NAMES));
    const circular = rnd() < 0.5, doc = makeDoc('doc' + i, planted(int(20, 120), names), circular, 0);
    const r = run(() => A.fragmentsFromDigest(doc, names));
    out.digest.push({ doc, names, expected: r.threw ? r : { fragments: r.fragments.map(f => serFrag(f, [doc])), unknown: r.unknown, notes: r.notes } });
  }
  // close cuts that leave no fragment, and cut sites at the very ends
  for (const [seq, circular, names] of [['GAATTCGAATTC', true, ['EcoRI']], ['GAATTC', false, ['EcoRI']], ['GAATTC', true, ['EcoRI']], ['GGATCCGAATTC', false, ['EcoRI', 'BamHI']], ['CTGCAGAAAACTGCAG', false, ['PstI']], ['CCCGGGAAAA', true, ['SmaI']], ['', true, ['EcoRI']], ['', false, []]]) {
    const doc = { name: 'edge', seq, circular, features: [] };
    const r = run(() => A.fragmentsFromDigest(doc, names));
    out.digest.push({ doc, names, expected: r.threw ? r : { fragments: r.fragments.map(f => serFrag(f, [doc])), unknown: r.unknown, notes: r.notes } });
  }

  // ── rings: digest pieces and hand-made ends, with and without features; the product document of each ──
  out.assemble = [];
  const ringCase = (docs, parts, opts, name) => {
    const frags = [];
    for (const p of parts) {
      if (p.kind === 'digest') { const r = A.fragmentsFromDigest(docs[p.doc], p.names); const f = r.fragments[p.which]; if (!f) return; frags.push(f); }
      else if (p.kind === 'blunt') frags.push(A.bluntFragment(docs[p.doc], p.from, p.to, p.name || undefined));
      else frags.push(A.fragmentWithEnds(p.ds, p.left, p.right, { name: p.name }));
    }
    const o = opts ? Object.assign({}, opts) : undefined;
    const rings = A.assembleCircular(frags, o);
    out.assemble.push({
      docs, parts, opts: opts || null, name: name === undefined ? null : name,
      expected: rings.map(r => ({ order: r.order, seq: r.seq, junctions: r.junctions, frags: r.frags.map(f => serFrag(f, docs)), doc: A.buildDoc(r, name) }))
    });
  };
  for (let i = 0; i < 14; i++) {
    const pair = pick([['EcoRI', 'BamHI'], ['EcoRI', 'EcoRI'], ['PstI', 'KpnI'], ['HindIII', 'XbaI'], ['SmaI', 'EcoRV'], ['BsaI', 'BsaI'], ['SalI', 'XhoI'], ['NcoI', 'NdeI']]);
    const vec = makeDoc('vec', planted(int(30, 100), pair), true, int(0, 4)), ins = makeDoc('ins', planted(int(20, 80), pair), rnd() < 0.3, int(0, 4));
    const dv = A.fragmentsFromDigest(vec, pair).fragments, di = A.fragmentsFromDigest(ins, pair).fragments;
    if (!dv.length || !di.length) continue;
    ringCase([vec, ins], [{ kind: 'digest', doc: 0, names: pair, which: int(0, dv.length - 1) }, { kind: 'digest', doc: 1, names: pair, which: int(0, di.length - 1) }], pick([undefined, { limit: 3 }, { limit: 1 }, { budget: 2 }]), pick([undefined, 'product', '']));
  }
  for (let i = 0; i < 8; i++) {   // blunt pieces of documents, three or four at once
    const docs = [makeDoc('a', randSeq(int(10, 60)), rnd() < 0.5, int(0, 3)), makeDoc('b', randSeq(int(10, 60)), false, int(0, 3)), makeDoc('c', randSeq(int(10, 60)), true, int(0, 3))];
    const parts = docs.slice(0, int(2, 3)).map((d, k) => { const n = d.seq.length, a = int(0, n - 1); return { kind: 'blunt', doc: k, from: a, to: int(a + 1, n), name: pick([null, 'x']) }; });
    ringCase(docs, parts, undefined, 'blunt ring');
  }
  // a Golden Gate style ring: unique 4-base overhangs in order, pieces given in a shuffled order and orientations
  for (let i = 0; i < 14; i++) {
    const k = int(2, 5), ovh = [];
    while (ovh.length < k) { const o = randSeq(4); if (!ovh.includes(o) && !ovh.includes(req('dna').reverseComplement(o)) && o !== req('dna').reverseComplement(o)) ovh.push(o); }
    const parts = ovh.map((o, j) => ({ kind: 'ends', ds: randSeq(int(4, 12)), left: { kind: '5', seq: o }, right: { kind: '5', seq: ovh[(j + 1) % k] }, name: 'p' + j }));
    parts.forEach(p => { if (rnd() < 0.4) { const f = A.flip(A.fragmentWithEnds(p.ds, p.left, p.right)); p.ds = f.top.slice(f.botFrom - f.topFrom > 0 ? f.botFrom - f.topFrom : 0); } });
    const first = parts[0];
    const rest = parts.slice(1).sort(() => rnd() - 0.5);
    ringCase([], [first].concat(rest), pick([undefined, undefined, { limit: 1 }]), undefined);
  }
  // three-prime ends and mixed kinds that must not join
  ringCase([], [{ kind: 'ends', ds: 'GGCC', left: { kind: '3', seq: 'TGCA' }, right: { kind: '3', seq: 'TGCA' }, name: 'p' }, { kind: 'ends', ds: 'ATAT', left: { kind: '3', seq: 'TGCA' }, right: { kind: '3', seq: 'TGCA' }, name: 'q' }], undefined, 'three prime');
  ringCase([], [{ kind: 'ends', ds: 'GGCC', left: null, right: null, name: 'p' }], undefined, 'single blunt');
  ringCase([], [], undefined, 'none');
  ringCase([], [{ kind: 'ends', ds: 'GGCC', left: { kind: '5', seq: 'AATT' }, right: { kind: '5', seq: 'AATT' }, name: 'p' }], undefined, 'self');

  write('tests/fixtures/parity-cloning-assembly.json', out);
};
