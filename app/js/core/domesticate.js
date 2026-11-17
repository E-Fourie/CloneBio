// Domestication: silent codon changes that remove internal enzyme sites (for example Type IIS sites) from a coding sequence
// without changing the protein.
//
//   domesticate(seq, { enzymes, cds, frame, strand, host, circular })
//     -> { seq, changes: [{ position, codonIndex, aa, from, to, enzyme }], remaining: [{ enzyme, from, to, reason }], proteinSame, notes }
//
// Rules (spec docs/specs/wave2/02-cloning-crispr-synthesis.md, R-D1 to R-D6):
//   - only whole codons inside the coding range change, and only to synonymous codons (a stop stays a stop);
//   - a change is kept only if the site it was made for is gone and the total number of sites of the chosen enzymes fell, so a change
//     never makes a new site;
//   - one codon is tried first, then pairs of neighbouring codons; what cannot be done safely is listed with a reason;
//   - among safe changes: fewest changed bases, then the codon the host uses most (when `host` is given), then alphabetical order.
// Coordinates are 0-based and half-open on the top strand, as everywhere in CloneBio. The standard genetic code of dna.js is used.
(function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'), load('enzymes'), load('codon'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).domesticate = api;
})(typeof self !== 'undefined' ? self : this, function (dna, enz, codonMod) {
  const BASES = 'ACGT';
  const SYN = {};
  for (const a of BASES) for (const b of BASES) for (const c of BASES) { const cod = a + b + c, aa = dna.codonToAa(cod); (SYN[aa] = SYN[aa] || []).push(cod); }
  const NOTE = 'Only synonymous codons were used, so the protein is unchanged. A silent change can still affect expression (codon use, mRNA structure) or a regulatory element, and in a eukaryotic host a splice signal; check the result for your host.';

  const hamming = (a, b) => { let d = 0; for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) d++; return d; };

  // Recognition sites only: a site near the end of a linear sequence counts even when its cut falls outside, because the sequence will
  // be flanked by more DNA when it is used. Padding with N never matches a site letter, so it makes no false site.
  const PAD = 30;
  function listSites(seq, circular, enzymes) {
    const out = [], n = seq.length;
    const text = circular ? seq : 'N'.repeat(PAD) + seq + 'N'.repeat(PAD);
    for (const e of enzymes) {
      for (const s of enz.findSites(text, circular, e)) {
        const from = circular ? s.from : s.from - PAD;
        if (from < 0 || (!circular && from + e.site.length > n)) continue;
        out.push({ enzyme: e.name, from, strand: s.strand, length: e.site.length });
      }
    }
    out.sort((a, b) => a.from - b.from || (a.enzyme < b.enzyme ? -1 : a.enzyme > b.enzyme ? 1 : 0) || b.strand - a.strand);
    return out;
  }
  const keyOf = s => s.enzyme + ':' + s.from + ':' + s.strand;

  function domesticate(input, opts) {
    const o = Object.assign({ enzymes: [], frame: 0, strand: 1, host: null, circular: false }, opts || {});
    const original = String(input);
    const n = original.length;
    const enzymes = [];
    const notes = [NOTE];
    for (const name of o.enzymes) { const e = enz.byName[name]; if (e) { if (!enzymes.includes(e)) enzymes.push(e); } else notes.push(name + ' is not an enzyme in the list and was skipped.'); }
    if (!enzymes.length) return { seq: original, changes: [], remaining: [], proteinSame: true, notes: notes.concat('No enzyme was chosen.') };

    const cdsIn = o.cds || { from: o.frame || 0, to: n };
    let from = Math.max(0, cdsIn.from), to = Math.min(n, cdsIn.to);
    const rev = o.strand === -1;
    // a coding range on the bottom strand is worked on as the reverse complement of the whole sequence, then turned back
    let work = original.toUpperCase();
    if (rev) { work = dna.reverseComplement(work); const f = n - to, t = n - from; from = f; to = t; }
    const circular = !!o.circular;
    const table = o.host ? codonMod.table(o.host) : null;

    const startSites = listSites(work, circular, enzymes);
    const changes = [];
    const swaps = new Map();    // codon start -> new codon

    const codonAt = (s, i) => s.slice(i, i + 3);
    const inCds = i => i >= from && i + 3 <= to && (i - from) % 3 === 0;
    // codons of the coding range that overlap a site
    function codonsOver(site) {
      const set = new Set();
      for (let k = 0; k < site.length; k++) {
        const p = circular ? (site.from + k) % n : site.from + k;
        if (p >= n) continue;
        if (p < from || p >= to) continue;
        const i = from + Math.floor((p - from) / 3) * 3;
        if (i + 3 <= to) set.add(i);
      }
      return [...set].sort((a, b) => a - b);
    }
    const cost = (oldC, newC) => {
      const d = hamming(oldC, newC), use = table ? (table.fraction[newC] || 0) : 0;
      return [d, -use, newC];
    };
    const cmp = (a, b) => { for (let i = 0; i < a.length; i++) { if (a[i] < b[i]) return -1; if (a[i] > b[i]) return 1; } return 0; };
    const setAt = (s, i, c) => s.slice(0, i) + c + s.slice(i + 3);

    let current = work;
    const MAX_PASSES = 50;
    for (let pass = 0; pass < MAX_PASSES; pass++) {
      const sites = listSites(current, circular, enzymes);
      if (!sites.length) break;
      let changed = false;
      for (const site of sites) {
        // the list may be stale after an earlier change in this pass: skip a site that is already gone
        const now = listSites(current, circular, enzymes);
        if (!now.some(s => keyOf(s) === keyOf(site))) continue;
        const total = now.length;
        const over = codonsOver(site).filter(i => SYN[dna.codonToAa(codonAt(current, i))] && !/[^ACGT]/.test(codonAt(current, i)));
        let best = null;
        const consider = (edits) => {
          let s = current;
          for (const [i, c] of edits) s = setAt(s, i, c);
          const after = listSites(s, circular, enzymes);
          if (after.length >= total) return;
          if (after.some(x => keyOf(x) === keyOf(site))) return;
          // every site that is left was there before (nothing new)
          const before = new Set(now.map(keyOf));
          if (after.some(x => !before.has(keyOf(x)))) return;
          const c = edits.map(([i, nc]) => cost(codonAt(current, i), nc));
          const score = [c.reduce((t, x) => t + x[0], 0), c.reduce((t, x) => t + x[1], 0), edits.map(e => e[1]).join('')];
          const first = edits[0][0];
          if (!best || cmp(score, best.score) < 0 || (cmp(score, best.score) === 0 && first < best.edits[0][0])) best = { edits, score };
        };
        for (const i of over) {
          const cur = codonAt(current, i), aa = dna.codonToAa(cur);
          for (const alt of SYN[aa]) if (alt !== cur) consider([[i, alt]]);
        }
        if (!best) {
          for (let a = 0; a < over.length; a++) for (let b = a + 1; b < over.length; b++) {
            const ia = over[a], ib = over[b];
            const ca = codonAt(current, ia), cb = codonAt(current, ib);
            for (const x of SYN[dna.codonToAa(ca)]) { if (x === ca) continue; for (const y of SYN[dna.codonToAa(cb)]) { if (y === cb) continue; consider([[ia, x], [ib, y]]); } }
          }
        }
        if (best) {
          for (const [i, nc] of best.edits) {
            const old = codonAt(current, i);
            changes.push({ codonStart: i, codonIndex: (i - from) / 3, aa: dna.codonToAa(old), from: old, to: nc, enzyme: site.enzyme });
            current = setAt(current, i, nc);
            swaps.set(i, nc);
          }
          changed = true;
        }
      }
      if (!changed) break;
    }

    // what is left, with a reason
    const remaining = [];
    for (const site of listSites(current, circular, enzymes)) {
      const over = codonsOver(site);
      let reason;
      if (!over.length) reason = 'the site is outside the coding range, so no silent change can touch it';
      else if (over.every(i => (SYN[dna.codonToAa(codonAt(current, i))] || []).length < 2)) reason = 'the codons it covers have only one codon for their amino acid (such as Met or Trp)';
      else reason = 'every silent change in the codons it covers either keeps the site or makes another site of a chosen enzyme';
      const a = rev ? n - (site.from + site.length) : site.from;
      remaining.push({ enzyme: site.enzyme, from: a, to: a + site.length, reason });
    }

    // back to the input's own case and strand
    let result = current;
    if (rev) result = dna.reverseComplement(result);
    let outSeq = '';
    for (let i = 0; i < n; i++) outSeq += original[i] === original[i].toLowerCase() && original[i] !== original[i].toUpperCase() ? result[i].toLowerCase() : result[i];
    const mapped = changes.map(c => {
      const start = rev ? n - (c.codonStart + 3) : c.codonStart;
      return { position: start, codonIndex: c.codonIndex, aa: c.aa, from: rev ? dna.reverseComplement(c.from) : c.from, to: rev ? dna.reverseComplement(c.to) : c.to, enzyme: c.enzyme };
    });
    // one entry per codon: the first original codon and the last new one (a codon could be changed twice in separate passes)
    const byCodon = new Map();
    for (const c of mapped) { const p = byCodon.get(c.position); if (p) p.to = c.to; else byCodon.set(c.position, Object.assign({}, c)); }
    const final = [...byCodon.values()].sort((a, b) => a.position - b.position);

    if (startSites.length && !final.length && remaining.length) notes.push('No safe silent change was found for any site.');
    if (remaining.length) notes.push(remaining.length + ' site' + (remaining.length === 1 ? '' : 's') + ' could not be removed safely: ' + remaining.map(r => r.enzyme + ' at ' + (r.from + 1) + ' (' + r.reason + ')').join('; ') + '.');
    else if (startSites.length) notes.push('All ' + startSites.length + ' site' + (startSites.length === 1 ? '' : 's') + ' were removed with ' + final.length + ' codon change' + (final.length === 1 ? '' : 's') + '.');
    else notes.push('There was nothing to remove: none of the chosen enzymes cuts this sequence.');

    const proteinSame = (() => {
      const a = rev ? dna.reverseComplement(original.toUpperCase()) : original.toUpperCase(), b = rev ? dna.reverseComplement(outSeq.toUpperCase()) : outSeq.toUpperCase();
      return dna.translate(a.slice(from, to), 0) === dna.translate(b.slice(from, to), 0);
    })();
    return { seq: outSeq, changes: final, remaining, proteinSame, sitesBefore: startSites.length, notes };
  }

  return { domesticate, listSites, SYN };
});
