// @ts-check
// Numbers typed by a person and numbers shown to a person (Wave 3 slice D, G11). One place decides what "1,5", "1.5", "1 234,5" and "1,234.5" mean.
//
//   const N = CloneBio.numfmt;
//   N.parse(text, { decimal })   -> { ok, value, ambiguous, reason }   decimal is '.' or ',' and only settles a single separator that could be either
//   N.parseNumber(text, opts)    -> number or NaN (a number passes through if finite; '', null and junk are NaN, never 0)
//   N.parseInteger(text, opts)   -> an integer or NaN ("1.5" is NaN, "1e3" is 1000)
//   N.num(text) / N.int(text)    parseNumber / parseInteger for a stored or typed string, a lone ambiguous mark read as a decimal point (the form the program itself stores)
//   N.fromInput(el) / N.intFromInput(el)   the number in an input element: a type=number input always holds a dot-decimal string; a text input is read with this computer's decimal mark
//   N.format(n, { locale, maximumFractionDigits, minimumFractionDigits, grouping })   text for display; N.setLocale('de') changes the default
//   N.toInputString(n)           text for an <input type="number">, which always wants a dot
//   N.defaultDecimal(locale)     '.' or ',' from the locale (Intl); '.' when it cannot be told
//
// Rules (stated so that they can be tested, not guessed): spaces, no-break spaces and apostrophes between digits are grouping marks; a minus sign of
// U+2212 is a minus. When a comma and a dot both appear the later one is the decimal mark and the other must group digits in threes ("1,234.5",
// "1.234,5"). A separator that repeats must group in threes ("1,234,567"); "1,2,3" is refused. A single separator is a decimal mark, except when exactly
// three digits follow it and the part before it is 1 to 3 digits other than 0 ("1,234"): that could be a thousand or a decimal, so it is reported as
// ambiguous and settled only by the `decimal` option, never silently. No hexadecimal, no "Infinity", no underscores.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).numfmt = api;
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';
  /** @type {any} */
  const N = {};
  let locale = 'en-US';
  N.setLocale = function (/** @type {string} */ l) { locale = l || 'en-US'; };
  N.getLocale = function () { return locale; };
  N.defaultDecimal = function (/** @type {string} */ l) {
    try { const p = new Intl.NumberFormat(l || locale).formatToParts(1.1).find(x => x.type === 'decimal'); return p && p.value === ',' ? ',' : '.'; } catch (e) { return '.'; }
  };
  /** @returns {{ ok: boolean, value: number, ambiguous: boolean, reason: string|null }} */
  N.parse = function (/** @type {any} */ text, /** @type {any} */ opts) {
    const bad = (/** @type {string} */ reason, ambiguous = false) => ({ ok: false, value: NaN, ambiguous, reason });
    if (typeof text === 'number') return Number.isFinite(text) ? { ok: true, value: text, ambiguous: false, reason: null } : bad('not a finite number');
    if (typeof text !== 'string') return bad('no text');
    let t = text.trim().replace(/−/g, '-');
    if (t === '') return bad('empty');
    t = t.replace(/(?<=\d)[    '’](?=\d)/g, '');
    const m = /^([+-]?)([0-9.,]+)(?:[eE]([+-]?\d{1,4}))?$/.exec(t);
    if (!m) return bad('not a number');
    const sign = m[1] === '-' ? -1 : 1, body = m[2], exp = m[3] ? Number(m[3]) : 0;
    const commas = (body.match(/,/g) || []).length, dots = (body.match(/\./g) || []).length;
    const grouped = (/** @type {string} */ s, /** @type {string} */ sep) => { const parts = s.split(sep); return /^\d{1,3}$/.test(parts[0]) && parts.slice(1).every(p => /^\d{3}$/.test(p)); };
    let intPart, frac = '';
    if (commas && dots) {
      const dec = body.lastIndexOf(',') > body.lastIndexOf('.') ? ',' : '.', grp = dec === ',' ? '.' : ',';
      const at = body.lastIndexOf(dec);
      if ((dec === ',' ? commas : dots) !== 1) return bad('the decimal mark appears twice');
      const left = body.slice(0, at);
      if (!grouped(left, grp)) return bad('the grouping marks are not in threes');
      intPart = left.split(grp).join(''); frac = body.slice(at + 1);
    } else if (commas || dots) {
      const sep = commas ? ',' : '.', k = commas || dots;
      if (k > 1) { if (!grouped(body, sep)) return bad('the repeated mark does not group digits in threes'); intPart = body.split(sep).join(''); }
      else {
        const at = body.indexOf(sep), a = body.slice(0, at), b = body.slice(at + 1);
        const couldGroup = /^\d{1,3}$/.test(a) && a !== '0' && /^\d{3}$/.test(b);
        if (couldGroup) {
          const want = opts && opts.decimal;
          if (want !== '.' && want !== ',') return bad('"' + text.trim() + '" could be a thousand or a decimal; say which mark is the decimal', true);
          if (want === sep) { intPart = a; frac = b; } else intPart = a + b;
        } else { intPart = a; frac = b; }
      }
    } else intPart = body;
    if (intPart === '' && frac === '') return bad('no digits');
    if (!/^\d*$/.test(intPart) || !/^\d*$/.test(frac)) return bad('not a number');
    const v = sign * Number((intPart || '0') + '.' + (frac || '0') + 'e' + exp);
    return Number.isFinite(v) ? { ok: true, value: v, ambiguous: false, reason: null } : bad('too large');
  };
  N.parseNumber = function (/** @type {any} */ text, /** @type {any} */ opts) { const r = N.parse(text, opts); return r.ok ? r.value : NaN; };
  N.parseInteger = function (/** @type {any} */ text, /** @type {any} */ opts) { const v = N.parseNumber(text, opts); return Number.isInteger(v) ? v : NaN; };
  N.num = function (/** @type {any} */ text) { return N.parseNumber(text, { decimal: '.' }); };
  N.int = function (/** @type {any} */ text) { return N.parseInteger(text, { decimal: '.' }); };
  const optsOf = (/** @type {any} */ el) => ({ decimal: el && el.type === 'number' ? '.' : N.defaultDecimal() });
  N.fromInput = function (/** @type {any} */ el) { return el ? N.parseNumber(el.value, optsOf(el)) : NaN; };
  N.intFromInput = function (/** @type {any} */ el) { return el ? N.parseInteger(el.value, optsOf(el)) : NaN; };
  N.format = function (/** @type {any} */ n, /** @type {any} */ o) {
    const v = Number(n); if (!Number.isFinite(v)) return '–';
    o = o || {};
    /** @type {any} */ const f = { useGrouping: o.grouping !== false };
    if (o.maximumFractionDigits !== undefined) f.maximumFractionDigits = o.maximumFractionDigits;
    if (o.minimumFractionDigits !== undefined) { f.minimumFractionDigits = o.minimumFractionDigits; if (f.maximumFractionDigits === undefined || f.maximumFractionDigits < f.minimumFractionDigits) f.maximumFractionDigits = Math.max(3, f.minimumFractionDigits); }
    try { return new Intl.NumberFormat(o.locale || locale, f).format(v); } catch (e) { return String(v); }
  };
  N.toInputString = function (/** @type {any} */ n) { const v = Number(n); return Number.isFinite(v) ? String(v) : ''; };
  return N;
});
