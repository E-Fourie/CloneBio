// @ts-check
// Restriction enzymes: finding sites, working out where each strand is cut, and digesting.
//
// An enzyme is { name, site, top, bottom, suppliers } as in data/enzymes.js: `site` is the IUPAC
// recognition sequence, and `top` / `bottom` are the numbers of bases, counted from the start of the site
// along the top strand, after which the top and bottom strands are cut.
//   EcoRI GAATTC 1/5  → G^AATTC, a 4 base 5' overhang
//   PstI  CTGCAG 5/1  → CTGCA^G, a 4 base 3' overhang
//   BsaI  GGTCTC 7/11 → cuts downstream of the site, leaving a 4 base 5' overhang
// A found site reports where each strand is cut as a boundary position (a cut between base i-1 and i).
(/** @param {{ CloneBio?: any, CloneBioData?: any }} root @param {Function} factory */ function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const data = (typeof module === 'object' && module.exports) ? require('../data/enzymes.js') : root.CloneBioData.enzymes;
  const api = factory(dna, data);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).enzymes = api;
})(typeof self !== 'undefined' ? self : this, function (dna, data) {
  const catalog = data.enzymes.map(e => ({ name: e[0], site: e[1], top: e[2], bottom: e[3], suppliers: e[4] }));
  const byName = Object.fromEntries(catalog.map(e => [e.name, e]));

  // Enzymes that recognise the same site and cut it the same way (isoschizomers, such as EcoRI and its
  // many relatives) are grouped. One representative is shown by default: NEB's, when it sells one, then
  // the shortest name. `others` names the rest of its group.
  const prototypes = (() => {
    const groups = new Map();
    for (const e of catalog) {
      const rc = dna.reverseComplement(e.site);
      // the same enzyme can be listed from either strand
      const key = e.site <= rc ? e.site + '|' + e.top + '|' + e.bottom : rc + '|' + (e.site.length - e.bottom) + '|' + (e.site.length - e.top);
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key).push(e);
    }
    const rank = e => (e.suppliers.includes('N') ? 0 : 1);
    return [...groups.values()].map(g => {
      const sorted = g.slice().sort((a, b) => rank(a) - rank(b) || a.name.length - b.name.length || a.name.localeCompare(b.name));
      return Object.assign({}, sorted[0], { others: sorted.slice(1).map(e => e.name) });
    });
  })();
  const protoNames = new Set(prototypes.map(e => e.name));

  // Enzymes that cut only DNA that is already methylated (or hydroxymethylated). They do not cut ordinary
  // unmethylated DNA such as a PCR product, so they are left out of the default lists.
  const MOD_DEPENDENT = new Set(['DpnI', 'MspJI', 'FspEI', 'LpnPI', 'AspBHI', 'RlaI', 'SgeI', 'GlaI', 'BisI', 'BlsI', 'McrBC']);
  const isModDependent = name => MOD_DEPENDENT.has(name);

  const isPalindrome = site => dna.reverseComplement(site) === site;
  const overhangOf = e => e.bottom - e.top;   // > 0: 5' overhang, < 0: 3' overhang, 0: blunt
  const overhangKind = e => { const o = overhangOf(e); return o > 0 ? "5'" : o < 0 ? "3'" : 'blunt'; };

  function matchAt(seq, i, site, len) {
    for (let k = 0; k < len; k++) if (!dna.matchesCode(seq[(i + k) % seq.length], site[k])) return false;
    return true;
  }

  const CLASS = Object.fromEntries(Object.entries(dna.IUPAC).map(([k, v]) => [k, v.length === 1 ? v : '[' + v + ']']));
  const regexCache = new Map();
  const patternRegex = site => {
    let re = regexCache.get(site);
    if (!re) { re = new RegExp('(?=' + site.split('').map(c => CLASS[c]).join('') + ')', 'g'); regexCache.set(site, re); }
    return re;
  };

  // Start positions where `site` matches `seq`. Plain A, C, G, T sequences use a regular expression (fast);
  // a sequence with ambiguity codes is matched base by base, since an N in the sequence matches only a site
  // letter that allows every base.
  function matchStarts(seq, circular, site) {
    const n = seq.length, L = site.length, starts = [];
    if (n < L) return starts;
    if (/^[ACGT]+$/.test(seq)) {
      const text = circular ? seq + seq.slice(0, L - 1) : seq;
      const re = patternRegex(site);
      re.lastIndex = 0;
      let m;
      while ((m = re.exec(text))) { if (m.index < n) starts.push(m.index); re.lastIndex = m.index + 1; }
    } else {
      const last = circular ? n : n - L + 1;
      for (let i = 0; i < last; i++) if (matchAt(seq, i, site, L)) starts.push(i);
    }
    return starts;
  }

  // Every site of `enzyme` in `seq`. A site needs its whole recognition sequence on the molecule; on a
  // linear molecule it must also cut inside it. Sites over the origin are found on a circular one.
  function findSites(seq, circular, enzyme) {
    const n = seq.length, L = enzyme.site.length, out = [];
    if (n < L) return out;
    const rcSite = dna.reverseComplement(enzyme.site);
    const fwdStarts = matchStarts(seq, circular, enzyme.site);
    const fwdSet = new Set(fwdStarts);
    for (const i of fwdStarts) add(i, 1, i + enzyme.top, i + enzyme.bottom);
    // On the bottom strand the enzyme reads the other way, so its cuts mirror across the site. A
    // symmetric site (GAATTC) matches both ways with the same cuts; report that once.
    const symmetricSite = enzyme.top + enzyme.bottom === L;
    for (const i of matchStarts(seq, circular, rcSite)) {
      if (symmetricSite && fwdSet.has(i)) continue;
      add(i, -1, i + L - enzyme.bottom, i + L - enzyme.top);
    }
    out.sort((a, b) => a.from - b.from || b.strand - a.strand);
    return out;

    function add(start, strand, cutTop, cutBottom) {
      if (!circular && (cutTop < 0 || cutTop > n || cutBottom < 0 || cutBottom > n)) return;
      out.push({
        enzyme: enzyme.name, from: start, to: start + L > n ? start + L - n : start + L, strand,
        cutTop: dna.norm(cutTop, n, circular), cutBottom: dna.norm(cutBottom, n, circular)
      });
    }
  }

  // Sites for a list of enzymes, each as { enzyme, sites[] }.
  function scan(seq, circular, enzymes) {
    return enzymes.map(e => ({ enzyme: e, sites: findSites(seq, circular, e) }));
  }

  // The unpaired bases an enzyme leaves at a cut, as read on the top strand.
  function overhangSequence(seq, site) {
    // worked out round the ring, so a cut pair that straddles the origin (one just before the end, one just after the start) still reads right
    const n = seq.length, half = n / 2;
    const delta = ((site.cutBottom - site.cutTop + half) % n + n) % n - half;
    const len = Math.abs(delta), a = (((delta < 0 ? site.cutTop + delta : site.cutTop) % n) + n) % n;
    return a + len <= n ? seq.slice(a, a + len) : seq.slice(a) + seq.slice(0, a + len - n);
  }

  // Cuts the molecule at every site of every enzyme given. Fragment length is counted between top strand cuts.
  // Returns fragments in order along the sequence: { from, to, length, leftCut, rightCut }. A circular
  // molecule cut once gives one linear fragment that starts and ends at that cut.
  function digest(seq, circular, enzymes) {
    const n = seq.length, cuts = [];
    for (const e of enzymes) for (const s of findSites(seq, circular, e)) cuts.push({ pos: s.cutTop, enzyme: e.name, site: s });
    cuts.sort((a, b) => a.pos - b.pos || a.enzyme.localeCompare(b.enzyme));
    // Two enzymes cutting at the same place make one cut.
    const unique = [];
    for (const c of cuts) {
      const prev = unique[unique.length - 1];
      if (prev && prev.pos === c.pos) prev.enzyme += '/' + c.enzyme; else unique.push({ pos: c.pos, enzyme: c.enzyme });
    }
    if (unique.length === 0) return [{ from: 0, to: n, length: n, leftCut: null, rightCut: null, uncut: true }];
    const frags = [];
    for (let i = 0; i < unique.length - 1; i++) {
      frags.push({ from: unique[i].pos, to: unique[i + 1].pos, length: unique[i + 1].pos - unique[i].pos, leftCut: unique[i].enzyme, rightCut: unique[i + 1].enzyme });
    }
    const first = unique[0], lastCut = unique[unique.length - 1];
    if (circular) {
      const length = n - lastCut.pos + first.pos;
      frags.push({ from: lastCut.pos, to: first.pos, length: unique.length === 1 ? n : length, leftCut: lastCut.enzyme, rightCut: first.enzyme });
    } else {
      if (first.pos > 0) frags.unshift({ from: 0, to: first.pos, length: first.pos, leftCut: null, rightCut: first.enzyme });
      if (lastCut.pos < n) frags.push({ from: lastCut.pos, to: n, length: n - lastCut.pos, leftCut: lastCut.enzyme, rightCut: null });
    }
    return frags.filter(f => f.length > 0);
  }

  // A cutter's class for the enzymes list: how many times it cuts.
  const cutCount = scanned => scanned.sites.length;

  function enzymesNamed(names) {
    return names.map(n => byName[n]).filter(Boolean);
  }

  // Type IIS: the enzyme cuts away from its recognition site (outside the site, on at least one strand), which is what lets Golden Gate
  // leave a chosen overhang that does not depend on the site itself.
  const isTypeIIS = e => !!e && (e.top < 0 || e.top > e.site.length || e.bottom < 0 || e.bottom > e.site.length);

  return { catalog, prototypes, protoNames, byName, isTypeIIS, isModDependent, suppliers: data.suppliers, rebaseVersion: data.rebaseVersion, isPalindrome, overhangOf, overhangKind, findSites, scan, overhangSequence, digest, cutCount, enzymesNamed };
});
