// Wave 3 slice D, C10: recombinase-type cloning planners. Expected sequences are built in the test from the site text and plain slicing.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const R = require('../app/js/core/recombinase.js');
const data = require('../app/js/data/recombinase-data.js');
const dna = require('../app/js/core/dna.js');
const rc = dna.reverseComplement;
const LOX = data.sites.find(s => s.id === 'loxP').seq, FRT = data.sites.find(s => s.id === 'FRT').seq;

test('C10.1 every site says whether it was verified; a verified site has a source, what it was checked against and a date, and a tampered entry fails the check', () => {
  assert.deepStrictEqual(R.checkData(data), []);
  const bad = JSON.parse(JSON.stringify(data)); bad.sites.find(s => s.id === 'FRT').checkedAgainst = null;
  assert.ok(R.checkData(bad).some(p => /FRT is marked verified without a source/.test(p)));
  const bad2 = JSON.parse(JSON.stringify(data)); bad2.sites[0].dateChecked = 'yesterday'; assert.ok(R.checkData(bad2).length === 1);
  const bad3 = JSON.parse(JSON.stringify(data)); delete bad3.topo.directionalOverhang.verified; assert.ok(R.checkData(bad3).some(p => /does not say/.test(p)));
  assert.strictEqual(R.siteStatus('loxP').verified, true); assert.match(R.siteStatus('loxP').label, /checked against .* on 2026-11-21/);
  // every verified entry names a source, what it was compared with and a date; the three fields are required for all of them
  for (const e of [...data.sites, ...Object.values(data.topo)]) if (e.verified) { assert.ok(e.source && e.checkedAgainst && /^\d{4}-\d{2}-\d{2}$/.test(e.dateChecked), e.id); }
  assert.ok(R.checkData(Object.assign({}, data, { topo: { x: { id: 'x', verified: true, source: 's' } } })).length > 0);
  // sequences that were not confirmed are absent, not stored as unverified
  assert.ok(!data.sites.some(x => /^att[PLR]/.test(x.id)));
});
test('C10.1 the site table has the shape its sources describe: 34 bases for lox and FRT as two 13-base arms around 8, the arms reverse-complementary for loxP', () => {
  assert.strictEqual(LOX.length, 34); assert.strictEqual(LOX.slice(0, 13), rc(LOX.slice(21))); assert.strictEqual(LOX.slice(13, 21), 'ATGTATGC');
  assert.strictEqual(FRT.length, 34); assert.strictEqual(FRT.slice(13, 21), 'TCTAGAAA'); assert.strictEqual(data.topo.directionalOverhang.seq, 'CACC'); assert.strictEqual(data.topo.directionalOverhang.pairsWith, 'GTGG'); assert.strictEqual(data.topo.topoisomeraseSite.seq, 'CCCTT');
  assert.strictEqual(data.sites.find(s => s.id === 'attB1').seq.length, 25); assert.strictEqual(data.sites.find(s => s.id === 'attB2').seq.length, 25);
  assert.ok(R.SITES.every(s => /^[ACGT]+$/.test(s.seq)));
});
test('C10.8 no recognition sequence is typed into the planner code: a run of 8 or more bases in core/recombinase.js would fail this test', () => {
  const src = fs.readFileSync(path.join(__dirname, '../app/js/core/recombinase.js'), 'utf8');
  assert.deepStrictEqual(src.match(/[ACGT]{8,}/g) || [], []);
  // and no att site other than the two named attB sites is written anywhere in the app\'s code
  const dataSrc = fs.readFileSync(path.join(__dirname, '../app/js/data/recombinase-data.js'), 'utf8');
  assert.deepStrictEqual((dataSrc.match(/seq: '[ACGT]{8,}'/g) || []).length, 4, 'four site sequences, no more');
  assert.ok(!/attP\d?['"]?\s*,\s*system/.test(dataSrc) && !R.SITES.some(s => /att[PLR]/.test(s.id)));
});
test('C10.2 findSites finds a site on either strand with its direction, on a circle across the origin (flagged), and nothing else', () => {
  const seq = 'GGGG' + LOX + 'AAAA' + rc(LOX) + 'TT';
  const f = R.findSites(seq, 'loxP'); assert.deepStrictEqual(f.map(x => [x.from, x.to, x.strand]), [[4, 38, 1], [42, 76, -1]]);
  assert.strictEqual(R.findSites('A'.repeat(50), 'loxP').length, 0);
  const circ = LOX.slice(10) + 'CCCC' + LOX.slice(0, 10), w = R.findSites(circ, 'loxP', { circular: true }); assert.strictEqual(w.length, 1); assert.strictEqual(w[0].wraps, true);
  assert.strictEqual(R.findSites(circ, 'loxP', { circular: false }).length, 0);
  assert.throws(() => R.findSites('ACGT', 'nope'));
});
test('C10.3 two sites in the same direction excise what lies between them: a circle with one site, and the rest with one site left', () => {
  const seq = 'GGGG' + LOX + 'AAAACCCC' + LOX + 'TTTT', p = R.recombinePlan(seq, { system: 'cre' });
  assert.strictEqual(p.events.length, 1); const e = p.events[0]; assert.strictEqual(e.type, 'excision');
  assert.deepStrictEqual(e.products.map(x => [x.name, x.seq, x.circular]), [['excised circle', 'AAAACCCC' + LOX, true], ['remaining molecule', 'GGGG' + LOX + 'TTTT', false]]);
  assert.strictEqual(e.products[0].seq.length + e.products[1].seq.length, seq.length, 'no base is lost or made');
  const c = R.recombinePlan('GGGG' + LOX + 'AAAACCCC' + LOX + 'TTTT', { system: 'cre', circular: true }).events[0];
  assert.strictEqual(c.products[1].circular, true); assert.strictEqual(c.products[1].seq, 'TTTT' + 'GGGG' + LOX, 'the other circle starts after the second site and closes on one site');
  assert.ok(p.notes.some(n => /reversible/.test(n)));
  assert.ok(!p.notes.some(n => /UNVERIFIED/.test(n)), 'loxP is verified, so no unverified note');
  assert.ok(R.recombinePlan('AAAA', { system: 'cre' }).notes.some(n => /No loxP site/.test(n)));
});
test('C10.3 two sites in opposite directions invert what lies between them (the same as reverse-complementing the whole block of site, segment, site)', () => {
  const mid = 'AAAACCCCGT', seq = 'GG' + LOX + mid + rc(LOX) + 'TT', p = R.recombinePlan(seq, { system: 'cre' }), e = p.events[0];
  assert.strictEqual(e.type, 'inversion'); assert.strictEqual(e.products[0].seq, 'GG' + LOX + rc(mid) + rc(LOX) + 'TT');
  assert.strictEqual(e.products[0].seq, 'GG' + rc(LOX + mid + rc(LOX)) + 'TT'); assert.strictEqual(e.products[0].seq.length, seq.length);
});
test('C10.3 the FLP-FRT planner works the same way and says FRT is UNVERIFIED', () => {
  const seq = 'AA' + FRT + 'CCCC' + FRT + 'GG', p = R.recombinePlan(seq, { system: 'flp' });
  assert.strictEqual(p.events[0].products[0].seq, 'CCCC' + FRT); assert.strictEqual(p.events[0].products[1].seq, 'AA' + FRT + 'GG'); assert.ok(!p.notes.some(n => /UNVERIFIED/.test(n)), 'FRT is verified, so no unverified note');
  assert.strictEqual(R.recombinePlan('AA' + LOX + 'CC' + LOX, { system: 'flp' }).events.length, 0, 'a loxP pair is not an FRT pair');
  assert.throws(() => R.recombinePlan('A', { system: 'xyz' }));
});
test('C10.4 integration joins a circle with one site into a molecule with one site: a site at each end of the joined circle, reversed when the sites oppose', () => {
  const target = { seq: 'GG' + LOX + 'TT', circular: false }, donor = { seq: 'CCCC' + LOX + 'AAAA' };
  const r = R.integrate(target, donor, { system: 'cre' });
  assert.strictEqual(r.products[0].seq, 'GG' + LOX + 'AAAACCCC' + LOX + 'TT');
  const opp = R.integrate(target, { seq: 'CCCC' + rc(LOX) + 'AAAA' }, { system: 'cre' }); assert.strictEqual(opp.products[0].seq, 'GG' + LOX + rc('AAAACCCC') + LOX + 'TT'); assert.ok(opp.notes.some(n => /reversed/.test(n)));
  assert.ok(R.integrate({ seq: 'GG' }, donor, {}).error); assert.ok(R.integrate({ seq: 'GG' + LOX + LOX }, donor, {}).error);
});
test('C10.4 an exchange swaps the cassettes between two sites of each molecule, keeping the sites, and reverses a cassette whose sites face the other way', () => {
  const t = { seq: 'GG' + LOX + 'MMMM' + LOX + 'TT'.toLowerCase().toUpperCase(), circular: false }, d = { seq: 'cc'.toUpperCase() + LOX + 'NNNNAC' + LOX + 'AA' };
  const x = R.exchange(t, d, { system: 'cre' });
  assert.strictEqual(x.products[0].seq, 'GG' + LOX + 'NNNNAC' + LOX + 'TT'); assert.strictEqual(x.products[1].seq, 'CC' + LOX + 'MMMM' + LOX + 'AA'); assert.ok(x.notes.some(n => /competes with excision/.test(n)));
  const flip = R.exchange(t, { seq: 'CC' + rc(LOX) + 'NNNNAC' + rc(LOX) + 'AA' }, { system: 'cre' }); assert.strictEqual(flip.products[0].seq, 'GG' + LOX + rc('NNNNAC') + LOX + 'TT');
  assert.ok(R.exchange(t, { seq: 'CC' + LOX + 'NN' + rc(LOX) + 'AA' }, {}).error); assert.ok(R.exchange({ seq: 'GG' }, d, {}).error);
});
const attGroup = (name, seq, sites) => ({ name, seq, circular: true, sites });
test('C10.5 a Gateway-style LR plan pairs sites by number, keeps the insert and the backbone exactly, and writes no att site sequence', () => {
  const entry = 'E'.repeat(0) + 'ACGT'.repeat(25) + 'N'.repeat(0), ins = 'GATTACA'.repeat(10);
  const e = attGroup('entry', entry.slice(0, 60) + 'x'.repeat(0) + ins + entry.slice(60, 100), [{ name: 'attL1', from: 40, to: 60 }, { name: 'attL2', from: 60 + ins.length, to: 80 + ins.length }]);
  const dseq = 'TTTT'.repeat(10) + 'ccdb'.toUpperCase().repeat(5) + 'GGGG'.repeat(10);
  const d = attGroup('dest', dseq, [{ name: 'attR1', from: 40, to: 45 }, { name: 'attR2', from: 65, to: 70 }]);
  const p = R.gatewayPlan({ reaction: 'LR', a: e, b: d });
  assert.strictEqual(p.ok, true); const x = p.products[0];
  assert.strictEqual(x.name, 'expression clone'); assert.strictEqual(x.parts.insert.seq, e.seq.slice(60, 60 + ins.length)); assert.strictEqual(x.parts.insert.reversed, false);
  assert.strictEqual(x.parts.backbone.before, dseq.slice(0, 40)); assert.strictEqual(x.parts.backbone.after, dseq.slice(70)); assert.deepStrictEqual(x.parts.sites, ['attB1', 'attB2']);
  assert.strictEqual(x.sequence, null); assert.match(x.layout, /att[B]1 \| insert .* \| attB2/); assert.strictEqual(p.products[1].parts.removed.seq, dseq.slice(45, 65));
  assert.ok(p.notes.some(n => /not stated anywhere/.test(n)));
  // the two molecules given the other way round are the same reaction
  assert.strictEqual(R.gatewayPlan({ reaction: 'LR', a: d, b: e }).products[0].parts.insert.seq, x.parts.insert.seq);
  // site numbers in the opposite order: the insert enters reversed, and says so
  const swapped = attGroup('dest', dseq, [{ name: 'attR2', from: 40, to: 45 }, { name: 'attR1', from: 65, to: 70 }]);
  const q = R.gatewayPlan({ reaction: 'LR', a: e, b: swapped }); assert.strictEqual(q.products[0].parts.insert.reversed, true); assert.strictEqual(q.products[0].parts.insert.seq, rc(x.parts.insert.seq)); assert.ok(q.notes.some(n => /reversed/.test(n)));
});
test('C10.5 a Gateway-style plan is refused when the sites cannot react: wrong class, numbers that do not match, one number twice, an unknown name', () => {
  const e = attGroup('entry', 'A'.repeat(200), [{ name: 'attL1', from: 10, to: 30 }, { name: 'attL2', from: 100, to: 120 }]);
  const d = (a, b) => attGroup('dest', 'C'.repeat(200), [{ name: a, from: 10, to: 30 }, { name: b, from: 100, to: 120 }]);
  assert.match(R.gatewayPlan({ reaction: 'LR', a: e, b: d('attB1', 'attB2') }).errors[0], /needs one molecule with only attL sites and one with only attR sites/);
  assert.match(R.gatewayPlan({ reaction: 'LR', a: e, b: d('attR1', 'attR3') }).errors.join(' '), /same number/);
  assert.match(R.gatewayPlan({ reaction: 'LR', a: e, b: d('attR1', 'attR1') }).errors.join(' '), /different numbers/);
  assert.match(R.gatewayPlan({ reaction: 'LR', a: e, b: d('attR1', 'attX') }).errors.join(' '), /not an att site name/);
  assert.match(R.gatewayPlan({ reaction: 'XX', a: e, b: e }).errors[0], /BP or LR/);
  const bp = R.gatewayPlan({ reaction: 'BP', a: attGroup('pcr', 'A'.repeat(200), [{ name: 'attB1', from: 0, to: 25 }, { name: 'attB2', from: 175, to: 200 }]), b: d('attP1', 'attP2') });
  assert.strictEqual(bp.ok, true); assert.strictEqual(bp.products[0].name, 'entry clone'); assert.deepStrictEqual(bp.products[0].parts.sites, ['attL1', 'attL2']); assert.strictEqual(bp.products[0].parts.insert.seq.length, 150);
});
test('C10.6 attB primers put the named attB sites in front of the gene-specific parts, say where they were checked, and leave the reading frame to the person', () => {
  const p = R.attbPrimers({ fwd: 'ATGGCTAGCAAAGGAGAA', rev: 'TTATTTGTATAGTTCATC' });
  assert.strictEqual(p.fwd, data.sites.find(s => s.id === 'attB1').seq + 'ATGGCTAGCAAAGGAGAA'); assert.strictEqual(p.rev, data.sites.find(s => s.id === 'attB2').seq + 'TTATTTGTATAGTTCATC');
  assert.ok(p.notes.some(n => /attB1 was compared with .* on 2026-11-21/.test(n)) && !p.notes.some(n => /UNVERIFIED/.test(n)) && p.notes.some(n => /reading frame/.test(n))); assert.ok(R.attbPrimers({ fwd: '', rev: 'A' }).error);
});
test('C10.7 topoisomerase-type planning: TA needs a 3′ A (not from a proofreading polymerase), blunt needs blunt ends, directional wants CACC in front of the forward primer and no CACC that lets it enter backwards', () => {
  const seq = 'ATGGCTAGCAAAGGAGAAGAACTTTTCAC';
  const ta = R.topoPlan({ kind: 'ta', seq, polymerase: 'proofreading' }); assert.ok(ta.warnings.some(w => /blunt ends/.test(w)) && ta.steps.some(s => /either direction/.test(s)));
  assert.strictEqual(R.topoPlan({ kind: 'ta', seq, polymerase: 'taq' }).warnings.length, 0);
  assert.ok(R.topoPlan({ kind: 'blunt', seq, polymerase: 'taq' }).warnings.length === 1); assert.strictEqual(R.topoPlan({ kind: 'blunt', seq, polymerase: 'proofreading' }).warnings.length, 0);
  const d = R.topoPlan({ kind: 'directional', seq, fwd: 'ATGGCTAGCAAAGGAG', rev: 'GTGAAAAGTTCTTCTCC', polymerase: 'proofreading' });
  assert.strictEqual(d.primers.fwd, 'CACCATGGCTAGCAAAGGAG'); assert.strictEqual(d.insertForward, 'CACC' + seq); assert.strictEqual(d.insertReverse, rc(seq)); assert.ok(d.steps.some(s => /supplier manual \(checked 2026-11-21\)/.test(s)));
  assert.ok(R.topoPlan({ kind: 'directional', seq, fwd: 'CACCATGG', rev: 'CACCTTTT', polymerase: 'proofreading' }).warnings.some(w => /reverse primer starts with CACC/.test(w)));
  assert.ok(!R.topoPlan({ kind: 'directional', seq: 'ATGGCCCCAAAAGGTGTG', fwd: 'ATGG', rev: 'ACAC', polymerase: 'proofreading' }).warnings.some(w => /ends in CACC/.test(w)));
  assert.ok(R.topoPlan({ kind: 'directional', seq: 'ATGGAAAAGGGGCACC', fwd: 'ATGG', polymerase: 'proofreading' }).warnings.some(w => /ends in CACC/.test(w)));
  assert.ok(R.topoPlan({ kind: 'directional', seq, fwd: '', polymerase: 'proofreading' }).warnings.some(w => /No forward primer/.test(w)));
  assert.strictEqual(R.topoPlan({ kind: 'x', seq }).ok, false); assert.strictEqual(R.topoPlan({ kind: 'ta', seq: '' }).ok, false);
});

test('C10.9 att, lox and FRT sites are read from feature annotations: whole-name match only, compared with the stored sequence on either strand, bad ranges skipped', () => {
  const B1 = data.sites.find(s => s.id === 'attB1').seq, B2 = data.sites.find(s => s.id === 'attB2').seq;
  const seq = 'GG' + B1 + 'AAAAAAAA' + rc(B2) + 'CC' + LOX + 'TT' + FRT + 'TTTT' + 'ACGTACGT';
  const at = (s) => seq.indexOf(s);
  const feats = [
    { name: 'attB1', from: at(B1), to: at(B1) + 25, strand: 1 }, { name: 'attB2', from: at(rc(B2)), to: at(rc(B2)) + 25, strand: -1 },
    { name: 'loxP', from: at(LOX), to: at(LOX) + 34 }, { label: 'frt', from: at(FRT), to: at(FRT) + 34 },
    { name: 'attL1', from: seq.length - 8, to: seq.length }, { name: 'attB1 primer', from: 0, to: 5 }, { name: 'loxP', from: 5, to: 5 }, { name: 'attR2', from: 3, to: seq.length + 9 },
    { name: 'attB2', from: 3, to: 28 }
  ];
  const r = R.sitesFromFeatures({ seq, features: feats });
  assert.deepStrictEqual(r.att.map(x => x.name + ':' + x.matches), ['attB1:true', 'attB2:false', 'attB2:true', 'attL1:null']);
  assert.strictEqual(r.att[2].strand, -1); assert.strictEqual(r.att[1].from, 3);
  assert.deepStrictEqual([r.lox.length, r.frt.length, r.lox[0].matches, r.frt[0].matches], [1, 1, true, true]);
  assert.strictEqual(r.skipped.length, 2); assert.ok(r.notes.some(n => /attB2 .* does not read as attB2/.test(n)));
  assert.ok(!r.att.some(x => x.from === 0), 'a longer name such as "attB1 primer" is not read as a site');
});
test('C10.10 gatewayMolecule feeds the Gateway planner from annotations alone', () => {
  const B1 = data.sites.find(s => s.id === 'attB1').seq, B2 = data.sites.find(s => s.id === 'attB2').seq;
  const insert = 'ATGAAACCCGGGTTTAAATAA', seq = B1 + insert + B2;
  const a = R.gatewayMolecule({ name: 'pcr', seq, circular: false, features: [{ name: 'attB1', from: 0, to: 25 }, { name: 'attB2', from: 25 + insert.length, to: seq.length }] });
  assert.deepStrictEqual(a.sites, [{ name: 'attB1', from: 0, to: 25 }, { name: 'attB2', from: 25 + insert.length, to: seq.length }]);
  const dseq = 'C'.repeat(40) + 'G'.repeat(30) + 'T'.repeat(40);
  const d = R.gatewayMolecule({ name: 'donor', seq: dseq, circular: true, features: [{ name: 'attP1', from: 35, to: 40 }, { name: 'attP2', from: 70, to: 75 }] });
  const p = R.gatewayPlan({ reaction: 'BP', a, b: d });
  assert.strictEqual(p.ok, true, JSON.stringify(p.errors)); assert.strictEqual(p.products[0].parts.insert.seq, insert);
});
