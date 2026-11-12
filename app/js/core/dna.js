// Sequence basics: cleaning, complements, translation, ranges on linear and circular sequences.
//
// Coordinates used everywhere in CloneBio:
//   a position is a 0-based index into the sequence string;
//   a range { from, to } is half-open (from included, to excluded), so { from: 0, to: 3 } is the first
//   three bases and from === to is an empty range (a caret between two bases).
//   On a circular sequence from > to means the range runs over the origin.
// Screens show 1-based, inclusive numbers; convert only at the screen edge.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).dna = api;
})(typeof self !== 'undefined' ? self : this, function () {
  // IUPAC nucleotide codes and what each stands for.
  const IUPAC = { A: 'A', C: 'C', G: 'G', T: 'T', R: 'AG', Y: 'CT', S: 'CG', W: 'AT', K: 'GT', M: 'AC', B: 'CGT', D: 'AGT', H: 'ACT', V: 'ACG', N: 'ACGT' };
  const COMPLEMENT = { A: 'T', C: 'G', G: 'C', T: 'A', R: 'Y', Y: 'R', S: 'S', W: 'W', K: 'M', M: 'K', B: 'V', D: 'H', H: 'D', V: 'B', N: 'N' };

  // Standard genetic code, codons ordered T, C, A, G.
  const CODE = 'FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG';
  const CODON = {};
  { let n = 0; for (const a of 'TCAG') for (const b of 'TCAG') for (const c of 'TCAG') CODON[a + b + c] = CODE[n++]; }
  const AA3 = { A: 'Ala', R: 'Arg', N: 'Asn', D: 'Asp', C: 'Cys', Q: 'Gln', E: 'Glu', G: 'Gly', H: 'His', I: 'Ile', L: 'Leu', K: 'Lys', M: 'Met', F: 'Phe', P: 'Pro', S: 'Ser', T: 'Thr', W: 'Trp', Y: 'Tyr', V: 'Val', '*': 'Stop', X: 'Xaa' };

  // Turns pasted or file text into a clean DNA string. Spaces, digits and line breaks are dropped.
  // Letters that are not IUPAC codes become N and are counted, so callers can warn instead of hiding it.
  // With no options this keeps its old behaviour (letters only, U is not a code so becomes N). With options, for file input:
  //   gaps: 'n' turns - and . into N (positions stay), 'drop' removes them; both are counted in `gaps`;
  //   rna: true reads U as T, and reports `rna` (U seen, no T) or `mixedUT` (both seen).
  function cleanDna(text, opts) {
    const s = String(text == null ? '' : text);
    if (!opts) {
      let invalid = 0;
      const letters = s.replace(/[^A-Za-z]/g, '').toUpperCase();
      const seq = letters.replace(/[^ACGTRYSWKMBDHVN]/g, () => { invalid++; return 'N'; });
      return { seq, invalid };
    }
    const out = [];
    let invalid = 0, gaps = 0, sawT = false, sawU = false;
    for (let i = 0; i < s.length; i++) {
      let ch = s[i];
      if (ch === '-' || ch === '.') { gaps++; if (opts.gaps === 'n') out.push('N'); continue; }
      if (!/[A-Za-z]/.test(ch)) continue;
      ch = ch.toUpperCase();
      if (opts.rna && ch === 'U') { sawU = true; ch = 'T'; } else if (ch === 'T') sawT = true;
      if (!'ACGTRYSWKMBDHVN'.includes(ch)) { invalid++; ch = 'N'; }
      out.push(ch);
    }
    return { seq: out.join(''), invalid, gaps, rna: sawU && !sawT, mixedUT: sawU && sawT };
  }

  function cleanProtein(text) {
    return String(text == null ? '' : text).replace(/[^A-Za-z*]/g, '').toUpperCase();
  }

  function complement(seq) {
    let out = '';
    for (let i = 0; i < seq.length; i++) out += COMPLEMENT[seq[i]] || 'N';
    return out;
  }

  function reverseComplement(seq) {
    let out = '';
    for (let i = seq.length - 1; i >= 0; i--) out += COMPLEMENT[seq[i]] || 'N';
    return out;
  }

  // Does base `b` (a letter from the sequence) satisfy IUPAC code `code`?
  function matchesCode(b, code) {
    if (b === code) return true;
    const set = IUPAC[code], have = IUPAC[b];
    if (!set || !have) return false;
    for (let i = 0; i < have.length; i++) if (set.indexOf(have[i]) < 0) return false;
    return true;
  }

  // Translates from `frame` (0, 1 or 2). Codons with ambiguity codes give X unless every reading agrees.
  function translate(seq, frame) {
    let out = '';
    for (let i = (frame || 0); i + 3 <= seq.length; i += 3) out += codonToAa(seq.slice(i, i + 3));
    return out;
  }

  function codonToAa(codon) {
    const aa = CODON[codon];
    if (aa) return aa;
    const options = codon.split('').map(c => IUPAC[c]);
    if (options.some(o => !o)) return 'X';
    let found = null;
    for (const a of options[0]) for (const b of options[1]) for (const c of options[2]) {
      const t = CODON[a + b + c];
      if (found === null) found = t; else if (found !== t) return 'X';
    }
    return found || 'X';
  }

  function gcFraction(seq) {
    let gc = 0, n = 0;
    for (let i = 0; i < seq.length; i++) {
      const c = seq[i];
      if (c === 'G' || c === 'C' || c === 'S') { gc++; n++; } else if (c === 'A' || c === 'T' || c === 'W') n++;
    }
    return n ? gc / n : 0;
  }

  // ── ranges ───────────────────────────────────────────────
  const wraps = r => r.from > r.to;
  function rangeLength(r, n) { return wraps(r) ? n - r.from + r.to : r.to - r.from; }
  function sliceRange(seq, r) { return wraps(r) ? seq.slice(r.from) + seq.slice(0, r.to) : seq.slice(r.from, r.to); }
  function contains(r, pos, n) { return wraps(r) ? pos >= r.from || pos < r.to : pos >= r.from && pos < r.to; }
  // Position `p` moved onto the sequence: wrapped when circular, clamped when linear.
  function norm(p, n, circular) { return circular ? ((p % n) + n) % n : Math.max(0, Math.min(n, p)); }

  return {
    IUPAC, COMPLEMENT, CODON, AA3, cleanDna, cleanProtein, complement, reverseComplement, matchesCode, translate, codonToAa,
    gcFraction, wraps, rangeLength, sliceRange, contains, norm
  };
});
