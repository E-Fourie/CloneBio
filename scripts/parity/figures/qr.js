'use strict';
// qr.js: whole symbols, and the pieces they are built from.
module.exports = function ({ write, makeRng, load, hash }) {
  const Q = load('qr');
  const { rnd, int, pick } = makeRng(0xf16a03);
  const out = { symbols: [], errors: [], tables: [], rs: [], format: [], version: [], codewords: [], forced: [], svg: [], penalty: [] };
  const texts = ['', 'a', 'HELLO WORLD', 'https://example.org/tube/0001', 'café — € \u{1F600}', 'x'.repeat(200), '0123456789'.repeat(12), 'CloneBio:plate-17:A1'];
  for (let i = 0; i < 10; i++) texts.push(Array.from({ length: int(1, 270) }, () => String.fromCharCode(int(32, 126))).join(''));
  for (const text of texts) for (const ecc of ['L', 'M', 'Q', 'H', undefined]) {
    let sym; try { sym = Q.encode(text, { ecc }); } catch (e) { out.errors.push({ text, ecc: ecc || null, message: e.message }); continue; }
    out.symbols.push({ text, ecc: ecc || null, version: sym.version, size: sym.size, eccOut: sym.ecc, mask: sym.mask, modules: sym.modules.map(r => r.join('')) });
  }
  for (const [text, ecc, minVersion] of [['abc', 'M', 5], ['abc', 'L', 10], ['abc', 'H', 7], ['abc', 'M', 11], ['abc', 'X', 1], ['abc', 'M', 0]]) {
    try { const s = Q.encode(text, { ecc, minVersion }); out.symbols.push({ text, ecc, minVersion, version: s.version, size: s.size, eccOut: s.ecc, mask: s.mask, modules: s.modules.map(r => r.join('')) }); } catch (e) { out.errors.push({ text, ecc, minVersion, message: e.message }); }
  }
  for (let v = 1; v <= 10; v++) for (const ecc of ['L', 'M', 'Q', 'H']) out.tables.push({ v, ecc, table: Q.TABLE[v][ecc], data: Q.dataCodewords(v, ecc), cap: Q.capacity(v, ecc), total: Q.totalCodewords(v), align: Q.ALIGN[v] });
  for (let i = 0; i < 40; i++) { const data = Array.from({ length: int(1, 80) }, () => int(0, 255)), n = pick([7, 10, 13, 17, 18, 26, 30]); out.rs.push({ data, n, out: Q.rsRemainder(data, n) }); }
  for (const ecc of ['L', 'M', 'Q', 'H']) for (let m = 0; m < 8; m++) out.format.push({ ecc, m, out: Q.formatBits(ecc, m) });
  for (let v = 7; v <= 10; v++) out.version.push({ v, out: Q.versionBits(v) });
  for (let i = 0; i < 12; i++) {
    const ecc = pick(['L', 'M', 'Q', 'H']), version = int(1, 10), bytes = Array.from({ length: int(0, Q.capacity(version, ecc)) }, () => int(0, 255));
    const ds = Q.dataStream(bytes, version, ecc), il = Q.interleave(ds, version, ecc);
    out.codewords.push({ bytes, version, ecc, ds, il });
    const mask = int(0, 7), s = Q.fromCodewords(il, version, ecc, mask);
    out.forced.push({ words: il, version, ecc, mask, rows: s.modules.map(r => r.join('')), score: Q.penalty(s.modules) });
  }
  for (const text of ['svg', 'a<b>&"\'', 'café']) for (const o of [undefined, { border: 0 }, { border: 2, scale: 3, dark: '#123', light: '#fff' }, { scale: 2.5, title: 'tube <1> & "x"' }, { border: 1.5, dark: 'a"b' }]) {
    const sym = Q.encode(text);
    out.svg.push({ text, o: o || null, svg: hash(Q.toSvg(sym, o)), path: o && o.border !== undefined ? Q.svgPath(sym, o.border) === undefined ? '' : hash(Q.svgPath(sym, o.border)) : hash(Q.svgPath(sym, 4)) });
  }
  write('tests/fixtures/parity-figures-qr.json', out);
};
