// Wave 3 slice D, G11: decimal-comma-safe numbers and the localisation framework. Requirement identifiers are in the test names.
const test = require('node:test');
const assert = require('node:assert');
const N = require('../app/js/core/numfmt.js');
const I = require('../app/js/core/i18n.js');
const en = require('../app/js/data/messages-en.js');

test('G11.1 parse reads a dot or a comma as the decimal mark, groups in threes, and an exponent', () => {
  const v = (s, o) => N.parseNumber(s, o);
  assert.strictEqual(v('1.5'), 1.5); assert.strictEqual(v('1,5'), 1.5); assert.strictEqual(v('  -2,5 '), -2.5); assert.strictEqual(v('−2,5'), -2.5);
  assert.strictEqual(v('1,234.5'), 1234.5); assert.strictEqual(v('1.234,5'), 1234.5); assert.strictEqual(v('1 234,5'), 1234.5); assert.strictEqual(v('1 234,5'), 1234.5); assert.strictEqual(v("1'234.5"), 1234.5);
  assert.strictEqual(v('1,234,567'), 1234567); assert.strictEqual(v('1.234.567'), 1234567);
  assert.strictEqual(v('.5'), 0.5); assert.strictEqual(v('5.'), 5); assert.strictEqual(v('0,500'), 0.5); assert.strictEqual(v('1e-3'), 0.001); assert.strictEqual(v('1,5e-3'), 0.0015); assert.strictEqual(v('+7'), 7);
  assert.strictEqual(v(3.25), 3.25);
});
test('G11.1 parse refuses what is not a number and never turns it into zero', () => {
  for (const s of ['', ' ', 'abc', '1,2,3', '12,34,56', '1.2.3', '1,234.567,8', '0x10', 'Infinity', 'NaN', '1_000', '--1', '1e', ',', '.', '1..2', null, undefined, NaN, Infinity, {}]) assert.ok(Number.isNaN(N.parseNumber(s, { decimal: '.' })), String(s));
  assert.strictEqual(N.parse('abc').ok, false); assert.ok(N.parse('abc').reason);
});
test('G11.2 a single separator that could be a thousand or a decimal is reported as ambiguous and settled only by the stated decimal mark', () => {
  const a = N.parse('1,234'); assert.strictEqual(a.ok, false); assert.strictEqual(a.ambiguous, true); assert.match(a.reason, /thousand or a decimal/);
  assert.strictEqual(N.parse('1.234').ambiguous, true);
  assert.strictEqual(N.parseNumber('1,234', { decimal: ',' }), 1.234); assert.strictEqual(N.parseNumber('1,234', { decimal: '.' }), 1234);
  assert.strictEqual(N.parseNumber('1.234', { decimal: '.' }), 1.234); assert.strictEqual(N.parseNumber('1.234', { decimal: ',' }), 1234);
  assert.strictEqual(N.parse('0,500').ambiguous, false, 'a leading zero cannot be a thousand');
  assert.strictEqual(N.parse('1234,567').ambiguous, false, 'four digits before the mark cannot be grouped');
  assert.strictEqual(N.parseNumber('12,345', { decimal: '.' }), 12345);
});
test('G11.3 parseInteger accepts whole numbers only; num and int use this computer\'s mark', () => {
  assert.strictEqual(N.parseInteger('12'), 12); assert.strictEqual(N.parseInteger('1e3'), 1000); assert.strictEqual(N.parseInteger('3,0'), 3);
  assert.ok(Number.isNaN(N.parseInteger('1.5'))); assert.ok(Number.isNaN(N.parseInteger('')));
  assert.strictEqual(N.defaultDecimal('de-DE'), ','); assert.strictEqual(N.defaultDecimal('en-US'), '.'); assert.strictEqual(N.defaultDecimal('fr'), ',');
  assert.strictEqual(N.num('2.5'), 2.5); assert.strictEqual(N.num('2,5'), 2.5); assert.strictEqual(N.int('7'), 7); assert.strictEqual(N.num('1.234'), 1.234, 'a stored string is read with a dot as the decimal point');
  // an input element: a number input always holds a dot-decimal string, whatever the computer's language; a text input is read with the computer's mark
  N.setLocale('de-DE');
  try {
    assert.strictEqual(N.fromInput({ type: 'number', value: '1.234' }), 1.234); assert.strictEqual(N.fromInput({ type: 'text', value: '1.234' }), 1234); assert.strictEqual(N.fromInput({ type: 'text', value: '1,234' }), 1.234);
    assert.strictEqual(N.fromInput({ type: 'text', value: '2,5' }), 2.5); assert.strictEqual(N.intFromInput({ type: 'text', value: '12' }), 12); assert.ok(Number.isNaN(N.intFromInput({ type: 'text', value: '1,5' })));
  } finally { N.setLocale('en-US'); }
  assert.strictEqual(N.fromInput({ type: 'text', value: '1,234' }), 1234); assert.ok(Number.isNaN(N.fromInput(null))); assert.ok(Number.isNaN(N.fromInput({ type: 'text', value: '' })));
});
test('G11.4 format gives text for the locale and what it gives reads back to the same number', () => {
  assert.strictEqual(N.format(1234.5, { locale: 'en-US' }), '1,234.5'); assert.strictEqual(N.format(1234.5, { locale: 'de-DE' }), '1.234,5');
  assert.strictEqual(N.format(1234.5, { locale: 'de-DE', grouping: false }), '1234,5'); assert.strictEqual(N.format(2, { minimumFractionDigits: 2 }), '2.00'); assert.strictEqual(N.format(NaN), '–');
  for (const loc of ['en-US', 'de-DE', 'fr-FR', 'de-CH']) for (const x of [0, 1.5, 1234.5, 1234567.891, -0.25, 1e-3]) {
    const text = N.format(x, { locale: loc, maximumFractionDigits: 6 });
    assert.strictEqual(N.parseNumber(text, { decimal: N.defaultDecimal(loc) }), x, loc + ' ' + x + ' -> ' + text);
  }
  assert.strictEqual(N.toInputString(1.5), '1.5'); assert.strictEqual(N.toInputString('x'), '');
});
test('G11.5 the catalogue fills placeholders, picks the plural, falls back to English and lists what is missing', () => {
  const cat = I.createCatalogue({ en: en, xx: { locale: 'xx', messages: { 'fit.tooFew': 'xx {params} {need} {n}' } } }, { fallback: 'en' });
  assert.strictEqual(cat.t('num.invalid', { text: 'abc' }), 'This is not a number: abc.');
  assert.strictEqual(cat.t('fit.points', { n: 1 }), '1 point'); assert.strictEqual(cat.t('fit.points', { n: 3 }), '3 points');
  cat.setLocale('xx'); assert.strictEqual(cat.t('fit.tooFew', { params: 2, need: 3, n: 1 }), 'xx 2 3 1');
  assert.match(cat.t('num.needed', { field: 'Dose' }), /Dose needs a number/, 'a key the locale lacks comes from English');
  assert.strictEqual(cat.t('no.such.key'), '[no.such.key]'); assert.deepStrictEqual(cat.missing(), ['no.such.key']);
  assert.strictEqual(cat.setLocale('nope'), 'en');
});
test('G11.6 the pseudo-locale keeps placeholders, grows the text, wraps it, and every message of the catalogue survives it', () => {
  const p = I.pseudo('Save {name} now');
  assert.ok(p.startsWith('⟦') && p.endsWith('⟧')); assert.ok(p.includes('{name}')); assert.ok(!/[A-Za-z]/.test(p.replace('{name}', '')), 'no plain Latin letter is left outside the placeholder');
  assert.ok(p.length >= 'Save {name} now'.length * 1.3, 'longer by about 40 percent');
  const ps = I.pseudoCatalogue(en);
  assert.deepStrictEqual(I.lint(en, ps), [], 'placeholders and keys are the same in the pseudo-locale');
  const cat = I.createCatalogue({ en, 'en-XA': ps }, { fallback: 'en' }); cat.setLocale('en-XA');
  for (const k of Object.keys(en.messages)) { const out = cat.t(k, { n: 2, text: 't', field: 'f', params: 1, need: 1 }); assert.ok(out.startsWith('⟦'), k + ' goes through the catalogue'); assert.ok(!/\{\w+\}/.test(out), k + ' has no unfilled placeholder'); }
  assert.deepStrictEqual(I.lint(en, { messages: { 'num.invalid': 'x' } }).slice(0, 1), ['placeholders differ: num.invalid']);
  assert.ok(I.lint(en, { messages: {} }).every(x => x.startsWith('missing')));
});
test('G11.8 a plate file with a decimal comma is read in a tab-separated file as well as a semicolon-separated one', () => {
  const P = require('../app/js/core/plate.js');
  const r = P.parsePlateText('Well\tOD\nA1\t0,25\nA2\t1,5\n');
  assert.strictEqual(r.values.A1, 0.25); assert.strictEqual(r.values.A2, 1.5);
  const s = P.parsePlateText('Well;OD\nA1;0,25\n'); assert.strictEqual(s.values.A1, 0.25);
});
