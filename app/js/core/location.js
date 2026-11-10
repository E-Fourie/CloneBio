// Feature locations: reading and writing the INSDC feature-table location syntax, and keeping the model they map to valid.
//
// A feature's locations are its parts in READING ORDER: the order of the INSDC text once the outer complement( ) is undone.
// join(a,b) is [a,b]; complement(join(a,b)) is [b,a], both minus strand; join(a,complement(b)) is [a,b] with strands + and -.
// NO MODULE MAY SORT A FEATURE'S PARTS BY POSITION OR MERGE THEM; that destroys what the file said (a minus-strand join read from
// its far end, a join over the origin, two touching parts). Code that needs the bases in position order sorts a copy.
//
// A part is { from, to, strand, ... } with positions as in dna.js (0-based, half open; from > to is one part over the origin on a
// circular record) and these optional fields:
//   site         true when from === to: a position between two bases, written n^n+1
//   openFrom     the text had < before the lower number; openTo: it had > before the upper number (top-strand sense, never swapped)
//   fromMax      the start is one of the bases from..fromMax (0-based, inclusive):  (5.9)..20  is from 4, fromMax 8
//   toMin        the end is one of the positions toMin..to:                          1..(5.9)  is to 9, toMin 5
//   pick         one base somewhere in from..to:                                     5.9
// A feature has `locOp` ('join' or 'order') and `remote`: the whole original text when some part is on another record, is a gap(),
// or could not be placed; the local parts are still in `locations` and the writer gives `remote` back verbatim until an edit
// changes a local part.
// The text scanner is hand written and linear; nothing here uses a regular expression on unbounded input.
(function (root, factory) {
  const coords = (typeof module === 'object' && module.exports) ? require('./coords.js') : root.CloneBio.coords;
  const api = factory(coords);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).location = api;
})(typeof self !== 'undefined' ? self : this, function (coords) {
  const LIMITS = { text: 256 * 1024, depth: 16, parts: 10000 };

  class Fail extends Error { constructor(code, message) { super(message); this.code = code; } }

  const isDigit = c => c >= 48 && c <= 57;
  const isLetter = c => (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 95;

  // Location text → { locOp, parts, remote, warnings }. `opts.n` and `opts.circular` (both optional) let the reader check ranges
  // against the record. Never throws: text it cannot place gives no parts, `remote` set to the text and a warning.
  function parseInsdc(text, opts) {
    const o = opts || {}, n = o.n, circular = !!o.circular;
    const warnings = [];
    const warn = (code, message) => warnings.push({ code, message });
    const src = String(text == null ? '' : text);
    if (src.length > LIMITS.text) {
      warn('LOC_RANGE', 'A location longer than ' + LIMITS.text + ' characters was not read.');
      return { locOp: 'join', parts: [], remote: src.slice(0, LIMITS.text), warnings };
    }
    const s = src.replace(/\s+/g, '');
    const len = s.length;
    let i = 0, sawOrder = false, sawJoin = false, remote = false, count = 0, capped = false;

    const num = () => {
      const start = i;
      while (i < len && isDigit(s.charCodeAt(i))) i++;
      if (i === start) throw new Fail('LOC_DROPPED', 'A number was expected at position ' + (start + 1) + ' of the location.');
      if (i - start > 12) throw new Fail('LOC_RANGE', 'A number in the location has too many digits.');
      return Number(s.slice(start, i));
    };
    // one position: n, <n, >n or (a.b)
    const pos = () => {
      const p = { lt: false, gt: false, n: 0, hi: null };
      if (s[i] === '<') { p.lt = true; i++; } else if (s[i] === '>') { p.gt = true; i++; }
      if (s[i] === '(') {
        i++;
        p.n = num();
        if (s[i] !== '.') throw new Fail('LOC_DROPPED', 'A position range (a.b) was expected.');
        i++;
        p.hi = num();
        if (s[i] !== ')') throw new Fail('LOC_DROPPED', 'A closing bracket was expected.');
        i++;
        if (p.hi < p.n) throw new Fail('LOC_RANGE', 'The two numbers of a position range run backwards.');
      } else p.n = num();
      return p;
    };
    // One range element, as local parts (0 or 1). A range that cannot be placed is reported and makes the feature remote.
    const range = (strand, foreign) => {
      const a = pos();
      let b = null, kind = 'one';
      if (s[i] === '.' && s[i + 1] === '.') { i += 2; b = pos(); kind = 'range'; }
      else if (s[i] === '^') { i++; b = pos(); kind = 'site'; }
      else if (s[i] === '.' && isDigit(s.charCodeAt(i + 1))) { i++; b = { n: num() }; kind = 'pick'; }
      if (foreign) return [];
      let part;
      try {
        if (kind === 'site') {
          if (a.hi !== null || b.hi !== null) throw new RangeError('A site cannot use uncertain positions.');
          part = coords.siteFromCaret(a.n, b.n, n, circular);
          part.strand = strand;
        } else if (kind === 'pick') {
          if (a.hi !== null) throw new RangeError('A single-base choice a.b needs plain numbers.');
          if (b.n <= a.n) throw new RangeError('A single-base choice a.b runs from a lower to a higher number.');
          const r = coords.fromOneBased(a.n, b.n);
          part = { from: r.from, to: r.to, strand, pick: true };
        } else {
          const startMin = a.n, endMax = b ? (b.hi !== null ? b.hi : b.n) : (a.hi !== null ? a.hi : a.n);
          let r;
          if (endMax >= startMin) r = coords.fromOneBased(startMin, endMax);
          else if (circular || n === undefined) { if (startMin < 1 || endMax < 1) throw new RangeError('Positions start at 1.'); r = { from: startMin - 1, to: endMax }; }
          else throw new RangeError('The range ' + startMin + '..' + endMax + ' runs backwards on a linear record.');
          part = { from: r.from, to: r.to, strand };
          if (a.hi !== null && b) part.fromMax = a.hi - 1;
          if (b && b.hi !== null) part.toMin = b.n;
          if (!b && a.hi !== null) throw new RangeError('A bracketed position needs a range.');
        }
        if (n !== undefined && (part.from > n || part.to > n)) throw new RangeError('The position ' + Math.max(part.from, part.to) + ' is past the end of the record (' + n + ' bases).');
        if (a.lt || (b && b.lt)) part.openFrom = true;
        if (a.gt || (b && b.gt)) part.openTo = true;
      } catch (e) {
        if (!(e instanceof RangeError)) throw e;
        warn('LOC_RANGE', e.message);
        remote = true;
        return [];
      }
      if (++count > LIMITS.parts) {
        if (!capped) { capped = true; warn('LOC_RANGE', 'A feature with more than ' + LIMITS.parts + ' parts was cut to its first ' + LIMITS.parts + '.'); remote = true; }
        return [];
      }
      return [part];
    };
    const elem = (strand, depth) => {
      const c = s.charCodeAt(i);
      if (isLetter(c)) {
        let op = null;
        if (s.startsWith('complement(', i)) op = 'complement'; else if (s.startsWith('join(', i)) op = 'join';
        else if (s.startsWith('order(', i)) op = 'order'; else if (s.startsWith('gap(', i)) op = 'gap';
        if (op) {
          if (depth >= LIMITS.depth) throw new Fail('LOC_RANGE', 'Locations nested deeper than ' + LIMITS.depth + ' levels are not read.');
          i += op.length + 1;
          if (op === 'complement') {
            const inner = elem(-strand, depth + 1);
            if (s[i] !== ')') throw new Fail('LOC_DROPPED', 'A closing bracket was expected.');
            i++;
            return inner.reverse();      // read from the other end, the parts come in the opposite order
          }
          if (op === 'gap') {
            while (i < len && s[i] !== ')') i++;
            if (s[i] !== ')') throw new Fail('LOC_DROPPED', 'A closing bracket was expected.');
            i++; remote = true;
            if (!warnings.some(w => w.code === 'LOC_REMOTE')) warn('LOC_REMOTE', 'A gap in the location is kept as written and not drawn.');
            return [];
          }
          if (op === 'order') sawOrder = true; else sawJoin = true;
          const out = [];
          for (;;) {
            const items = elem(strand, depth + 1);
            for (let k = 0; k < items.length; k++) out.push(items[k]);
            if (s[i] === ',') { i++; continue; }
            break;
          }
          if (s[i] !== ')') throw new Fail('LOC_DROPPED', 'A closing bracket was expected.');
          i++;
          return out;
        }
        // another record: ACCESSION.version:range
        const start = i;
        while (i < len && (isLetter(s.charCodeAt(i)) || isDigit(s.charCodeAt(i)) || s[i] === '.')) i++;
        if (s[i] !== ':' || i === start) throw new Fail('LOC_DROPPED', 'An unknown word "' + s.slice(start, Math.min(i, start + 20)) + '" in the location.');
        i++;
        range(strand, true);   // read for syntax only; a part on another record is not drawn
        remote = true;
        if (!warnings.some(w => w.code === 'LOC_REMOTE')) warn('LOC_REMOTE', 'A part on another record is kept as written and not drawn.');
        return [];
      }
      return range(strand);
    };

    let parts;
    try {
      parts = elem(1, 0);
      if (i !== len) throw new Fail('LOC_DROPPED', 'Unexpected text "' + s.slice(i, i + 20) + '" in the location.');
    } catch (e) {
      if (!(e instanceof Fail)) throw e;
      warn(e.code, e.message);
      return { locOp: 'join', parts: [], remote: s, warnings };
    }
    if (sawOrder && sawJoin) warn('LOC_OP_MIXED', 'The location mixes join and order; it is kept as order.');
    return { locOp: sawOrder ? 'order' : 'join', parts, remote: remote ? s : null, warnings };
  }

  const isSite = p => !!p.site || p.from === p.to;
  const minus = p => (p.strand || 0) < 0;

  // A feature's parts as physical pieces in reading order: a part over the origin becomes its two pieces (I4: for a minus part the
  // piece at the start of the sequence comes first). Flags go with the end they belong to.
  function physicalParts(locations, n) {
    const out = [];
    for (const p of locations) {
      if (p.from > p.to) {
        const hi = Object.assign({}, p, { to: n }), lo = Object.assign({}, p, { from: 0 });
        delete hi.openTo; delete hi.toMin; delete lo.openFrom; delete lo.fromMax;
        if (minus(p)) out.push(lo, hi); else out.push(hi, lo);
      } else out.push(p);
    }
    return out;
  }

  function rangeText(p, n, circular, warnings) {
    if (isSite(p)) {
      const c = coords.siteToCaret(p.from, n, circular);
      if (c) return c.a + '^' + c.b;
      if (warnings) warnings.push({ code: 'LOC_SITE_UNWRITABLE', message: 'A position between bases at the very start or end of a linear record cannot be written as n^n+1; it was written as one base.' });
      return String(p.from <= 0 ? 1 : Math.max(1, p.from));
    }
    if (p.pick) return (p.from + 1) + '.' + p.to;
    const fuzzy = p.fromMax !== undefined || p.toMin !== undefined;
    const lo = (p.openFrom ? '<' : '') + (p.fromMax !== undefined ? '(' + (p.from + 1) + '.' + (p.fromMax + 1) + ')' : String(p.from + 1));
    const hi = (p.openTo ? '>' : '') + (p.toMin !== undefined ? '(' + p.toMin + '.' + p.to + ')' : String(p.to));
    if (!fuzzy && p.to === p.from + 1) {
      if (p.openFrom && p.openTo) return lo + '..' + hi;
      return p.openTo ? hi : lo;
    }
    return lo + '..' + hi;
  }

  // Feature (or { locOp, locations, remote }) → location text, for a record of n bases.
  // opts.circular says whether the record is circular; opts.warnings, when given, collects what had to be written differently.
  function formatInsdc(f, n, opts) {
    const o = opts || {};
    if (f.remote) return f.remote;
    const phys = physicalParts(f.locations || [], n);
    if (!phys.length) return '';
    const op = f.locOp === 'order' ? 'order' : 'join';
    const text = p => rangeText(p, n, !!o.circular, o.warnings);
    if (phys.every(minus)) {
      const inner = phys.slice().reverse().map(text);
      return 'complement(' + (inner.length > 1 ? op + '(' + inner.join(',') + ')' : inner[0]) + ')';
    }
    const each = phys.map(p => (minus(p) ? 'complement(' + text(p) + ')' : text(p)));
    return each.length > 1 ? op + '(' + each.join(',') + ')' : each[0];
  }

  // What is wrong with a feature's locations, as a list of messages (empty when valid). n = record length.
  function validate(f, n, circular) {
    const bad = [];
    const locs = f.locations || [];
    if (!locs.length && !f.remote) bad.push('The feature has no location.');
    if (locs.length > LIMITS.parts) bad.push('More than ' + LIMITS.parts + ' parts.');
    locs.slice(0, LIMITS.parts).forEach((p, k) => {
      const at = 'Part ' + (k + 1) + ': ';
      if (!Number.isInteger(p.from) || !Number.isInteger(p.to)) { bad.push(at + 'positions must be whole numbers.'); return; }
      if (p.from < 0 || p.to < 0 || p.from > n || p.to > n) bad.push(at + 'outside the sequence (0 to ' + n + ').');
      if (p.from > p.to && !circular) bad.push(at + 'runs over the origin on a linear record.');
      if (p.from === n && p.to === 0 && n > 0) bad.push(at + 'the whole circle must be written 0 to ' + n + '.');
      if (p.site && p.from !== p.to) bad.push(at + 'marked as a site but has length.');
      if (!p.site && p.from === p.to) bad.push(at + 'a part with no length must be marked as a site.');
      if (![undefined, -1, 0, 1].includes(p.strand)) bad.push(at + 'strand must be 1, -1 or 0.');
      if (p.fromMax !== undefined && !(p.fromMax >= p.from && p.fromMax < n)) bad.push(at + 'fromMax is outside the sequence.');
      if (p.toMin !== undefined && !(p.toMin <= p.to && p.toMin >= 0)) bad.push(at + 'toMin is outside the sequence.');
    });
    if (f.strand === 0 && locs.some(p => (p.strand || 0) !== 0)) bad.push('A feature with no direction has parts with one.');
    return bad;
  }

  // Helpers every transformation uses, so that flags and hints are handled in one place.
  const HINTS = ['fromMax', 'toMin', 'pick'];
  // The same part, mirrored in a sequence of `total` bases (a reverse-complement copy).
  function flipPart(p, total) {
    const q = Object.assign({}, p, { from: total - p.to, to: total - p.from, strand: p.strand ? -p.strand : 0 });
    delete q.openFrom; delete q.openTo; delete q.fromMax; delete q.toMin;
    if (p.openTo) q.openFrom = true;
    if (p.openFrom) q.openTo = true;
    if (p.toMin !== undefined) q.fromMax = total - p.toMin;
    if (p.fromMax !== undefined) q.toMin = total - p.fromMax;
    return q;
  }
  // The same part, moved d bases along.
  function shiftPart(p, d) {
    const q = Object.assign({}, p, { from: p.from + d, to: p.to + d });
    if (p.fromMax !== undefined) q.fromMax = p.fromMax + d;
    if (p.toMin !== undefined) q.toMin = p.toMin + d;
    return q;
  }
  // Keeps bases [lo, hi) of a part that does not run over the origin and puts them at `newFrom`. A side that is cut becomes a partial end
  // (openFrom or openTo) and loses its uncertain-position hint; a side that is kept keeps its flag and hint, moved along.
  function cutPart(ph, lo, hi, newFrom) {
    const q = Object.assign({}, ph, { from: newFrom, to: newFrom + hi - lo });
    const delta = newFrom - lo;
    if (lo > ph.from) { q.openFrom = true; delete q.fromMax; } else if (q.fromMax !== undefined) q.fromMax += delta;
    if (hi < ph.to) { q.openTo = true; delete q.toMin; } else if (q.toMin !== undefined) q.toMin += delta;
    if (lo > ph.from || hi < ph.to) delete q.pick;
    return q;
  }
  const dropHints = p => { for (const k of HINTS) delete p[k]; return p; };

  return { LIMITS, parseInsdc, formatInsdc, validate, physicalParts, flipPart, shiftPart, cutPart, dropHints, isSite };
});
