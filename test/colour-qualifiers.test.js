// Private colour qualifiers are opaque (Wave 1 spec 03, R-C1 to R-C3). The test names are invented; none refers to a program.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');

const GB = `LOCUS       t                         40 bp    DNA     linear   SYN 01-JAN-2020
DEFINITION  .
ACCESSION   .
FEATURES             Location/Qualifiers
     gene            1..30
                     /gene="a"
                     /zz_fwdcolor="#ff0000"
                     /zz_revcolor="#00ff00"
                     /zz_other="x"
     CDS             complement(join(5..10,15..20))
                     /yy_revcolor="#123456"
     misc_feature    1..5
                     /note="n"
ORIGIN
        1 acgtacgtac gtacgtacgt acgtacgtac gtacgtacgt
//
`;
const body = t => t.split('FEATURES')[1];

test('R-C1: colour qualifiers of any prefix round trip unchanged through every flat format and GFF3', () => {
  const d = F.parseGenBank(GB)[0];
  assert.strictEqual(body(F.writeGenBank(d)), body(GB));
  for (const [w, r] of [[F.writeEmbl, F.parseEmbl], [F.writeDdbj, F.parseGenBank]]) {
    const back = r(w(d))[0];
    assert.deepStrictEqual(back.features.map(f => f.qualifiers), d.features.map(f => f.qualifiers));
  }
  const viaGff = F.parseGff3(F.writeGff3(d))[0];
  assert.deepStrictEqual(viaGff.features.map(f => [f.qualifiers.zz_fwdcolor, f.qualifiers.zz_revcolor, f.qualifiers.yy_revcolor]), [[['#ff0000'], ['#00ff00'], undefined], [undefined, undefined, ['#123456']], [undefined, undefined, undefined]]);
  assert.strictEqual(body(F.writeGenBank(viaGff)).includes('/zz_fwdcolor="#ff0000"'), true);
});

test('R-C2: the colour shown comes from the forward value, or the reverse value on the minus strand', () => {
  const d = F.parseGenBank(GB)[0];
  assert.strictEqual(d.features[0].color, '#ff0000');
  assert.strictEqual(d.features[1].color, '#123456');
  assert.strictEqual(d.features[2].color, F.colorForType('misc_feature'));
});

test('R-C3: nothing is added when the colour was not changed', () => {
  const d = F.parseGenBank(GB)[0];
  const t = F.writeGenBank(d);
  assert.ok(!/ApEinfo/.test(t));
  assert.strictEqual((t.match(/color/g) || []).length, 3);
});

test('R-C3: a changed colour is set in place; a feature with none gets one pair', () => {
  const d = F.parseGenBank(GB)[0];
  d.features[0].color = '#0000ff';
  d.features[2].color = '#abcdef';
  const t = F.writeGenBank(d);
  const back = F.parseGenBank(t)[0];
  assert.deepStrictEqual(back.features[0].qOrder.map(x => x[0]), ['gene', 'zz_fwdcolor', 'zz_revcolor', 'zz_other']);
  assert.deepStrictEqual([back.features[0].qualifiers.zz_fwdcolor, back.features[0].qualifiers.zz_revcolor], [['#0000ff'], ['#0000ff']]);
  assert.strictEqual(back.features[2].color, '#abcdef');
  assert.strictEqual(back.features[1].qualifiers.yy_revcolor[0], '#123456');
});

test('R-C1: the pattern matches both spellings and either case, and nothing else', () => {
  const mk = q => F.parseGenBank(GB.replace('/zz_fwdcolor="#ff0000"', Object.keys(q).map(k => '/' + k + '="' + q[k] + '"').join('\n                     ')))[0].features[0].color;
  assert.strictEqual(mk({ Q_FWDCOLOUR: '#010203' }), '#010203');
  assert.strictEqual(mk({ colour_note: '#010203' }), '#00ff00');   // only the reverse pair from the file is left; the other name is not a colour key
});
