// recombinase.js: Cre-lox and FLP-FRT planning, Gateway att plans, attB primers, topoisomerase ends, sites read from features.
'use strict';

module.exports = ({ write, makeRng, req, run, root }) => {
  const { rnd, int, pick, randSeq } = makeRng(0x4EC0B1);
  const R = req('recombinase');
  const dna = req('dna');
  const rc = dna.reverseComplement;
  const data = require(require('node:path').join(root, 'app', 'js', 'data', 'recombinase-data.js'));
  const out = {};

  out.sites = R.SITES.map(s => ({ id: s.id, status: R.siteStatus(s.id) }));
  out.status = ['loxP', 'FRT', 'attB1', 'attB2', 'attB3', '', 'nope'].map(id => ({ id, expected: R.siteStatus(id) }));
  const clone = o => JSON.parse(JSON.stringify(o));
  const tamper = [];
  tamper.push(clone(data));
  let d = clone(data); d.sites[0].source = ''; tamper.push(d);
  d = clone(data); delete d.sites[1].checkedAgainst; tamper.push(d);
  d = clone(data); d.sites[2].dateChecked = '2026-1-21'; tamper.push(d);
  d = clone(data); d.sites[2].dateChecked = '2026-11-21\n'; tamper.push(d);
  d = clone(data); d.sites[3].verified = 'yes'; tamper.push(d);
  d = clone(data); d.sites[3].verified = undefined; tamper.push(d);
  d = clone(data); d.sites[0].verified = false; tamper.push(d);
  d = clone(data); d.topo.directionalOverhang.verified = true; d.topo.directionalOverhang.source = 'x'; delete d.topo.directionalOverhang.dateChecked; tamper.push(d);
  d = clone(data); d.topo.topoisomeraseSite.verified = 0; tamper.push(d);
  d = clone(data); d.sites = []; d.topo = {}; tamper.push(d);
  out.checkData = tamper.map(t => ({ data: t, expected: R.checkData(t) }));

  const lox = R.SITES.find(s => s.id === 'loxP').seq, frt = R.SITES.find(s => s.id === 'FRT').seq;
  const siteOf = sys => (sys === 'flp' ? frt : lox);
  // a random sequence with sites planted (each as given or reversed, some over the end of a circle)
  const make = (sys, nSites, circular, extra) => {
    let seq = randSeq(int(30, 140));
    for (let k = 0; k < nSites; k++) {
      const s = rnd() < 0.5 ? siteOf(sys) : rc(siteOf(sys));
      if (circular && rnd() < 0.15) { const cut = int(1, s.length - 1); seq = s.slice(cut) + seq + s.slice(0, cut); continue; }   // a site over the origin
      const at = int(0, seq.length);
      seq = seq.slice(0, at) + s + seq.slice(at);
    }
    if (extra) seq = extra(seq);
    return rnd() < 0.15 ? seq.toLowerCase() : seq;
  };

  out.findSites = [];
  const ids = ['loxP', 'FRT', 'attB1', 'attB2', 'nope'];
  for (let i = 0; i < 36; i++) {
    const id = pick(ids), sys = id === 'FRT' ? 'flp' : 'cre', circ = rnd() < 0.5;
    const seq = i % 7 === 0 ? randSeq(int(0, 30)) : i % 11 === 0 ? '' : make(sys, int(0, 3), circ, s => (id.startsWith('att') ? s.slice(0, 20) + pick([R.SITES.find(x => x.id === 'attB1').seq, rc(R.SITES.find(x => x.id === 'attB2').seq)]) + s.slice(20) : s));
    out.findSites.push({ seq, id, circular: circ, expected: run(() => R.findSites(seq, id, { circular: circ })) });
  }
  // a site that wraps the origin of a circle, and a palindromic reading is not counted twice
  const wrapSeq = lox.slice(10) + randSeq(60) + lox.slice(0, 10);
  out.findSites.push({ seq: wrapSeq, id: 'loxP', circular: true, expected: R.findSites(wrapSeq, 'loxP', { circular: true }) });
  out.findSites.push({ seq: wrapSeq, id: 'loxP', circular: false, expected: R.findSites(wrapSeq, 'loxP', { circular: false }) });
  out.findSites.push({ seq: lox, id: 'loxP', circular: true, expected: R.findSites(lox, 'loxP', { circular: true }) });

  out.plan = [];
  const pushPlan = (seq, system, circ) => out.plan.push({ seq, system: system === undefined ? null : system, circular: circ, expected: run(() => R.recombinePlan(seq, { system, circular: circ })) });
  for (let i = 0; i < 24; i++) {
    const sys = pick(['cre', 'flp', undefined]), circ = rnd() < 0.5, eff = sys || 'cre';
    pushPlan(make(eff, pick([0, 1, 2, 2, 2, 3, 4]), circ), sys, circ);
  }
  pushPlan('ACGT', 'bad', false); pushPlan('ACGT', 'cre', false); pushPlan('', 'flp', true);
  pushPlan(lox + randSeq(10) + lox + randSeq(10) + rc(lox), 'cre', false);
  pushPlan(lox + randSeq(5) + lox, 'cre', true);
  pushPlan(wrapSeq, 'cre', true);

  out.integrate = []; out.exchange = [];
  const molecule = (sys, n, circ) => ({ seq: make(sys, n, circ), circular: circ });
  for (let i = 0; i < 24; i++) {
    const sys = pick(['cre', 'flp', undefined]), eff = sys || 'cre', tc = rnd() < 0.5;
    const t = molecule(eff, pick([0, 1, 1, 1, 2]), tc), dn = molecule(eff, pick([0, 1, 1, 1, 2]), true);
    out.integrate.push({ target: t, donor: dn, system: sys === undefined ? null : sys, expected: run(() => R.integrate(t, dn, { system: sys })) });
  }
  for (let i = 0; i < 24; i++) {
    const sys = pick(['cre', 'flp', undefined]), eff = sys || 'cre';
    const t = molecule(eff, pick([1, 2, 2, 2, 3]), rnd() < 0.5), dn = molecule(eff, pick([1, 2, 2, 2, 3]), rnd() < 0.5);
    // sometimes force both molecules to have two sites in the same direction
    if (i % 3 === 0) { const s = siteOf(eff); t.seq = randSeq(30) + s + randSeq(20) + s + randSeq(10); dn.seq = randSeq(15) + (i % 2 ? s : rc(s)) + randSeq(25) + (i % 2 ? s : rc(s)) + randSeq(12); }
    out.exchange.push({ target: t, donor: dn, system: sys === undefined ? null : sys, expected: run(() => R.exchange(t, dn, { system: sys })) });
  }

  // Gateway
  const mol = (name, sites, seqLen, circ) => { const seq = randSeq(seqLen); return { name, seq, circular: circ, sites }; };
  const att = (name, from, to) => ({ name, from, to });
  out.gateway = [];
  const pushGw = o => out.gateway.push({ input: o, expected: run(() => R.gatewayPlan(o)) });
  const clones = [
    () => ({ reaction: 'BP', a: mol('PCR product', [att('attB1', 5, 30), att('attB2', 90, 115)], 130, false), b: mol('pDONR', [att('attP1', 20, 120), att('attP2', 260, 360)], 400, true) }),
    () => ({ reaction: 'BP', a: mol('donor', [att('attP2', 20, 60), att('attP1', 150, 190)], 220, true), b: mol('insert', [att('attB1', 2, 27), att('attB2', 70, 95)], 100, false) }),
    () => ({ reaction: 'LR', a: mol('entry', [att('attL1', 10, 40), att('attL2', 100, 130)], 150, true), b: mol('dest', [att('attR1', 30, 80), att('attR2', 200, 250)], 300, true) }),
    () => ({ reaction: 'LR', a: mol('entry', [att('attL1', 10, 40), att('attL2', 100, 130)], 150, true), b: mol('dest', [att('attR2', 30, 80), att('attR1', 200, 250)], 300, true) }),
    () => ({ reaction: 'LR', a: mol('dest', [att('attR1', 30, 80), att('attR2', 200, 250)], 300, true), b: mol('entry', [att('attL1', 10, 40), att('attL2', 100, 130)], 150, true) }),
    () => ({ reaction: 'BP', a: mol('x', [att('attB1', 5, 30)], 100, false), b: mol('y', [att('attP1', 5, 30), att('attP2', 50, 80)], 100, true) }),
    () => ({ reaction: 'BP', a: mol('x', [att('attB1', 5, 30), att('attB1', 50, 70)], 100, false), b: mol('y', [att('attP1', 5, 30), att('attP2', 50, 80)], 100, true) }),
    () => ({ reaction: 'BP', a: mol('x', [att('attB1', 5, 30), att('attB3', 50, 70)], 100, false), b: mol('y', [att('attP1', 5, 30), att('attP2', 50, 80)], 100, true) }),
    () => ({ reaction: 'BP', a: mol('x', [att('attB1', 5, 30), att('attL2', 50, 70)], 100, false), b: mol('y', [att('attP1', 5, 30), att('attP2', 50, 80)], 100, true) }),
    () => ({ reaction: 'BP', a: mol('x', [att('foo', 5, 30), att('attB2', 50, 70)], 100, false), b: mol('y', [att('attP1', 5, 30), att('attP2', 50, 80)], 100, true) }),
    () => ({ reaction: 'XX', a: mol('x', [], 10, false), b: mol('y', [], 10, false) }),
    () => ({ reaction: undefined, a: mol('x', [], 10, false), b: mol('y', [], 10, false) }),
    () => ({ reaction: 'LR', a: mol('x', [], 10, false), b: mol('y', [], 10, false) }),
    () => ({ reaction: 'BP', a: { name: 'nosites', seq: 'ACGT' }, b: { name: 'nosites2', seq: 'ACGT' } }),
    () => ({ reaction: 'BP', a: mol('x', [att('attB1', 5, 30), att('attB2', 50, 70)], 100, false), b: mol('y', [att('attP1', 5, 30), att('attP2', 50, 80), att('attP1', 90, 99)], 100, true) }),
    () => ({ reaction: 'BP', a: mol('x', [att('attB1', 70, 80), att('attB2', 10, 20)], 100, false), b: mol('y', [att('attP2', 50, 80), att('attP1', 5, 30)], 100, true) }),
    () => ({ reaction: 'BP', a: mol('x', [att('attB1', 50, 80), att('attB2', 10, 20)], 100, false), b: mol('y', [att('attP1', 5, 30), att('attP2', 25, 80)], 100, true) })
  ];
  for (const f of clones) pushGw(f());
  for (let i = 0; i < 12; i++) {
    const reaction = pick(['BP', 'LR']), [c1, c2] = reaction === 'BP' ? ['B', 'P'] : ['L', 'R'];
    const n1 = pick([1, 2, 1, 2, 3]), n2 = pick([1, 2, 2, 1]);
    const sa = [att('att' + c1 + n1, int(0, 30), int(31, 60)), att('att' + c1 + (3 - n1 > 0 && 3 - n1 < 3 ? 3 - n1 : 2), int(61, 90), int(91, 120))];
    const sb = [att('att' + c2 + n2, int(0, 60), int(61, 100)), att('att' + c2 + (3 - n2 > 0 && 3 - n2 < 3 ? 3 - n2 : 2), int(101, 150), int(151, 200))];
    if (rnd() < 0.5) sa.reverse();
    const o = { reaction, a: mol('A' + i, sa, 130, rnd() < 0.5), b: mol('B' + i, sb, 210, rnd() < 0.5) };
    pushGw(rnd() < 0.2 ? { reaction, a: o.b, b: o.a } : o);
  }

  out.attbPrimers = [];
  const pushAttb = o => out.attbPrimers.push({ input: o, expected: run(() => R.attbPrimers(o)) });
  pushAttb({ fwd: 'atgaaacccgggaaa', rev: 'ttatttgggaaaccc' }); pushAttb({ fwd: 'ATG', rev: 'TTA', sites: [1, 2] }); pushAttb({ fwd: 'ATG', rev: 'TTA', sites: [2, 1] });
  pushAttb({ fwd: '', rev: 'TTA' }); pushAttb({ fwd: 'ATG', rev: 'xx 123' }); pushAttb({ fwd: 'ATG', rev: 'TTA', sites: [3, 4] }); pushAttb({ fwd: 'a t g-n', rev: 'T T A', sites: [1, 1] }); pushAttb({ rev: 'TTA' });
  for (let i = 0; i < 10; i++) pushAttb({ fwd: randSeq(int(0, 25)) + (rnd() < 0.3 ? ' nn' : ''), rev: randSeq(int(0, 25)), sites: rnd() < 0.5 ? undefined : [pick([1, 2]), pick([1, 2])] });

  out.topo = [];
  const pushTopo = o => out.topo.push({ input: o, expected: run(() => R.topoPlan(o)) });
  for (const kind of ['ta', 'blunt', 'directional']) for (const polymerase of ['taq', 'proofreading', undefined, 'other']) {
    pushTopo({ kind, seq: 'ATGGCCATTGCAATCCGGTAA', fwd: 'ATGGCCATTGCA', rev: 'TTACCGGATTGC', polymerase });
    pushTopo({ kind, seq: 'CACCATGGCCATTGCA', fwd: 'CACCATGGCC', rev: 'CACCTTACCGG', polymerase });
    pushTopo({ kind, seq: 'ATGGCCATTGGTG', polymerase });
    pushTopo({ kind, seq: 'ATGGCCATTCACC', fwd: '', rev: 'GGT', polymerase });
  }
  pushTopo({ kind: 'nope', seq: 'ACGT' }); pushTopo({ kind: 'ta', seq: '' }); pushTopo({ kind: 'ta', seq: '123' }); pushTopo({ kind: undefined, seq: 'A' }); pushTopo({ kind: 'directional', seq: 'AC', fwd: 'cacc' });
  pushTopo({ kind: 'directional', seq: 'GG', fwd: 'a c', rev: 'caccgg' }); pushTopo({ kind: 'directional', seq: 'ggtg', fwd: 'ggtg' });
  for (let i = 0; i < 10; i++) pushTopo({ kind: pick(['ta', 'blunt', 'directional']), seq: randSeq(int(1, 40)) + (rnd() < 0.3 ? ' xx' : ''), fwd: rnd() < 0.7 ? (rnd() < 0.3 ? 'CACC' : '') + randSeq(int(0, 20)) : undefined, rev: randSeq(int(0, 20)), polymerase: pick(['taq', 'proofreading', undefined]) });

  // sites read from feature annotations
  out.features = [];
  const attSeqs = R.SITES.filter(s => s.kind === 'att');
  const pushFeat = doc => out.features.push({ doc, sites: run(() => R.sitesFromFeatures(doc)), molecule: run(() => R.gatewayMolecule(doc)) });
  for (let i = 0; i < 18; i++) {
    let seq = randSeq(int(40, 200));
    const features = [];
    for (let k = 0; k < int(0, 6); k++) {
      const choice = int(0, 9), r = rnd();
      let name, text, strand = pick([1, -1, undefined]);
      if (choice < 3) { const s = pick(attSeqs); name = s.id; text = r < 0.5 ? s.seq : rc(s.seq); }
      else if (choice < 5) { name = pick(['loxP', 'LOXP', 'lox-P', 'lox p', ' loxP ', 'lox P', 'loxP site']); text = r < 0.5 ? lox : rc(lox); }
      else if (choice < 7) { name = pick(['FRT', 'frt', 'Frt ', 'FRT2']); text = r < 0.6 ? frt : rc(frt); }
      else if (choice === 7) { name = pick(['attP1', 'attL2', 'attR1', 'attb3', 'ATTB1', 'attB', 'att1', 'attB01', 'attL١']); text = randSeq(int(10, 40)); }
      else if (choice === 8) { name = pick(['loxP', 'FRT', 'attB1']); text = randSeq(int(10, 40)); }
      else { name = pick(['gene', 'promoter', '']); text = randSeq(10); }
      if (rnd() < 0.15) text = text.toLowerCase();
      const at = int(0, Math.max(0, seq.length - 1));
      seq = seq.slice(0, at) + text + seq.slice(at);
      const f = { name, from: at, to: at + text.length, strand };
      const m = rnd();
      if (m < 0.08) { f.to = f.from; } else if (m < 0.14) { f.from = -2; } else if (m < 0.2) { f.to = seq.length + 5; } else if (m < 0.25) { delete f.from; } else if (m < 0.3) { f.from = 1.5; }
      if (rnd() < 0.15) { f.label = f.name; delete f.name; }
      features.push(f);
    }
    pushFeat({ name: pick(['plasmid', '', undefined, 'pDEST']), seq, circular: rnd() < 0.5, features });
  }
  pushFeat({ seq: 'ACGT', features: [] }); pushFeat({}); pushFeat(null); pushFeat({ seq: 'ACGT' });
  write('tests/fixtures/parity-cloning-recombinase.json', out);
};
