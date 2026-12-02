// @ts-check
// Primer specificity against sequences the person supplies (Wave 3 slice D, C5): where else a primer could bind, how well, and what products a pair could
// make. NOT genome-wide: it looks only in the sequences it is given, and a primer with no other site here may still have many elsewhere.
//
//   const S = CloneBio.primerspec;
//   S.buildIndex(targets, { k })        -> { k, targets: [{ name, length, circular, table: Map<number, number[]> }], bases }     targets [{ name, seq, circular }]
//   S.check(primers, targets, opts)     primers [{ name, seq, tail }] -> { primers: [{ name, seq, bound, sites, perfect, near, verdict }], products, scope, limits, notes } | { error }
//   S.mismatchWeight(d)                 the penalty of a mismatch d bases from the 3' end (d = 1 is the last base)
//   S.LIMITS                            every setting, each marked UNVERIFIED: the program's own setting, no source exists
//
// Method. The target is indexed by every k-mer (default k = 8, packed two bits a base). A primer is looked up by its last k bases (its 3' end, where a
// polymerase starts) on both strands: a site is a place where those k bases match exactly. The rest of the primer is then compared base by base. Each
// mismatch costs a weight that is largest at the 3' end and falls to 1 ten bases in: weight(d) = 1 + 3 * (W - d + 1) / W for d <= W = 10, else 1. The
// sum is the site's score; a lower score means a tighter, more likely binding site. A site is kept when its score is at most LIMITS.maxScore. Because the
// seed is exact, a site with a mismatch in its last k bases is never found: such primers are poor at starting extension, a general observation, but the
// cut-off is a setting, not a measured result. Insertions and deletions are not searched. No melting temperature is calculated for imperfect sites.
// Products: a forward-type site (the primer matches the top strand) and a reverse-type site (the primer matches the bottom strand) on the same target
// that face each other within LIMITS.maxProduct bases. The weights, the seed length and every limit are the program's own settings (status UNVERIFIED, no source exists),
// written down so they can be read and changed; nothing here is a published scoring scheme, and the result says so. Checked 2026-11-18 against the manual of a widely used primer-design program (read; not named in app files by project rule): its
// check for other binding sites in the template is off by default and uses a different scoring system, and its default product size range is 100-300 bases, so none of
// its defaults matches maxProduct (5000) or any other limit here.
// Read 2026-11-21: Ye et al. 2012 (BMC Bioinformatics 13:134, PMC3412702, Background and Results). It supports the direction only: mismatches near the 3' end matter much more than near the 5' end, and a two-base mismatch at the 3' end generally prevents amplification; its tool's default is at least two mismatches in the last five bases. It gives no weights and no seed length, so the numbers here stay the program's own settings.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).primerspec = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ dna) {
  'use strict';
  /** @type {any} */
  const S = {};
  const U = (/** @type {number} */ value, /** @type {string} */ note) => ({ value, status: 'UNVERIFIED', source: null, note: note + ' The program\'s own setting, not taken from any published source.' });
  S.LIMITS = {
    seed: U(8, 'Bases at the 3\' end that must match exactly for a site to be found.'),
    window: U(10, 'W: mismatches within this many bases of the 3\' end are weighted more.'),
    maxScore: U(8, 'Sites with a weighted score above this are not reported.'),
    maxProduct: U(5000, 'Longest product reported, in bases.'),
    maxBases: U(5000000, 'Most bases of target sequence accepted in one check; larger input is refused so that nobody mistakes this for a genome search.'),
    maxSites: U(200, 'Most sites kept for one primer.')
  };
  S.SCOPE_TEXT = 'This looks only in the sequences you gave. It is not a genome-wide check: a primer that has no other site here can still bind many places in a genome. The scoring and every limit are the program\'s own setting, not taken from any published source; this is not a published or measured model.';
  S.mismatchWeight = function (/** @type {number} */ d) { const W = S.LIMITS.window.value; return d <= W ? 1 + 3 * (W - d + 1) / W : 1; };
  const CODE = { A: 0, C: 1, G: 2, T: 3 };
  const clean = (/** @type {any} */ s) => String(s || '').toUpperCase().replace(/\s+/g, '');

  /** @returns {any} */
  S.buildIndex = function (/** @type {any[]} */ targets, /** @type {any} */ opts) {
    const k = (opts && opts.k) || S.LIMITS.seed.value;
    if (!(k >= 4 && k <= 12)) throw new Error('The seed length is 4 to 12.');
    let bases = 0; const out = [];
    const mask = Math.pow(4, k);
    for (const t of targets) {
      const seq = clean(t.seq), n = seq.length; bases += n;
      /** @type {Map<number, number[]>} */ const table = new Map();
      const text = t.circular ? seq + seq.slice(0, k - 1) : seq;
      let h = 0, valid = 0;
      for (let i = 0; i < text.length; i++) {
        const c = CODE[/** @type {'A'|'C'|'G'|'T'} */ (text[i])];
        if (c === undefined) { valid = 0; h = 0; continue; }
        h = (h * 4 + c) % mask; valid++;
        if (valid >= k) { const start = i - k + 1; if (start < n) { const l = table.get(h); if (l) l.push(start); else table.set(h, [start]); } }
      }
      out.push({ name: t.name, length: n, circular: !!t.circular, seq, table });
    }
    return { k, targets: out, bases };
  };
  const hashOf = (/** @type {string} */ kmer) => { let h = 0; for (const ch of kmer) { const c = CODE[/** @type {'A'|'C'|'G'|'T'} */ (ch)]; if (c === undefined) return -1; h = h * 4 + c; } return h; };

  /** @returns {any} */
  S.check = function (/** @type {any[]} */ primers, /** @type {any[]} */ targets, /** @type {any} */ opts) {
    opts = opts || {};
    const L = S.LIMITS, maxScore = opts.maxScore === undefined ? L.maxScore.value : opts.maxScore, maxProduct = opts.maxProduct === undefined ? L.maxProduct.value : opts.maxProduct;
    const total = (targets || []).reduce((a, t) => a + clean(t.seq).length, 0);
    if (!targets || !targets.length || total === 0) return { error: 'Give at least one target sequence to look in.' };
    if (total > L.maxBases.value) return { error: 'The target sequences hold ' + total + ' bases; this check accepts at most ' + L.maxBases.value + ' (it is not a genome-wide search).' };
    const k = opts.k || L.seed.value, index = S.buildIndex(targets, { k });
    const notes = [S.SCOPE_TEXT], res = [];
    for (const pr of primers || []) {
      const full = clean(pr.seq), tail = Math.max(0, pr.tail || 0), seq = full.slice(tail), name = pr.name || 'primer';
      if (!/^[ACGT]+$/.test(seq)) { res.push({ name, seq: full, error: 'A primer must be A, C, G and T only (found other letters).', sites: [] }); continue; }
      if (seq.length < k + 2) { res.push({ name, seq: full, error: 'The annealing part is ' + seq.length + ' bases; at least ' + (k + 2) + ' are needed to search.', sites: [] }); continue; }
      const sites = [], Lp = seq.length, seed3 = seq.slice(Lp - k), seedRc = dna.reverseComplement(seed3), rcSeq = dna.reverseComplement(seq);
      const hf = hashOf(seed3), hr = hashOf(seedRc);
      for (const t of index.targets) {
        const text = t.circular ? t.seq + t.seq.slice(0, Lp) : t.seq, n = t.length;
        const scan = (/** @type {number[]|undefined} */ starts, /** @type {boolean} */ forward) => {
          for (const st of starts || []) {
            // forward: the primer equals top[from .. from+Lp), its seed at the right end; reverse: rc(primer) equals top[from .. from+Lp), its seed at the left end
            let from = forward ? st + k - Lp : st;
            if (from < 0 && t.circular) from += n;
            if (from < 0 || from + Lp > text.length) continue;
            const win = text.slice(from, from + Lp), ref = forward ? seq : rcSeq;
            const bad = [];
            for (let i = 0; i < Lp; i++) if (win[i] !== ref[i]) bad.push(forward ? Lp - i : i + 1);   // d: distance from the 3' end (1 = last base)
            const score = bad.reduce((a, d) => a + S.mismatchWeight(d), 0);
            if (score > maxScore) continue;
            let exact3 = 0; for (let d = 1; d <= Lp; d++) { if (bad.includes(d)) break; exact3++; }
            sites.push({ target: t.name, strand: forward ? 1 : -1, from: from % n, to: (from % n) + Lp, mismatches: bad.length, mismatchFrom3: bad.slice().sort((a, b) => a - b), score, exact3, perfect: bad.length === 0, text: win, wraps: from % n + Lp > n });
          }
        };
        if (hf >= 0) scan(t.table.get(hf), true);
        if (hr >= 0) scan(t.table.get(hr), false);
      }
      sites.sort((a, b) => a.score - b.score || (a.target < b.target ? -1 : a.target > b.target ? 1 : a.from - b.from));
      const kept = sites.slice(0, L.maxSites.value), perfect = kept.filter(s => s.perfect), near = kept.filter(s => !s.perfect);
      const verdict = perfect.length === 0 ? 'No perfect site in the sequences given' + (near.length ? '; ' + near.length + ' imperfect site(s) found' : '') + '.' : perfect.length === 1 ? 'One perfect site' + (near.length ? ' and ' + near.length + ' imperfect site(s)' : ' and no other site') + ' in the sequences given.' : perfect.length + ' perfect sites in the sequences given: the primer is not specific to one place here.';
      res.push({ name, seq: full, tail, annealing: seq, sites: kept, perfect: perfect.length, near: near.length, capped: sites.length > kept.length, verdict });
    }
    // products from a forward-type site and a reverse-type site that face each other
    const products = [];
    for (const a of res) for (const f of a.sites || []) {
      if (f.strand !== 1) continue;
      for (const b of res) for (const r of b.sites || []) {
        if (r.strand !== -1 || r.target !== f.target) continue;
        const t = index.targets.find((/** @type {any} */ x) => x.name === f.target), n = t.length;
        let size = r.to - f.from; if (t.circular && size <= 0) size += n;
        if (size < 1 || size > maxProduct || (!t.circular && r.to <= f.from)) continue;
        products.push({ target: f.target, from: f.from, to: r.to, size, fwd: a.name, rev: b.name, score: f.score + r.score, intended: f.perfect && r.perfect });
      }
    }
    products.sort((a, b) => a.score - b.score || a.size - b.size);
    return { primers: res, products: products.slice(0, 200), scope: { targets: targets.length, bases: total, k, genomeWide: false }, limits: S.LIMITS, notes };
  };
  return S;
});
