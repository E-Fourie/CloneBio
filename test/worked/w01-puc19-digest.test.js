// WORKED EXAMPLE W01: restriction fragments of a pUC19-sized vector cut with EcoRI and HindIII.
// Source: Yanisch-Perron C, Vieira J, Messing J (1985) "Improved M13 phage cloning vectors and host strains: nucleotide sequences of the
//   M13mp18 and pUC19 vectors", Gene 33:103-119 (INSDC record L09137, 2,686 bp). Cut positions: the restriction enzyme database release named
//   in NOTICE.md (Roberts RJ et al. 2015, Nucleic Acids Res 43:D298-D299).
// Derivation: the pUC19 polylinker reads GAATTC GAGCTC GGTACC CGGGGATCC TCTAGA GTCGAC CTGCAG GCATGC AAGCTT. EcoRI cuts G^AATTC and HindIII
//   A^AGCTT, each after the first base of its site. With the EcoRI site starting at base 396 and the HindIII site at base 447, the cuts fall
//   after 396 and after 447, giving a fragment of 447 - 396 = 51 bases (the polylinker) and 2,686 - 51 = 2,635 bases (the backbone).
// Checked: 2026-11-11 by the test author from the arithmetic above. VERIFY the site starts 396 and 447 against record L09137: the backbone here
//   is synthetic (seeded) and only the polylinker and its place are taken from the published record. Tolerance: exact.
const test = require('node:test');
const assert = require('node:assert');
const P = require('../lib/prng.js');
const dig = require('../../app/js/core/digest.js');

const MCS = 'GAATTCGAGCTCGGTACCCGGGGATCCTCTAGAGTCGACCTGCAGGCATGCAAGCTT';
function vector() {
  const r = P.mulberry32(19);
  const clean = s => s.replace(/GAATTC/g, 'GAGTTC').replace(/AAGCTT/g, 'AAGCTG');
  const left = clean(P.dnaString(r, 395)), right = clean(P.dnaString(r, 2686 - 395 - MCS.length));
  return { name: 'pUC19-like', seq: left + MCS + right, circular: true, features: [] };
}

test('W01 EcoRI plus HindIII cut the pUC19-sized vector into 51 and 2,635 bases, after positions 396 and 447', () => {
  const d = vector();
  assert.strictEqual(d.seq.length, 2686);
  const r = dig.digest(d, ['EcoRI', 'HindIII']);
  assert.deepStrictEqual(r.cuts.map(c => c.pos), [396, 447]);
  assert.deepStrictEqual(r.fragments.map(f => f.length).sort((a, b) => a - b), [51, 2635]);
});
