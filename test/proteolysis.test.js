// Wave 1 spec 05, P4 (digest, peptide masses, site finder, intact mass with modifications) and P7 (import by accession, parsing only).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const L = require('../app/js/core/proteolysis.js');
const I = require('../app/js/core/protein-import.js');
const formats = require('../app/js/core/formats.js');
const M = require('../app/js/data/mass-data.js');
const D = require('../app/js/data/protein-constants.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, (msg || '') + ' got ' + a + ' expected ' + b);
const fx = n => fs.readFileSync(path.join(__dirname, 'fixtures', 'protein-import', n), 'utf8');

// ── masses ──
test('P4 element masses are cited, and the residue formulae reproduce the residue table the program already holds', () => {
  const src = fs.readFileSync(path.join(__dirname, '..', 'app', 'js', 'data', 'mass-data.js'), 'utf8');
  assert.match(src, /Audi.*2003.*Nucl Phys A 729/); assert.match(src, /Wieser.*2006.*Pure Appl Chem 78/); assert.match(src, /Mohr.*2016.*Rev Mod Phys 88/);
  assert.match(src, /STATUS:.*not been compared/s, 'the data file says its numbers are not checked against the printed tables');
  for (const a of Object.keys(M.residues)) {
    near(L.mass(M.residues[a], 'mono') + L.mass(M.water, 'mono'), D.mono[a], 1e-4, a + ' monoisotopic');
    near(L.mass(M.residues[a], 'average') + L.mass(M.water, 'average'), D.average[a], 0.01, a + ' average');
  }
});

test('P4 intact mass of triglycine: C6H11N3O4 = 72 + 11 x 1.00782503 + 3 x 14.00307400 + 4 x 15.99491462 = 189.074956; [M+H]+ adds a proton', () => {
  const r = L.intactMass('GGG');
  assert.strictEqual(r.formulaText, 'C6H11N3O4');
  near(r.mono, 189.074956, 1e-6);
  near(r.average, 6 * 12.0107 + 11 * 1.00794 + 3 * 14.0067 + 4 * 15.9994, 1e-9);
  near(r.ions[0].mz, 189.074956 + 1.00727646688, 1e-6);
  near(r.ions[1].mz, (189.074956 + 2 * 1.00727646688) / 2, 1e-6);
});

test('P4 modifications: phosphorylation adds HPO3 = 79.966331; two on one serine is warned; a disulfide takes off two hydrogens (2.015650)', () => {
  const a = L.intactMass('GGS'), b = L.intactMass('GGS', {}), p = L.intactMass('GGS', { mods: [{ id: 'phospho' }] });
  near(p.mono - a.mono, 1.00782503207 + 30.97376163 + 3 * 15.99491461956, 1e-9);
  near(p.mono - a.mono, 79.966331, 1e-5);
  assert.ok(L.intactMass('GGS', { mods: [{ id: 'phospho', count: 2 }] }).warnings.some(w => /only 1 eligible/.test(w)));
  const ox = L.intactMass('ACCA', { disulfides: 1 }), red = L.intactMass('ACCA');
  near(red.mono - ox.mono, 2 * 1.00782503207, 1e-9);
  assert.ok(L.intactMass('ACAA', { disulfides: 1 }).warnings.some(w => /need 2 Cys/.test(w)));
  const am = L.intactMass('GGG', { cTermAmide: true });
  near(L.intactMass('GGG').mono - am.mono, 15.99491461956 - 14.0030740048 - 1.00782503207, 1e-9);   // O replaced by NH: 0.984016
  assert.ok(L.intactMass('AAK', { mods: [{ id: 'nope' }] }).warnings[0].includes('Unknown modification'));
  assert.ok(L.modifications().length >= 15);
});

test('P4 removing the start Met subtracts the Met residue (131.040485) and is refused when the first residue is not Met', () => {
  const a = L.intactMass('MGGG'), b = L.intactMass('MGGG', { removeMet: true });
  near(a.mono - b.mono, 131.040485, 1e-5);
  assert.ok(L.intactMass('GGG', { removeMet: true }).warnings.some(w => /not Met/.test(w)));
});

// ── sites and digests ──
test('P4 trypsin cuts after K and R but not before P; the blocked site is listed; the protein’s own end is not a site', () => {
  const s = L.sites('AAKAARPAAK', 'trypsin');
  assert.deepStrictEqual(s.map(x => [x.after, !!x.blocked]), [[2, false], [5, true]]);
  assert.deepStrictEqual(L.sites('AAKAARPAAK', 'trypsin', { ignoreProline: true }).map(x => x.after), [2, 5]);
  assert.throws(() => L.sites('AAK', 'nothing'), /Unknown protease/);
});

test('P4 digest of AAKAARPAAK with trypsin: peptides AAK and AARPAAK; AAK is C12H24N4O4 = 288.179755 (hand: 144 + 24 x 1.00782503 + 4 x 14.0030740 + 4 x 15.9949146)', () => {
  const d = L.digest('AAKAARPAAK', 'trypsin');
  assert.deepStrictEqual(d.map(x => x.seq), ['AAK', 'AARPAAK']);
  assert.strictEqual(d[0].formula, 'C12H24N4O4');
  near(d[0].mono, 288.179755, 1e-6);
  near(d[0].mz[1], 288.179755 + 1.00727646688, 1e-6);
  near(d[0].mz[2], (288.179755 + 2 * 1.00727646688) / 2, 1e-6);
  assert.deepStrictEqual([d[0].from, d[0].to, d[1].from, d[1].to], [0, 3, 3, 10]);
  const m1 = L.digest('AAKAARPAAK', 'trypsin', { missed: 1 });
  assert.deepStrictEqual(m1.map(x => x.seq), ['AAK', 'AAKAARPAAK', 'AARPAAK']);
  assert.strictEqual(m1[1].missed, 1);
  near(m1[1].mono, L.intactMass('AAKAARPAAK').mono, 1e-9, 'a peptide that is the whole protein has the intact mass');
  assert.deepStrictEqual(L.digest('AAKAARPAAK', 'trypsin', { minLength: 4 }).map(x => x.seq), ['AARPAAK']);
});

test('P4 the pieces of a complete digest add up to the whole: masses sum to the protein plus one water per cut', () => {
  const seq = 'MKWVTFISLLFLFSSAYSRGVFRRDTHKSEIAHRFKDLGEEHFK';
  const parts = L.digest(seq, 'trypsin'), whole = L.intactMass(seq).mono, water = 2 * 1.00782503207 + 15.99491461956;
  assert.strictEqual(parts.map(p => p.seq).join(''), seq);
  near(parts.reduce((t, p) => t + p.mono, 0), whole + (parts.length - 1) * water, 1e-6);
});

test('P4 fixed carbamidomethyl on Cys adds 57.021464 per Cys; cyanogen bromide leaves a homoserine lactone, 48.003371 lighter, except at the protein end', () => {
  const plain = L.digest('AACAAK', 'trypsin')[0], alk = L.digest('AACAAK', 'trypsin', { fixed: ['carbamidomethyl'] })[0];
  near(alk.mono - plain.mono, 57.021464, 1e-5);
  const c = L.digest('AAMGGMAA', 'cnbr');
  assert.deepStrictEqual(c.map(x => x.seq), ['AAM', 'GGM', 'AA']);
  near(L.intactMass('AAM').mono - c[0].mono, 48.003371, 1e-5);
  near(L.intactMass('AA').mono, c[2].mono, 1e-9);
});

test('P4 the other site rules cut where they say', () => {
  const cut = (s, id) => L.sites(s, id).filter(x => !x.blocked).map(x => x.after);
  assert.deepStrictEqual(cut('AAENLYFQGAA', 'tev'), [7]);
  assert.deepStrictEqual(cut('AAENLYFQPAA', 'tev'), []);
  assert.deepStrictEqual(cut('ALVPRGSA', 'thrombin'), [4]);
  assert.deepStrictEqual(cut('AAIEGRAA', 'factorxa'), [5]);
  assert.deepStrictEqual(cut('AADDDDKAA', 'enterokinase'), [6]);
  assert.deepStrictEqual(cut('AADAA', 'aspn'), [1]);
  assert.deepStrictEqual(cut('AAFAAYPAAW', 'chymo-high'), [2, 8].slice(0, 1).concat([]), 'F cuts, Y before P is blocked; the final W has nothing after it');
  assert.deepStrictEqual(cut('AAEAAEP', 'gluc'), [2]);
  assert.deepStrictEqual(cut('AAKPAK', 'lysc'), [2]);
  assert.deepStrictEqual(cut('AARPAR', 'argc'), []);
  assert.deepStrictEqual(cut('AAEAADA', 'gluc-phos'), [2, 5]);
});

test('P4 every protease rule names a source and a status; none is marked verified without a check date', () => {
  const list = L.proteases();
  assert.ok(list.length >= 12);
  for (const p of list) {
    assert.ok(p.source && p.rule, p.id);
    assert.ok(['verified', 'UNVERIFIED'].includes(p.status), p.id);
    if (p.status === 'verified') assert.match(p.checkedOn || '', /^\d{4}-\d{2}-\d{2}$/, p.id + ' marked verified without a check date');
  }
});

// ── P7 ──
test('P7 accessions: RefSeq, GenBank and keyed-line forms are accepted, case and version handled, anything else is refused in plain words', () => {
  for (const a of ['NP_000509.1', 'np_000509', 'XP_011520001.2', 'WP_000000001.1', 'AAA12345.1', 'P68871', 'Q8N726', 'A0A024R161']) assert.ok(I.checkAccession(a).ok, a);
  assert.strictEqual(I.checkAccession(' np_000509.1 ').accession, 'NP_000509.1');
  for (const a of ['', 'hello world', 'NM_000518.5', '12345', 'NP_1', 'NP_000509.1 NP_000510.1', "NP_000509.1';drop"]) assert.ok(!I.checkAccession(a).ok, a);
  assert.match(I.checkAccession('NM_000518.5').error, /protein accession/);
});

test('P7 the request holds one accession and the tool name, and nothing about the user or the sequence', () => {
  const r = I.buildRequest('np_000509.1');
  assert.strictEqual(r.url, 'https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi?db=protein&id=NP_000509.1&rettype=gp&retmode=text&tool=CloneBio');
  assert.deepStrictEqual(Object.keys(r.params).sort(), ['db', 'id', 'retmode', 'rettype', 'tool']);
  assert.throws(() => I.buildRequest('bogus'), /protein accession/);
});

test('P7 a GenPept record is read, its source is stored in the comment, and the comment survives saving and reading again', () => {
  const r = I.parseRecord(fx('hbb.gp'), { accession: 'NP_000509.1', retrieved: '2026-11-12T10:00:00Z', via: 'efetch' });
  assert.strictEqual(r.doc.molecule, 'protein');
  assert.strictEqual(r.doc.seq.length, 147); assert.strictEqual(r.doc.seq.slice(0, 10), 'MVHLTPEEKS');
  assert.deepStrictEqual(r.source, { db: 'NCBI Protein', accession: 'NP_000509.1', format: 'GenPept', via: 'efetch', retrieved: '2026-11-12', organism: 'Homo sapiens', description: '' });
  assert.match(r.doc.meta.comment, /Imported by CloneBio from NCBI Protein, accession NP_000509\.1, retrieved 2026-11-12 \(GenPept\)\./);
  assert.match(r.doc.meta.comment, /efetch\.fcgi\?db=protein&id=NP_000509\.1/);
  const text = formats.writeAs('gp', r.doc), back = formats.parse('x.gp', new TextEncoder().encode(text)).docs[0];
  assert.match(back.meta.comment, /Imported by CloneBio from NCBI Protein/);
  assert.strictEqual(back.seq, r.doc.seq);
});

test('P7 FASTA and keyed-line-layout records are read; pasting is labelled as pasted and names no web address', () => {
  const f = I.parseRecord(fx('hbb.fasta'), { accession: 'NP_000509.1', via: 'pasted' });
  assert.strictEqual(f.doc.seq.length, 147); assert.strictEqual(f.source.format, 'FASTA'); assert.strictEqual(f.source.via, 'pasted');
  assert.ok(!/eutils/.test(f.doc.meta.comment)); assert.match(f.doc.meta.comment, /from pasted text/);
  const u = I.parseRecord(fx('hbb.keyed.txt'), { via: 'pasted' });
  assert.strictEqual(u.doc.seq.length, 147); assert.strictEqual(u.source.accession, 'P68871');
  assert.strictEqual(u.source.organism, 'Homo sapiens (Human)'); assert.strictEqual(u.source.description, 'Hemoglobin subunit beta');
  assert.strictEqual(u.doc.seq, f.doc.seq);
  assert.deepStrictEqual(u.warnings, []);
});

test('P7 a missing record, a web page, a nucleotide record and an empty reply are each refused with a plain message', () => {
  assert.throws(() => I.parseRecord(fx('not-found.txt'), { via: 'efetch' }), /did not find/);
  assert.throws(() => I.parseRecord('<html><body>Service unavailable</body></html>', { via: 'efetch' }), /web page or XML/);
  assert.throws(() => I.parseRecord(fx('dna.gb'), { via: 'pasted' }), /nucleotide/);
  assert.throws(() => I.parseRecord('   ', {}), /empty/);
});
