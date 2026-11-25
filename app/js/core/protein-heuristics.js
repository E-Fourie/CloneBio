// @ts-check
// Protein features by simple rules, each labelled as a heuristic (Wave 2 slice A, P5 and P6).
//
//   const H = CloneBio.proteinheur;
//   H.lowComplexity(seq, { window, trigger })  -> { label, method, params, regions: [{ from, to, entropy }], windows[] }
//   H.coiledCoil(seq, { window, minScore })    -> { label, method, params, regions: [{ from, to, register, score }], scores[] }
//   H.disorder(seq, { window })                -> { label, method, params, whole: { hydropathy, charge, boundary, disordered }, regions[] }
//   H.modifications(seq)                       -> { label, method, motifs: [{ id, name, from, to, match, note }], catalogue[] }
//
// NOTHING HERE IS A PREDICTION IN THE USUAL SENSE. Every result carries `label: 'HEURISTIC'`, the rule in words (`method`), its parameters
// and a status per parameter set. Positions are 0-based and half open. No result has been tested against experiment by this program;
// the tests check that each rule does what its description says, on small sequences worked by hand.
//
// Low complexity. The Shannon entropy of the residue counts in a sliding window; a window with entropy at or below `trigger` is
// flagged and overlapping flagged windows are merged. The idea of a compositional-complexity window is that of Wootton JC, Federhen S (1993)
// Comput Chem 17:149-163; this is the plain entropy version without their probability-based extension step. Defaults (window 12,
// trigger 2.2 bits) equal the SEG program's documented defaults (trigger window length 12, trigger complexity K1 2.2 bits; the man page
// at https://ftp.ncbi.nlm.nih.gov/pub/seg/seg/seg.doc, read 2026-11-18): status verified for those two numbers only. SEG also has an
// extension complexity K2 (2.5) and a probability-based optimisation step that this version does not have.
//
// Coiled coil. A heptad repeat (positions a to g, with a and d facing the core) packs two helices when the a and d positions are hydrophobic
// (Crick FHC (1953) Acta Cryst 6:689-697; McLachlan AD, Stewart M (1975) J Mol Biol 98:293-304). For every window and every one of the
// seven registers: score = share of a and d positions holding L, I, V, M, F, Y or W, less the share of the other five positions that
// do (so a uniformly greasy stretch scores low). A window is flagged when its best register scores at least `minScore` (default 0.5).
// It uses no residue-pair statistics, so it finds idealised repeats and misses degenerate ones. Defaults: window 28, minScore 0.5: UNVERIFIED (no source for the minScore was found; the window of 28 was not checked against any COILS description). Berger et al. 1995 (PNAS 92:8259, PMC41136) was opened on 2026-11-21 but only its abstract is readable there (no window or score text), so nothing was compared; the cut-off stays the program's own setting.
//
// Disorder. The charge-hydropathy rule of Uversky VN, Gillespie JR, Fink AL (2000) Proteins 41:415-427: a sequence is on the unfolded side
// when its mean hydropathy <H> (Kyte-Doolittle values rescaled to 0 to 1 by (kd + 4.5) / 9) is below (<R> + 1.151) / 2.785, where <R> is
// the absolute mean net charge at pH 7 (K and R +1, D and E -1, H 0, per residue). The two constants were checked on 2026-11-18: the line
// <q> = 2.785 <H> - 1.151 is quoted as Uversky's boundary in a peer-reviewed review (Biomolecules/IJMS, PMC7503639) and the Kyte-Doolittle
// scale as the one it was built on (Huang et al. 2015, BMC Bioinformatics 16:241, PMC4304195); the original paper was not read, and the window
// (default 41) is this program's own choice, so the settings as a whole stay UNVERIFIED. Applied to the whole sequence and, with `window` (default 41), to stretches; it is a crude estimate of whether a
// stretch has the composition of an extended, disordered chain, not a map of disorder.
//
// Modification motifs. Only the pattern of residues is looked for. A match means a stretch has the residues of a published consensus; it
// does not mean the site is modified (most matches are not, and a modification can occur at sites that do not match). The consensus
// sequences are listed in `CATALOGUE`, each with its source and status. On 2026-11-18 the CK2 and cAMP-dependent kinase patterns were
// compared with PROSITE (PS00006 and PS00004) and are equal: verified. On 2026-11-21 the N-glycosylation and myristoylation patterns were set equal to PROSITE PS00001 and PS00008 (verified), and the 14-3-3 pattern was checked against the abstract of Yaffe et al. 1997 (verified). On 2026-11-21 the SUMO pattern was set from the full text of Rodriguez et al. 2001 (hydrophobic V, I, L, M or F, then Lys, any residue, Glu): verified. A site inside a signal peptide or on the wrong side of a membrane is not excluded.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const D = (typeof module === 'object' && module.exports) ? require('../data/protein-constants.js') : root.CloneBioData.protein;
  const api = factory(D);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).proteinheur = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ D) {
  const LABEL = 'HEURISTIC';
  const clean = (/** @type {string} */ s) => String(s == null ? '' : s).toUpperCase().replace(/[^A-Z]/g, '');

  function merge(/** @type {{from:number,to:number}[]} */ spans, /** @type {number} */ gap) {
    const out = [];
    for (const s of spans.slice().sort((a, b) => a.from - b.from)) {
      const last = out[out.length - 1];
      if (last && s.from <= last.to + gap) last.to = Math.max(last.to, s.to); else out.push({ from: s.from, to: s.to });
    }
    return out;
  }

  function lowComplexity(seq, opts) {
    const o = Object.assign({ window: 12, trigger: 2.2 }, opts || {});
    const s = clean(seq), w = o.window;
    if (!Number.isInteger(w) || w < 4 || w > 200) throw new Error('The window is a whole number of residues from 4 to 200.');
    const windows = [];
    const flagged = [];
    if (s.length >= w) {
      const count = new Map();
      for (let i = 0; i < s.length; i++) {
        count.set(s[i], (count.get(s[i]) || 0) + 1);
        if (i >= w) { const c = (count.get(s[i - w]) || 0) - 1; if (c) count.set(s[i - w], c); else count.delete(s[i - w]); }
        if (i >= w - 1) {
          let H = 0;
          for (const n of count.values()) { const f = n / w; H -= f * Math.log2(f); }
          windows.push(H);
          if (H <= o.trigger + 1e-12) flagged.push({ from: i - w + 1, to: i + 1, entropy: H });
        }
      }
    }
    const regions = merge(flagged, 0).map(r => {
      const sub = s.slice(r.from, r.to), c = new Map();
      for (const ch of sub) c.set(ch, (c.get(ch) || 0) + 1);
      let H = 0; for (const n of c.values()) { const f = n / sub.length; H -= f * Math.log2(f); }
      return { from: r.from, to: r.to, entropy: H, composition: sub };
    });
    return { label: LABEL, method: 'Shannon entropy of residue counts in a sliding window; windows at or below the trigger are flagged and merged (after Wootton and Federhen 1993, without their extension step).', params: { window: w, trigger: o.trigger, status: 'verified', checkedOn: '2026-11-18', source: 'Defaults window 12 and trigger 2.2 bits equal those in the SEG man page, https://ftp.ncbi.nlm.nih.gov/pub/seg/seg/seg.doc (Wootton JC, Federhen S (1993) Comput Chem 17:149-163); this version omits the SEG extension (K2) and optimisation steps' }, regions, windows };
  }

  const CORE = new Set('LIVMFYW');
  function coiledCoil(seq, opts) {
    const o = Object.assign({ window: 28, minScore: 0.5 }, opts || {});
    const s = clean(seq), w = o.window;
    if (!Number.isInteger(w) || w < 14 || w > 200) throw new Error('The window is a whole number of residues from 14 to 200.');
    const scores = [];
    const flagged = [];
    for (let i = 0; i + w <= s.length; i++) {
      let best = -Infinity, reg = 0;
      for (let r = 0; r < 7; r++) {
        let ad = 0, nAd = 0, other = 0, nOther = 0;
        for (let k = 0; k < w; k++) {
          const pos = (k + r) % 7, hyd = CORE.has(s[i + k]) ? 1 : 0;
          if (pos === 0 || pos === 3) { ad += hyd; nAd++; } else { other += hyd; nOther++; }
        }
        const sc = ad / nAd - other / nOther;
        if (sc > best + 1e-12) { best = sc; reg = r; }
      }
      scores.push(best);
      if (best >= o.minScore - 1e-12) flagged.push({ from: i, to: i + w, register: reg, score: best });
    }
    const regions = merge(flagged, 0).map(r => {
      const inside = flagged.filter(f => f.from >= r.from && f.to <= r.to);
      return { from: r.from, to: r.to, register: inside[0].register, score: Math.max(...inside.map(f => f.score)) };
    });
    return { label: LABEL, method: 'Heptad periodicity: share of the a and d positions that are L, I, V, M, F, Y or W, less the share of the other positions that are, in the best of seven registers, over a sliding window.', params: { window: w, minScore: o.minScore, status: 'UNVERIFIED' }, regions, scores };
  }

  const charge = (/** @type {string} */ ch) => (ch === 'K' || ch === 'R' ? 1 : ch === 'D' || ch === 'E' ? -1 : 0);
  function chargeHydropathy(/** @type {string} */ s) {
    let h = 0, q = 0, n = 0;
    for (const ch of s) { if (D.kd[ch] == null) continue; h += (D.kd[ch] + 4.5) / 9; q += charge(ch); n++; }
    if (!n) return { hydropathy: NaN, charge: NaN, boundary: NaN, disordered: false, n };
    const H = h / n, R = Math.abs(q) / n, boundary = (R + 1.151) / 2.785;
    return { hydropathy: H, charge: R, boundary, disordered: H < boundary, n };
  }
  function disorder(seq, opts) {
    const o = Object.assign({ window: 41 }, opts || {});
    const s = clean(seq), w = o.window;
    if (!Number.isInteger(w) || w < 9 || w > 301) throw new Error('The window is a whole number of residues from 9 to 301.');
    const flagged = [];
    for (let i = 0; i + w <= s.length; i++) { const r = chargeHydropathy(s.slice(i, i + w)); if (r.disordered) flagged.push({ from: i, to: i + w }); }
    return { label: LABEL, method: 'Charge-hydropathy rule: a stretch is on the unfolded side when its mean rescaled hydropathy is below (|mean net charge| + 1.151) / 2.785 (Uversky, Gillespie and Fink 2000). A crude composition test, not a map of disorder.', params: { window: w, constants: [1.151, 2.785], constantsChecked: '2026-11-18, against a review that quotes the original line; the original paper was not read', status: 'UNVERIFIED' }, whole: chargeHydropathy(s), regions: merge(flagged, 0) };
  }

  // Consensus patterns: each position is a string of allowed residues, or '.' for any, or '^X' for any except those residues.
  const CATALOGUE = [
    { id: 'n-glyc', name: 'N-glycosylation site (PROSITE PS00001)', pattern: ['N', '^P', 'ST', '^P'], site: 0, span: 4, source: 'N-{P}-[ST]-{P}: PROSITE PS00001 ASN_GLYCOSYLATION (the Asn-X-Ser/Thr sequon of Gavel Y, von Heijne G (1990) Protein Eng 3:433-442, with PROSITE\'s extra not-Pro final position)', status: 'verified', checkedOn: '2026-11-21', checkedHow: 'compared with PROSITE PS00001 (ASN_GLYCOSYLATION), pattern N-{P}-[ST]-{P} (Swiss Institute of Bioinformatics PROSITE database, entry page for PS00001, read 2026-11-21): equal; the earlier pattern lacked the last not-Pro position' },
    { id: 'ck2', name: 'Casein kinase 2 consensus', pattern: ['ST', '.', '.', 'DE'], site: 0, span: 4, source: 'S/T-x-x-D/E: Pinna LA (1990) Biochim Biophys Acta 1054:267-284', status: 'verified', checkedOn: '2026-11-18', checkedHow: 'compared with PROSITE PS00006 (CK2_PHOSPHO_SITE), pattern [ST]-x(2)-[DE] (Swiss Institute of Bioinformatics PROSITE database, entry page for PS00006, read 2026-11-18): equal' },
    { id: 'pka', name: 'Cyclic-AMP-dependent kinase consensus', pattern: ['RK', 'RK', '.', 'ST'], site: 3, span: 4, source: 'R/K-R/K-x-S/T: Kemp BE, Pearson RB (1990) Trends Biochem Sci 15:342-346', status: 'verified', checkedOn: '2026-11-18', checkedHow: 'compared with PROSITE PS00004 (CAMP_PHOSPHO_SITE), pattern [RK](2)-x-[ST] (Swiss Institute of Bioinformatics PROSITE database, entry page for PS00004, read 2026-11-18): equal' },
    { id: '14-3-3', name: '14-3-3 binding (mode 1) consensus', pattern: ['R', 'S', '.', 'S', '.', 'P'], site: 3, span: 6, source: 'R-S-x-S-x-P (mode 1; the second S is the phosphoserine): Yaffe MB et al. (1997) Cell 91:961-971', status: 'verified', checkedOn: '2026-11-21', checkedHow: 'compared with the abstract of Yaffe et al. 1997 Cell 91:961-971 (Europe PMC record of PMID 9428519, read 2026-11-21), which names the motif RSXpSXP (pS = phosphoserine); equal. The ELM class LIG_14-3-3_CanoR_1 could not be read (elm.eu.org refused the connection), so the broader ELM regex is not compared' },
    { id: 'sumo', name: 'SUMO attachment consensus', pattern: ['VILMF', 'K', '.', 'E'], site: 1, span: 4, source: 'hydrophobic-K-x-E: Rodriguez MS, Dargemont C, Hay RT (2001) J Biol Chem 276:12654-12659', status: 'verified', checkedOn: '2026-11-21', checkedHow: 'full paper read (the copy the owner supplied). Lys and Glu are the key residues; Glu to Asp still works but conjugates poorly (not matched here); X can be any residue (Ala, Lys, Ile, Ser changed freely, Asp slightly worse). For the large hydrophobic residue, changing Leu to Ile or Val raised conjugation, Phe or Met left it unchanged, and Ala, Pro or Trp lowered it substantially, so the set is V, I, L, M, F. That set was tested in one substrate (the RanGAP1 sequence). Most such motifs are not modified in cells: the paper also needs nuclear targeting', note: '' },
    { id: 'n-myr', name: 'N-myristoylation site (PROSITE PS00008)', pattern: ['G', '^EDRKHPFYW', '.', '.', 'STAGCN', '^P'], site: 0, span: 6, source: 'G-{EDRKHPFYW}-x(2)-[STAGCN]-{P}: PROSITE PS00008 MYRISTYL (background: Towler DA, Gordon JI, Adams SP, Glaser L (1988) Annu Rev Biochem 57:69-99)', status: 'verified', checkedOn: '2026-11-21', checkedHow: 'compared with PROSITE PS00008 (MYRISTYL), pattern G-{EDRKHPFYW}-x(2)-[STAGCN]-{P} (Swiss Institute of Bioinformatics PROSITE database, entry page for PS00008, read 2026-11-21): equal; the earlier entry tested only Gly after Met at the start. Like PROSITE, the pattern is looked for anywhere in the chain, so most matches are not myristoylated (the Gly must be at the N-terminus after Met removal)' }
  ];
  const fits = (/** @type {string} */ token, /** @type {string} */ ch) => (token === '.' ? true : token[0] === '^' ? !token.slice(1).includes(ch) : token.includes(ch));

  function modifications(seq) {
    const s = clean(seq), motifs = [];
    for (const m of CATALOGUE) {
      const L = m.pattern.length;
      for (let i = 0; i + L <= s.length; i++) {
        if (m.anchor === 'start' && i !== 0) break;
        let ok = true;
        for (let k = 0; k < L && ok; k++) ok = fits(m.pattern[k], s[i + k]);
        if (ok) motifs.push({ id: m.id, name: m.name, from: i, to: i + m.span, site: i + m.site, match: s.slice(i, i + m.span), note: 'The residues fit the consensus; that does not show the site is modified.', status: m.status });
      }
    }
    motifs.sort((a, b) => a.from - b.from || (a.id < b.id ? -1 : 1));
    return { label: LABEL, method: 'Matches of published consensus residue patterns only.', motifs, catalogue: CATALOGUE.map(m => ({ id: m.id, name: m.name, source: m.source, status: m.status, checkedOn: m.checkedOn || null, note: m.note || m.checkedHow || '' })) };
  }

  return { LABEL, lowComplexity, coiledCoil, disorder, modifications, CATALOGUE };
});
