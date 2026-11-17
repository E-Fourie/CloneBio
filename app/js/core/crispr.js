// CRISPR guide finder: protospacers with a matching PAM on both strands, a transparent rule-based score, off-target counting in a sequence
// the person supplies, and the two oligos that clone a guide into a vector.
//
//   findGuides(seq, { pam, circular, region, u6 })       -> [{ id, strand, from, to, protospacer, pam, pamFrom, pamTo, cut, gc, score, reasons, flags, basis }]
//   offTargets(guide, pam, searchSeq, { maxMismatch, circular, seedLength, exclude, maxSites })
//                                                       -> { counts, sites, scope, notes }
//   cloningOligos(guide, { overhang, extraG, name, enzymes }) -> { top, bottom, topName, bottomName, notes, extraG }
//
// HONESTY (spec 02, section 5.3, 5.4):
//   - The score is NOT a published or measured model. It is a handful of plain rules (LIMITS), every deduction is listed in `reasons`,
//     and `basis` is 'heuristic'. Published on-target models rest on fitted coefficients that are not reproduced here.
//   - The off-target search looks only in the sequence it is given. It is not a genome-wide search, it does not search bulges, and a
//     count of zero means "none in what you gave me".
//   - The PAM table (app/js/data/crispr-data.js) is from memory and every entry is marked verified: false.
// Coordinates are 0-based and half-open on the top strand. A guide is written 5' to 3' as it would be ordered. Pure and deterministic.
(function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const data = (typeof module === 'object' && module.exports) ? require('../data/crispr-data.js') : root.CloneBioData.crispr;
  const api = factory(load('dna'), load('fold'), load('enzymes'), load('domesticate'), data);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).crispr = api;
})(typeof self !== 'undefined' ? self : this, function (dna, fold, enz, dom, data) {
  const rc = dna.reverseComplement;
  const PAMS = data.pams;
  const pamOf = p => (p && typeof p === 'object' ? p : PAMS.find(x => x.id === p));
  // rules of thumb for the heuristic score; the owner can change them (spec section 7, question 6)
  const LIMITS = { gcLow: 40, gcHigh: 70, gcWeight: 0.8, gcCap: 30, polyT: 4, polyTPenalty: 30, runLen: 5, gRun: 4, runPenalty: 10, seedLen: 8, seedGcLow: 25, seedGcHigh: 75, seedPenalty: 8, hairpinDg: -3.0, hairpinPenalty: 10 };
  const HEURISTIC_TEXT = 'A rule-based score from GC content, runs, the seed region and hairpins. It is a heuristic for ranking, not a prediction of cutting and not a published model.';
  const gcOf = s => (s.length ? 100 * (s.match(/[GC]/g) || []).length / s.length : 0);
  const pamMatches = (text, code) => { for (let i = 0; i < code.length; i++) if (!/^[ACGT]$/.test(text[i]) || !dna.matchesCode(text[i], code[i])) return false; return true; };

  function score(guide, spec) {
    const reasons = [], flags = [];
    let pen = 0;
    const gc = gcOf(guide);
    if (gc < LIMITS.gcLow) { const d = Math.min(LIMITS.gcCap, (LIMITS.gcLow - gc) * LIMITS.gcWeight); pen += d; reasons.push('GC is ' + gc.toFixed(0) + '%, under ' + LIMITS.gcLow + '% (' + (-d).toFixed(0) + ')'); }
    else if (gc > LIMITS.gcHigh) { const d = Math.min(LIMITS.gcCap, (gc - LIMITS.gcHigh) * LIMITS.gcWeight); pen += d; reasons.push('GC is ' + gc.toFixed(0) + '%, over ' + LIMITS.gcHigh + '% (' + (-d).toFixed(0) + ')'); }
    if (new RegExp('T{' + LIMITS.polyT + ',}').test(guide)) { pen += LIMITS.polyTPenalty; flags.push('poly-T'); reasons.push('a run of ' + LIMITS.polyT + ' or more T can end transcription from a U6 promoter (' + (-LIMITS.polyTPenalty) + ')'); }
    if (new RegExp('G{' + LIMITS.gRun + ',}').test(guide) || new RegExp('([ACT])\\1{' + (LIMITS.runLen - 1) + ',}').test(guide)) { pen += LIMITS.runPenalty; flags.push('run'); reasons.push('a run of ' + LIMITS.gRun + ' or more G, or ' + LIMITS.runLen + ' or more of another base (' + (-LIMITS.runPenalty) + ')'); }
    const seed = spec.side === 'before' ? guide.slice(0, LIMITS.seedLen) : guide.slice(guide.length - LIMITS.seedLen), sgc = gcOf(seed);
    if (sgc < LIMITS.seedGcLow || sgc > LIMITS.seedGcHigh) { pen += LIMITS.seedPenalty; reasons.push('the seed (' + LIMITS.seedLen + ' bases next to the PAM) has GC ' + sgc.toFixed(0) + '% (' + (-LIMITS.seedPenalty) + ')'); }
    const hp = fold.hairpin(guide);
    if (hp.dg <= LIMITS.hairpinDg) { pen += LIMITS.hairpinPenalty; flags.push('hairpin'); reasons.push('the guide can fold on itself (' + hp.dg.toFixed(1) + ' kcal/mol, limit ' + LIMITS.hairpinDg + ') (' + (-LIMITS.hairpinPenalty) + ')'); }
    return { score: Math.max(0, Math.round(100 - pen)), reasons, flags };
  }

  // every protospacer of `spec` on one strand of text `s` (positions in that text), circular reading when asked
  function scanStrand(s, spec, circular) {
    const n = s.length, G = spec.guideLength, P = spec.pam.length, out = [];
    const ext = circular ? s + s.slice(0, G + P - 1) : s;
    const last = circular ? n : n - G - P + 1;
    for (let j = 0; j < last; j++) {
      const guideAt = spec.side === 'before' ? j + P : j, pamAt = spec.side === 'before' ? j : j + G;
      const pamText = ext.slice(pamAt, pamAt + P), g = ext.slice(guideAt, guideAt + G);
      if (g.length < G || pamText.length < P || !/^[ACGT]+$/.test(g) || !pamMatches(pamText, spec.pam)) continue;
      out.push({ j, guideAt, pamAt, g, pamText });
    }
    return out;
  }

  function findGuides(seqIn, opts) {
    const o = Object.assign({ pam: 'spcas9', circular: false, region: null, max: 2000 }, opts || {});
    const spec = pamOf(o.pam);
    if (!spec) throw new Error('Unknown PAM: ' + o.pam);
    const s = String(seqIn).toUpperCase().replace(/U/g, 'T').replace(/\s+/g, '');
    const n = s.length, G = spec.guideLength, P = spec.pam.length, out = [];
    if (n < G + P) return out;
    const wrap = x => ((x % n) + n) % n;
    const inRegion = (a, b) => !o.region || (a < b && a >= o.region.from && b <= o.region.to);
    for (const strand of [1, -1]) {
      const text = strand === 1 ? s : rc(s);
      for (const h of scanStrand(text, spec, !!o.circular)) {
        // map to top-strand positions
        let from, to, pamFrom, pamTo, cut = null;
        if (strand === 1) { from = h.guideAt; to = h.guideAt + G; pamFrom = h.pamAt; pamTo = h.pamAt + P; }
        else { from = n - (h.guideAt + G); to = n - h.guideAt; pamFrom = n - (h.pamAt + P); pamTo = n - h.pamAt; }
        if (spec.cutOffset != null && spec.side === 'after') cut = strand === 1 ? h.guideAt + G - spec.cutOffset : n - (h.guideAt + G - spec.cutOffset);
        if (o.circular) { from = wrap(from); to = wrap(to); pamFrom = wrap(pamFrom); pamTo = wrap(pamTo); if (cut != null) cut = wrap(cut); }
        if (!inRegion(from, to)) continue;
        const sc = score(h.g, spec);
        out.push({ id: 'G' + (from + 1) + (strand === 1 ? '+' : '-'), strand, from, to, protospacer: h.g, pam: h.pamText, pamFrom, pamTo, cut, gc: gcOf(h.g), score: sc.score, reasons: sc.reasons, flags: sc.flags, nuclease: spec.nuclease, basis: 'heuristic', basisText: HEURISTIC_TEXT });
      }
    }
    out.sort((a, b) => b.score - a.score || a.from - b.from || b.strand - a.strand);
    return out.slice(0, o.max);
  }

  const SCOPE = 'Searched only the sequence you gave, not a genome. Substitutions only: no bulges were searched. A count of zero means none in what was searched.';
  function offTargets(guideIn, pamIn, searchIn, opts) {
    const o = Object.assign({ maxMismatch: 3, circular: false, seedLength: 12, exclude: null, maxSites: 200 }, opts || {});
    const spec = pamOf(pamIn);
    if (!spec) throw new Error('Unknown PAM: ' + pamIn);
    const g = String(guideIn).toUpperCase().replace(/U/g, 'T');
    const K = Math.max(0, Math.min(5, Math.floor(o.maxMismatch)));
    const notes = [SCOPE];
    if (g.length !== spec.guideLength) notes.push('The guide is ' + g.length + ' bases; this nuclease normally uses ' + spec.guideLength + '.');
    const s = String(searchIn).toUpperCase().replace(/\s+/g, ''), n = s.length, G = g.length, P = spec.pam.length;
    const counts = Array.from({ length: K + 1 }, () => 0), sites = [];
    if (n < G + P) return { counts, sites, total: 0, scope: SCOPE, notes: notes.concat('The sequence searched is shorter than a guide plus its PAM.') };
    let total = 0;
    for (const strand of [1, -1]) {
      const text = strand === 1 ? s : rc(s);
      const ext = o.circular ? text + text.slice(0, G + P - 1) : text;
      const last = o.circular ? n : n - G - P + 1;
      for (let j = 0; j < last; j++) {
        const guideAt = spec.side === 'before' ? j + P : j, pamAt = spec.side === 'before' ? j : j + G;
        if (!pamMatches(ext.slice(pamAt, pamAt + P), spec.pam)) continue;
        const t = ext.slice(guideAt, guideAt + G);
        if (t.length < G) continue;
        let mm = 0, pos = [];
        for (let k = 0; k < G && mm <= K; k++) if (t[k] !== g[k]) { mm++; pos.push(k); }
        if (mm > K) continue;
        let from = strand === 1 ? guideAt : n - (guideAt + G), to = from + G;
        if (o.circular) { from = ((from % n) + n) % n; to = ((to % n) + n) % n; }
        if (o.exclude && o.exclude.strand === strand && o.exclude.from === from && o.exclude.to === to) continue;
        const dist = k => (spec.side === 'before' ? k : G - 1 - k);
        const seedMismatches = pos.filter(k => dist(k) < o.seedLength).length;
        counts[mm]++; total++;
        if (sites.length < o.maxSites * 4) sites.push({ from, to, strand, mismatches: mm, positions: pos.map(k => k + 1), seedMismatches, site: t,pam: ext.slice(pamAt, pamAt + P) });
      }
    }
    sites.sort((a, b) => a.mismatches - b.mismatches || a.seedMismatches - b.seedMismatches || a.from - b.from);
    if (sites.length > o.maxSites) { notes.push('Only the first ' + o.maxSites + ' sites are listed; the counts cover all of them.'); sites.length = o.maxSites; }
    return { counts, sites, total, maxMismatch: K, seedLength: o.seedLength, scope: SCOPE, notes };
  }

  // Overhang options for cloning a guide as a pair of annealed oligos into a cut vector.
  const OVERHANGS = [
    { id: 'u6-cacc', label: 'CACC / AAAC with a 5′ G (U6-style vector)', top: 'CACC', bottom: 'AAAC', extraG: 'auto', note: 'The usual layout for a U6 promoter vector cut with a Type IIS enzyme: top oligo CACC + G + guide, bottom oligo AAAC + reverse complement of the guide + C. The G is added only when the guide does not start with one.' },
    { id: 'plain-cacc', label: 'CACC / AAAC, no extra G', top: 'CACC', bottom: 'AAAC', extraG: 'never', note: 'The same overhangs with the guide as it is.' },
    { id: 'custom', label: 'Your own overhangs', top: '', bottom: '', extraG: 'never', note: 'Give the 5′ overhang of each oligo (A, C, G, T). They must match the ends of your cut vector.' }
  ];
  function cloningOligos(guideIn, opts) {
    const o = Object.assign({ overhang: 'u6-cacc', extraG: null, name: 'guide', enzymes: ['BbsI', 'BsmBI'], top: null, bottom: null }, opts || {});
    const g = String(guideIn).toUpperCase().replace(/U/g, 'T').replace(/\s+/g, '');
    const notes = [];
    if (!/^[ACGT]{10,}$/.test(g)) throw new Error('The guide must be at least 10 bases of A, C, G and T.');
    const opt = OVERHANGS.find(x => x.id === o.overhang);
    if (!opt) throw new Error('Unknown overhang option: ' + o.overhang);
    const top5 = String(o.top != null ? o.top : opt.top).toUpperCase(), bot5 = String(o.bottom != null ? o.bottom : opt.bottom).toUpperCase();
    if (!/^[ACGT]{1,12}$/.test(top5) || !/^[ACGT]{1,12}$/.test(bot5)) throw new Error('Both overhangs must be 1 to 12 bases of A, C, G and T.');
    const mode = o.extraG || opt.extraG;
    const addG = mode === 'always' || (mode === 'auto' && g[0] !== 'G');
    const insert = (addG ? 'G' : '') + g;
    const top = top5 + insert, bottom = bot5 + rc(insert);
    if (addG) notes.push('A G was added at the 5′ end of the guide (the U6 promoter starts best with a G). That base is not part of the target match.');
    if (/T{4,}/.test(g)) notes.push('The guide contains four or more T in a row, which can end transcription from a U6 promoter.');
    const names = (o.enzymes || []).filter(nm => enz.byName[nm]);
    for (const x of dom.listSites(top5 + insert, false, names.map(nm => enz.byName[nm]))) notes.push('The guide makes a ' + x.enzyme + ' site, which would be cut when you clone it with that enzyme.');
    notes.push('Anneal the two oligos (order them 5′ to 3′ as shown; add phosphate to the 5′ ends if your vector protocol needs it) to make a duplex with a ' + top5 + ' overhang on the top strand and ' + bot5 + ' on the bottom strand.');
    return { top, bottom, topName: o.name + '_top', bottomName: o.name + '_bot', insert, extraG: addG, overhangs: { top: top5, bottom: bot5 }, notes };
  }

  return { PAMS, LIMITS, OVERHANGS, HEURISTIC_TEXT, pamOf, score, findGuides, offTargets, cloningOligos };
});
