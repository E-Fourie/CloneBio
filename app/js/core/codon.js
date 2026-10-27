// Codon usage: how well a coding sequence suits a host organism, and turning a protein into DNA for one.
//
//   const C = CloneBio.codon;
//   C.list()                                        -> [{ id, name, cds, codons }] the built-in host tables
//   C.cai(dna, 'e_coli')                            -> { cai, counted, skipped }   codon adaptation index (Sharp & Li 1987)
//   C.backTranslate(protein, { table, mode, seed, avoid, stop }) -> { dna, protein, cai, gc, remaining[], changed }
//   C.usage(dna)                                    -> per-codon counts of a coding sequence
//
// Modes for back-translation: 'most' uses the most frequent codon for every amino acid; 'weighted' picks codons at random
// in proportion to how often the host uses them, ignoring very rare ones (a fixed seed gives the same answer every time).
// `avoid` is a list of enzyme names whose sites must not appear; codons are swapped to remove them where that is possible.
// The tables are counts from GenBank coding sequences (Codon Usage Database), so they describe a typical gene, not one
// tuned for any particular expression level.
(function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const data = (typeof module === 'object' && module.exports) ? require('../data/codon-usage.js') : root.CloneBioData.codonTables;
  const api = factory(load('dna'), load('enzymes'), data);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).codon = api;
})(typeof self !== 'undefined' ? self : this, function (dna, enz, tables) {
  const BASES = 'TCAG';
  const AA_OF = {};
  for (const a of BASES) for (const b of BASES) for (const c of BASES) AA_OF[a + b + c] = dna.codonToAa(a + b + c);

  const cache = {};
  function table(id) {
    if (cache[id]) return cache[id];
    const t = tables.find(x => x.id === id);
    if (!t) throw new Error('Unknown organism: ' + id);
    const byAa = {}, fraction = {}, w = {};
    for (const cod of Object.keys(t.counts)) (byAa[AA_OF[cod]] = byAa[AA_OF[cod]] || []).push(cod);
    for (const aa of Object.keys(byAa)) {
      const list = byAa[aa].sort((x, y) => t.counts[y] - t.counts[x] || (x < y ? -1 : 1)), total = list.reduce((s, c) => s + t.counts[c], 0), max = t.counts[list[0]];
      for (const c of list) { fraction[c] = total ? t.counts[c] / total : 1 / list.length; w[c] = max ? t.counts[c] / max : 1; }
    }
    return (cache[id] = { id: t.id, name: t.name, counts: t.counts, byAa, fraction, w });
  }

  const list = () => tables.map(t => ({ id: t.id, name: t.name, cds: t.cds, codons: t.codons }));

  function codonsOf(seq) {
    const s = String(seq).toUpperCase().replace(/U/g, 'T').replace(/[^ACGTN]/g, '');
    const out = [];
    for (let i = 0; i + 3 <= s.length; i += 3) out.push(s.slice(i, i + 3));
    return out;
  }

  // Geometric mean of each codon's adaptiveness (its use relative to the host's favourite for that amino acid).
  // Methionine, tryptophan and stop codons have no choice, so they are not counted.
  function cai(seq, tableId) {
    const t = table(tableId);
    let sum = 0, n = 0, skipped = 0;
    for (const c of codonsOf(seq)) {
      const aa = AA_OF[c];
      if (!aa || aa === '*' || aa === 'M' || aa === 'W') { skipped++; continue; }
      if (!(c in t.w) || t.w[c] <= 0) { skipped++; continue; }
      sum += Math.log(t.w[c]); n++;
    }
    return { cai: n ? Math.exp(sum / n) : NaN, counted: n, skipped };
  }

  function usage(seq) {
    const counts = {};
    for (const c of codonsOf(seq)) if (c in AA_OF) counts[c] = (counts[c] || 0) + 1;
    return counts;
  }

  const gc = s => (s.length ? ([...s].filter(c => c === 'G' || c === 'C').length / s.length) * 100 : NaN);

  function rng(seed) {
    let a = (seed >>> 0) || 1;
    return () => { a += 0x6D2B79F5; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  }

  function backTranslate(protein, opts) {
    const o = Object.assign({ table: 'e_coli', mode: 'most', seed: 1, avoid: [], stop: true, minFraction: 0.1 }, opts || {});
    const t = table(o.table);
    const aas = String(protein).toUpperCase().replace(/[\s\d-]/g, '').replace(/\*$/, '');
    const bad = [...new Set([...aas].filter(a => !t.byAa[a] || a === '*'))];
    if (bad.length) throw new Error('These letters are not amino acids that can be turned into DNA: ' + bad.join(', '));
    if (!aas.length) throw new Error('There is no protein to translate.');
    const rand = rng(o.seed);
    const pick = aa => {
      const list = t.byAa[aa];
      if (o.mode !== 'weighted') return list[0];
      const ok = list.filter(c => t.fraction[c] >= o.minFraction), pool = ok.length ? ok : [list[0]], tot = pool.reduce((s, c) => s + t.fraction[c], 0);
      let r = rand() * tot;
      for (const c of pool) { r -= t.fraction[c]; if (r <= 0) return c; }
      return pool[pool.length - 1];
    };
    const codons = [...aas].map(pick);
    if (o.stop) codons.push(t.byAa['*'][0]);

    // Remove unwanted sites by swapping synonymous codons.
    const enzymes = enz.enzymesNamed(o.avoid || []);
    const hits = cs => { const s = cs.join(''); let n = 0; for (const e of enzymes) n += enz.findSites(s, false, e).length; return n; };
    const sitesIn = cs => { const s = cs.join(''), out = []; for (const e of enzymes) for (const x of enz.findSites(s, false, e)) out.push({ enzyme: e.name, from: x.from, to: x.to > x.from ? x.to : s.length }); return out; };
    let changed = 0;
    if (enzymes.length) {
      for (let pass = 0; pass < 20; pass++) {
        const found = sitesIn(codons);
        if (!found.length) break;
        let progress = false;
        for (const f of found) {
          const first = Math.floor(f.from / 3), last = Math.floor((f.to - 1) / 3);
          let best = null;
          const before = hits(codons);
          for (let i = first; i <= last && i < codons.length; i++) {
            const aa = AA_OF[codons[i]];
            if (aa === '*' && i === codons.length - 1 && !o.stop) continue;
            for (const alt of t.byAa[aa]) {
              if (alt === codons[i]) continue;
              const old = codons[i];
              codons[i] = alt;
              const n = hits(codons);
              codons[i] = old;
              if (n < before && (!best || n < best.n || (n === best.n && t.fraction[alt] > best.f))) best = { i, alt, n, f: t.fraction[alt] };
            }
          }
          if (best) { codons[best.i] = best.alt; changed++; progress = true; break; }   // sites have moved: look again
        }
        if (!progress) break;
      }
    }
    const out = codons.join('');
    return { dna: out, protein: aas, cai: cai(out, o.table).cai, gc: gc(out), remaining: sitesIn(codons), changed };
  }

  return { list, table, cai, usage, backTranslate, gc, AA_OF };
});
