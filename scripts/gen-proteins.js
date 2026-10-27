// Rebuilds app/js/data/protein-features.js: reference proteins (from UniProt, CC BY 4.0) used to recognise coding sequences whatever
// codons they were written in, so a human-, plant- or yeast-optimised Cas9 is still found.
//   node scripts/gen-proteins.js
const fs = require('node:fs');
const path = require('node:path');

// name shown, UniProt accession, optional catalytic residues: [position, residue in the working protein]
const PROTEINS = [
  ['SpCas9', 'Q99ZW2', { sites: [[10, 'D'], [840, 'H']], dead: 'dCas9', nickase: 'Cas9 nickase', label: 'Cas9' }],
  ['SaCas9', 'J7RUA5', { sites: [[10, 'D'], [580, 'N']], dead: 'dSaCas9', nickase: 'SaCas9 nickase', label: 'SaCas9' }],
  ['FnCas12a (Cpf1)', 'A0Q7Q2', { sites: [[917, 'D']], dead: 'dFnCas12a', nickase: 'FnCas12a', label: 'FnCas12a (Cpf1)' }],
  ['AsCas12a (Cpf1)', 'U2UMQ6', { sites: [[908, 'D']], dead: 'dAsCas12a', nickase: 'AsCas12a', label: 'AsCas12a (Cpf1)' }],
  ['GFP (Aequorea)', 'P42212'], ['Cre recombinase', 'P06956'], ['Flp recombinase', 'P03870'], ['T7 RNA polymerase', 'P00573'],
  ['NeoR / KanR (nptII)', 'P00552'], ['TEM-1 beta-lactamase (AmpR)', 'P62593'], ['LacZ (beta-galactosidase)', 'P00722'], ['LacI repressor', 'P03023'],
  ['firefly luciferase', 'P08659'], ['PuroR (pac)', 'P13249'], ['HygR (hph)', 'P00557'], ['streptavidin', 'P22629'], ['MBP (maltose-binding protein)', 'P0AEX9'], ['CcdB', 'P62554']
];

(async () => {
  const out = [];
  for (const [name, acc, cat] of PROTEINS) {
    const res = await fetch('https://rest.uniprot.org/uniprotkb/' + acc + '.fasta', { headers: { 'User-Agent': 'CloneBio-data-build' } });
    if (!res.ok) throw new Error(acc + ': HTTP ' + res.status);
    const lines = (await res.text()).trim().split('\n');
    const seq = lines.slice(1).join('').trim();
    if (!/^[ACDEFGHIKLMNPQRSTVWY]+$/.test(seq)) throw new Error(acc + ': unexpected letters');
    if (cat) for (const [pos, wt] of cat.sites) if (seq[pos - 1] !== wt) throw new Error(acc + ': residue ' + pos + ' is ' + seq[pos - 1] + ', expected ' + wt);
    out.push(Object.assign({ name, accession: acc, seq }, cat ? { catalytic: cat } : {}));
    console.log('ok', name.padEnd(30), acc, seq.length, 'aa');
    await new Promise(r => setTimeout(r, 300));
  }
  const js = "// Reference proteins from UniProt (CC BY 4.0), used to recognise coding sequences whatever codons they use (see scripts/gen-proteins.js).\n// `catalytic` marks the active-site residues of nucleases: if they are changed (for example D10A and H840A in Cas9) the protein is named as the\n// dead or nicking version.\n// Generated. Do not edit.\n(function (root) {\n  const proteins = " + JSON.stringify(out) + ";\n  if (typeof module === 'object' && module.exports) module.exports = proteins;\n  else (root.CloneBioData = root.CloneBioData || {}).proteinFeatures = proteins;\n})(typeof self !== 'undefined' ? self : this);\n";
  fs.writeFileSync(path.join(__dirname, '../app/js/data/protein-features.js'), js);
  console.log(out.length + ' proteins written');
})().catch(e => { console.error(e.message); process.exit(1); });
