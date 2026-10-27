// Turns the raw output of gen-features.js (hundreds of names exactly as people wrote them, including project-specific ones)
// into the built-in library of well-known elements.
//   node scripts/curate-features.js raw-library.js
// A mined feature is kept only if its name matches one of the RULES below, which also give it a standard name and type. Everything else
// (one-off constructs, barcodes, gRNA targets, fragments, lab-specific names) is dropped. Up to two sequence variants are kept per name.
// The features picked by name from public records (support 0) are always kept.
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

// [pattern, standard name, type]
const RULES = [
  [/^cmv promoter$/i, 'CMV promoter', 'promoter'], [/^cmv enhancer$/i, 'CMV enhancer', 'enhancer'], [/^mcmv promoter/i, 'minimal CMV promoter', 'promoter'],
  [/^sv40 promoter$/i, 'SV40 promoter', 'promoter'], [/^ef-?1\s?(a|α)( promoter)?$|^ef-1α promoter$/i, 'EF-1α promoter', 'promoter'], [/^efs$/i, 'EFS promoter', 'promoter'],
  [/^cag promoter$/i, 'CAG promoter', 'promoter'], [/^u6[ -]?(promoter|26p)?$|^u6 promoter$/i, 'U6 promoter', 'promoter'], [/^h1 promoter$/i, 'H1 promoter', 'promoter'],
  [/^t3[ _]?promoter$/i, 'T3 promoter', 'promoter'], [/^rsv promoter$/i, 'RSV promoter', 'promoter'], [/^tre3g$/i, 'TRE3G promoter', 'promoter'],
  [/^lac uv5 promoter$/i, 'lacUV5 promoter', 'promoter'], [/^(lac promoter|p lac prom)$/i, 'lac promoter', 'promoter'], [/^ampr promoter$/i, 'AmpR promoter', 'promoter'],
  [/^camv 35s promoter( \(enhanced\))?$/i, 'CaMV 35S promoter', 'promoter'], [/^nos promoter$/i, 'NOS promoter', 'promoter'], [/^ara?bad promoter|^pbad$/i, 'araBAD promoter', 'promoter'],
  [/^(t7 ter|t7 terminator)$/i, 'T7 terminator', 'terminator'], [/^nos terminator$/i, 'NOS terminator', 'terminator'], [/^ocs terminator$/i, 'OCS terminator', 'terminator'],
  [/^t35s$/i, 'CaMV 35S terminator', 'terminator'], [/^rrnb t1 terminator$/i, 'rrnB T1 terminator', 'terminator'], [/^rrnb t2 terminator$/i, 'rrnB T2 terminator', 'terminator'],
  [/^bgh poly\(a\) signal$/i, 'bGH poly(A) signal', 'polyA_signal'], [/^sv40 (poly\(a\) signal|polya|early pa)$/i, 'SV40 poly(A) signal', 'polyA_signal'],
  [/^camv poly\(a\) signal$/i, 'CaMV poly(A) signal', 'polyA_signal'], [/^poly\(a\) signal$/i, 'poly(A) signal', 'polyA_signal'],
  [/^(ori|pUC ori)$/i, 'pUC ori', 'rep_origin'], [/^f1 ori$/i, 'f1 ori', 'rep_origin'], [/^sv40 ori$/i, 'SV40 ori', 'rep_origin'], [/^oriv$/i, 'oriV', 'rep_origin'], [/^trfa$/i, 'trfA', 'CDS'],
  [/^(ampr|ap r)$/i, 'AmpR', 'CDS'], [/^(kanr|kan\(r\)|neor\/kanr|neor)$/i, 'KanR / NeoR', 'CDS'], [/^cmr$/i, 'CmR', 'CDS'], [/^(smr|sm\/sp.*)$/i, 'SmR / SpecR', 'CDS'],
  [/^hygr$/i, 'HygR', 'CDS'], [/^bleor$/i, 'BleoR', 'CDS'], [/^puror$/i, 'PuroR', 'CDS'], [/^gentr$/i, 'GentR', 'CDS'], [/^ccdb$/i, 'ccdB', 'CDS'],
  [/^egfp$/i, 'EGFP', 'CDS'], [/^sfgfp$/i, 'sfGFP', 'CDS'], [/^mcherry$/i, 'mCherry', 'CDS'], [/^td ?tomato( codon optimised)?$/i, 'tdTomato', 'CDS'],
  [/^(luciferase|firefly luciferase)$/i, 'luciferase', 'CDS'], [/^r-luc$/i, 'Renilla luciferase', 'CDS'], [/^lacz[a_α]( .*)?$/i, 'lacZα', 'CDS'],
  [/^3xflag$/i, '3xFLAG', 'CDS'], [/^3xha$/i, '3xHA', 'CDS'], [/^v5 tag$/i, 'V5 tag', 'CDS'], [/^gb1$/i, 'GB1', 'CDS'], [/^spycatcher$/i, 'SpyCatcher', 'CDS'],
  [/^t2a$/i, 'T2A', 'CDS'], [/^pest$/i, 'PEST', 'CDS'], [/^\(g4s\)3 linker$/i, '(G4S)3 linker', 'CDS'],
  [/^(sv40 nls|nlssv40)$/i, 'SV40 NLS', 'CDS'], [/^nucleoplasmin nls$/i, 'nucleoplasmin NLS', 'CDS'], [/^nls bipartat$/i, 'bipartite NLS', 'CDS'],
  [/^wpre$/i, 'WPRE', 'misc_feature'], [/^cppt\/cts$/i, 'cPPT/CTS', 'misc_feature'], [/^rre$/i, 'RRE', 'misc_feature'], [/^hiv-1 ψ$/i, 'HIV-1 Ψ', 'misc_feature'],
  [/^(3' ltr|3' ltr-δu3)$/i, '3′ LTR', 'LTR'], [/^pause site$/i, 'pause site', 'misc_feature'],
  [/^loxp$/i, 'loxP', 'protein_bind'], [/^frt$/i, 'FRT', 'protein_bind'], [/^att[bplr][1-5]$/i, m => 'att' + m[0].slice(3).toUpperCase().replace(/^([BPLR])/, c => c), 'protein_bind'],
  [/^cap binding site$/i, 'CAP binding site', 'protein_bind'], [/^tet operator$/i, 'tet operator', 'protein_bind'], [/^lac operator( \(fragment\))?$/i, 'lac operator', 'protein_bind'],
  [/^(lb|tdna-lb|lb t-dna repeat)$/i, 'T-DNA left border', 'misc_feature'], [/^(rb|rb t-dna repeat|rb short)$/i, 'T-DNA right border', 'misc_feature'],
  [/^(m13_pUC_rev_primer|m13_reverse_primer)$/i, 'M13 rev primer site', 'primer_bind'],
  [/^pcocas9$/i, 'pcoCas9', 'CDS'], [/^dlbcpf1$/i, 'dLbCpf1', 'CDS'], [/^dascpf1$/i, 'dAsCpf1', 'CDS'], [/^rfxcas13d$/i, 'RfxCas13d', 'CDS'],
  [/^dpbcasx$/i, 'DpbCasX', 'CDS'], [/^mini-dsacas9/i, 'mini-dSaCas9', 'CDS'], [/^grna scaffold$/i, 'gRNA scaffold', 'misc_feature'], [/^lbcpf1 crrna repeat$/i, 'LbCpf1 crRNA repeat', 'repeat_region'],
  [/^cat$/i, 'CmR (CAT)', 'CDS'], [/^sv40 origin of replication$/i, 'SV40 ori', 'rep_origin'], [/^oriv, incp origin of replication$/i, 'oriV', 'rep_origin'],
  [/^puc replication origin$/i, 'pUC ori', 'rep_origin'], [/^epitope tag from simian virus 5; v5 tag$/i, 'V5 tag', 'CDS'], [/^6xhis affinity tag; 6xhis$/i, '6xHis', 'CDS'],
  [/^p2a linker/i, 'P2A', 'CDS'], [/^emcv ires$/i, 'EMCV IRES', 'misc_feature'], [/^encodes thrombin recognition site$/i, 'thrombin site', 'CDS'],
  [/^sacb gene/i, 'sacB', 'CDS'], [/^dhfr$/i, 'DHFR', 'CDS'], [/^sh ble$/i, 'BleoR', 'CDS'], [/^bla promoter$/i, 'AmpR promoter', 'promoter'],
  [/^t3 rna polymerase$/i, 'T3 promoter', 'promoter'], [/^bidirectional tet-responsive promoter$/i, 'TRE promoter (bidirectional)', 'promoter']
];

function load(file) {
  const ctx = { self: {}, window: {}, module: undefined };
  vm.createContext(ctx);
  vm.runInContext(fs.readFileSync(file, 'utf8').replace(/\(typeof self !== 'undefined' \? self : this\)/, '(self)'), ctx);
  return (ctx.self.CloneBioData || ctx.window.CloneBioData).features;
}

const raw = load(path.resolve(process.argv[2]));
const out = raw.filter(f => f.support === 0);
const kept = new Map();
for (const f of raw) {
  if (f.support === 0) continue;
  const name = f.name.replace(/\s+/g, ' ').trim();
  for (const [re, std, type] of RULES) {
    const m = re.exec(name);
    if (!m) continue;
    const standard = typeof std === 'function' ? std(m) : std;
    const list = kept.get(standard) || [];
    list.push({ name: standard, type, seq: f.seq, support: f.support });
    kept.set(standard, list);
    break;
  }
}
const have = new Set(out.map(f => f.seq));
for (const [, list] of kept) {
  list.sort((a, b) => b.support - a.support);
  // keep the commonest sequence, and the next one if it is a clearly different (and well supported) variant
  const picks = [];
  for (const f of list) {
    if (have.has(f.seq) || picks.length >= (f.seq.length < 40 ? 1 : 2)) continue;
    if (picks.length && Math.abs(f.seq.length - picks[0].seq.length) > 0.1 * picks[0].seq.length) continue;   // a variant is about the same length, not a fragment
    picks.push(f); have.add(f.seq);
  }
  picks.forEach((f, i) => out.push(i ? Object.assign(f, { name: f.name + ' (variant)' }) : f));
}
out.sort((a, b) => (b.support === 0) - (a.support === 0) || b.support - a.support || a.name.localeCompare(b.name));
const js = "// Common plasmid features: well-known elements named in the usual way, from public GenBank records at NCBI and from features that recur across many\n// plasmids (scripts/gen-features.js, then scripts/curate-features.js). Each has a name, a type, the sequence in the feature's own direction, and\n// `support`, the number of different plasmids it was seen in (0 for the ones picked by name).\n// Generated. Do not edit.\n(function (root) {\n  const features = " + JSON.stringify(out) + ";\n  if (typeof module === 'object' && module.exports) module.exports = features;\n  else (root.CloneBioData = root.CloneBioData || {}).features = features;\n})(typeof self !== 'undefined' ? self : this);\n";
fs.writeFileSync(path.join(__dirname, '../app/js/data/feature-library.js'), js);
console.log(out.length + ' features: ' + out.filter(f => f.support === 0).length + ' picked by name, ' + out.filter(f => f.support > 0).length + ' recurring');
for (const f of out) console.log(String(f.support).padStart(5), f.type.padEnd(13), String(f.seq.length).padStart(5), f.name);
