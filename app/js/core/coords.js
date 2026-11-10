// The one place where positions move between conventions. Inside CloneBio a range is { from, to }, 0-based and half open
// (from included, to excluded); from === to is a site between two bases (a boundary: base `from` lies to its left and
// base `from + 1` to its right), and on a circular sequence from > to runs over the origin. Files and screens count
// differently (1-based and inclusive, or 0-based inclusive), so every "+ 1" and "- 1" that changes convention lives here.
// Pure functions; they throw RangeError for input that does not make sense, so file readers can turn the error into a warning.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).coords = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const isInt = v => typeof v === 'number' && Number.isInteger(v);
  const need = (cond, msg) => { if (!cond) throw new RangeError(msg); };

  // 1-based inclusive pair <-> internal range (INSDC text, GFF3 columns 4-5, SAM POS and the screen all count this way).
  function fromOneBased(start, end) {
    need(isInt(start) && isInt(end), 'A 1-based inclusive range needs whole numbers.');
    need(start >= 1, 'A 1-based inclusive range starts at 1 or later (got ' + start + ').');
    need(end >= start, 'A 1-based inclusive range ends at or after its start (got ' + start + '..' + end + ').');
    return { from: start - 1, to: end };
  }
  function toOneBased(r) {
    need(isInt(r.from) && isInt(r.to), 'A range needs whole numbers.');
    need(r.from < r.to, 'A site or a range over the origin has no single 1-based inclusive pair.');
    return { start: r.from + 1, end: r.to };
  }
  // 0-based half open (BED, and BAM positions once the length is known).
  function fromZeroBasedHalfOpen(a, b) {
    need(isInt(a) && isInt(b) && a >= 0 && b >= a, 'A 0-based half-open range needs 0 <= start <= end (got ' + a + ', ' + b + ').');
    return { from: a, to: b };
  }
  const toZeroBasedHalfOpen = r => [r.from, r.to];
  // 0-based inclusive (the legacy primer binding sites).
  function fromZeroBasedInclusive(first, last) {
    need(isInt(first) && isInt(last) && first >= 0 && last >= first, 'A 0-based inclusive range needs 0 <= first <= last (got ' + first + ', ' + last + ').');
    return { from: first, to: last + 1 };
  }
  function toZeroBasedInclusive(r) {
    need(r.from < r.to, 'A site has no 0-based inclusive pair.');
    return [r.from, r.to - 1];
  }

  // Sites. `a^b` in INSDC text lies between base a and base b = a + 1; on a circular sequence n^1 is the origin (boundary 0).
  function siteFromCaret(a, b, n, circular) {
    need(isInt(a) && isInt(b), 'A site needs whole numbers.');
    if (b === a + 1 && a >= 1 && (n === undefined || a < n)) return { from: a, to: a, site: true };
    if (circular && n !== undefined && a === n && b === 1) return { from: 0, to: 0, site: true };
    throw new RangeError('A site ' + a + '^' + b + ' must lie between two neighbouring bases.');
  }
  function siteToCaret(boundary, n, circular) {
    if (boundary >= 1 && boundary <= n - 1) return { a: boundary, b: boundary + 1 };
    if ((boundary === 0 || boundary === n) && circular && n >= 1) return { a: n, b: 1 };
    return null;
  }
  // GFF3 has no zero-length feature; a site is written as one base at the boundary with an attribute that says it is a site.
  function siteToGff(boundary) { return boundary >= 1 ? { start: boundary, end: boundary } : { start: 1, end: 1 }; }
  function siteFromGff(start, end, attr) {
    if (attr === undefined || attr === null || attr === '') return null;
    const b = Number(attr);
    need(Number.isInteger(b) && b >= 0, 'The site attribute must be a whole number of 0 or more.');
    return b;
  }
  // VCF: an insertion is anchored on the base to its left (which is part of REF).
  function insertionToVcf(boundary) { return boundary >= 1 ? { pos: boundary, anchor: 'left' } : { pos: 1, anchor: 'right' }; }
  function insertionFromVcf(pos, anchor) { return anchor === 'right' ? pos - 1 : pos; }
  function vcfRefToRange(pos, refLength) { need(pos >= 1 && refLength >= 0, 'A VCF position starts at 1.'); return { from: pos - 1, to: pos - 1 + refLength }; }
  function samToRange(pos, refLength) { need(pos >= 1 && refLength >= 0, 'A SAM position starts at 1.'); return { from: pos - 1, to: pos - 1 + refLength }; }
  function bamToRange(pos, refLength) { need(pos >= 0 && refLength >= 0, 'A BAM position starts at 0.'); return { from: pos, to: pos + refLength }; }

  // Origin. A range over the origin gives its two pieces in the reading order of `strand` (minus: the piece at the start first).
  function splitAtOrigin(r, n, strand) {
    if (r.from <= r.to) return [{ from: r.from, to: r.to }];
    const hi = { from: r.from, to: n }, lo = { from: 0, to: r.to };
    return strand < 0 ? [lo, hi] : [hi, lo];
  }
  // Exactly [x..n] and [0..y] (either order) go back to one range over the origin; anything else is null.
  function joinAtOrigin(pieces, n) {
    if (!pieces || pieces.length !== 2) return null;
    const hi = pieces.find(p => p.to === n && p.from < n), lo = pieces.find(p => p.from === 0 && p.to > 0);
    if (!hi || !lo || hi === lo) return null;
    return { from: hi.from, to: lo.to };
  }
  // A range moved onto a sequence of length n: wrapped when circular, clamped when linear.
  function normalize(r, n, circular) {
    if (circular) {
      if (r.to - r.from >= n) return { from: 0, to: n };
      const m = p => ((p % n) + n) % n;
      const a = m(r.from);
      let b = m(r.to);
      if (b === 0 && r.to > r.from) b = n;
      return { from: a, to: b };
    }
    const c = p => Math.max(0, Math.min(n, p));
    return { from: c(r.from), to: c(r.to) };
  }
  function length(r, n) { return r.from > r.to ? n - r.from + r.to : r.to - r.from; }

  // Screen text, 1-based: "101..250", "2601..3000, 1..50" over the origin, "between 5 and 6" for a site.
  function toUiText(r, n) {
    if (r.from === r.to) return 'between ' + r.from + ' and ' + (r.from + 1);
    return r.from > r.to ? (r.from + 1) + '..' + n + ', 1..' + r.to : (r.from + 1) + '..' + r.to;
  }
  // From the two numbers a person types (1-based inclusive). b < a means over the origin, allowed only on a circular sequence;
  // a === b is one base, never a site.
  function fromUi(a, b, n, circular) {
    need(isInt(a) && isInt(b), 'Positions are whole numbers.');
    need(a >= 1 && b >= 1 && a <= n && b <= n, 'Positions run from 1 to ' + n + '.');
    if (b < a) { need(circular, 'Only a circular sequence has a range over the origin.'); return { from: a - 1, to: b }; }
    return { from: a - 1, to: b };
  }

  return {
    fromOneBased, toOneBased, fromInsdc: fromOneBased, toInsdc: toOneBased, fromGff: fromOneBased, toGff: toOneBased, fromSam: fromOneBased,
    fromZeroBasedHalfOpen, toZeroBasedHalfOpen, fromZeroBasedInclusive, toZeroBasedInclusive,
    siteFromCaret, siteToCaret, siteToGff, siteFromGff, insertionToVcf, insertionFromVcf, vcfRefToRange, samToRange, bamToRange,
    splitAtOrigin, joinAtOrigin, normalize, length, toUiText, fromUi
  };
});
