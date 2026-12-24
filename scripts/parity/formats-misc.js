// Parity fixtures for numfmt, pathrules, ids, hash and sha256 (group "formats", fork A).
// Writes crates/clonebio-core/tests/fixtures/parity-formats-misc-*.json and data/numfmt_locales.json, data/nfc_pairs.json.
'use strict';
const path = require('node:path');

module.exports = ({ write, makeRng, core }) => {
  const N = require(path.join(core, 'numfmt.js'));
  const PR = require(path.join(core, 'pathrules.js'));
  const IDS = require(path.join(core, 'ids.js'));
  const HASH = require(path.join(core, 'hash.js'));
  const SHA = require(path.join(core, 'sha256.js'));
  const { rnd, int, pick } = makeRng(0xf0a1);

  // ── sha256 and hash ──
  {
    const cases = [];
    const addBytes = bytes => { const u = Uint8Array.from(bytes); cases.push({ bytes: Array.from(u), hash: HASH.sha256Hex(u), sha: SHA.sha256Hex(u) }); };
    for (let n = 0; n <= 140; n++) addBytes(Array.from({ length: n }, () => int(0, 255)));
    for (const n of [255, 256, 1000, 4096, 5000]) addBytes(Array.from({ length: n }, () => int(0, 255)));
    const texts = ['', 'abc', 'abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq', 'The quick brown fox jumps over the lazy dog', 'é', 'naïve café', '日本語のテキスト', '😀 emoji', 'line\nbreak\r\n', '\u0000nul', 'a'.repeat(1000)];
    for (let i = 0; i < 30; i++) texts.push(Array.from({ length: int(0, 80) }, () => pick(['a', 'Z', ' ', 'é', 'ß', '€', '😀', '中', '\n', '0'])).join(''));
    write('tests/fixtures/parity-formats-misc-sha256.json', { bytes: cases, texts: texts.map(t => ({ text: t, sha: SHA.sha256Hex(t) })) });
  }

  // ── ids ──
  {
    const cases = [];
    // byte k of the random stream: (k * 167 + salt * 13 + 5) & 255, the same formula in the Rust test
    const gen = (salt, times, calls) => {
      let k = 0, t = 0;
      const random = n => { const out = new Uint8Array(n); for (let i = 0; i < n; i++) out[i] = (k++ * 167 + salt * 13 + 5) & 255; return out; };
      const now = () => times[Math.min(t++, times.length - 1)];
      const g = IDS.create({ now, random });
      const expected = []; for (let i = 0; i < calls; i++) expected.push(g.next());
      cases.push({ salt, times, calls, expected });
    };
    gen(1, [1700000000000], 5);
    gen(2, [1700000000000, 1700000000000, 1700000000001, 1700000000000, 1699999999999, 1700000000005.9], 8);
    gen(3, [0], 3);
    gen(4, [1700000000000], 5000);                       // the counter overflows and the clock is pushed on
    gen(5, [1700000000000, 1700000000000.7, 1700000000001, 1700000000001], 40);
    gen(6, [281474976710655, 281474976710655], 6);        // top of the 48-bit range
    for (let i = 0; i < 20; i++) gen(int(0, 255), Array.from({ length: int(1, 30) }, () => 1700000000000 + int(-3, 6)), int(1, 60));
    const v = ['018f3b6e-7c1a-7abc-8def-0123456789ab', '018F3B6E-7C1A-7ABC-8DEF-0123456789AB', '  018f3b6e-7c1a-7abc-8def-0123456789ab \n', '\u00a0018f3b6e-7c1a-7abc-8def-0123456789ab\u2003', '018f3b6e-7c1a-4abc-8def-0123456789ab', '018f3b6e-7c1a-7abc-cdef-0123456789ab', '018f3b6e-7c1a-9abc-8def-0123456789ab', '018f3b6e-7c1a-0abc-8def-0123456789ab', '018f3b6e-7c1a-1abc-Bdef-0123456789ab', '018f3b6e7c1a7abc8def0123456789ab', '018f3b6e-7c1a-7abc-8def-0123456789a', '018f3b6e-7c1a-7abc-8def-0123456789abc', '018g3b6e-7c1a-7abc-8def-0123456789ab', '', ' ', 'not an id', '018f3b6e-7c1a-7abc-8def-0123456789ab\n018f3b6e-7c1a-7abc-8def-0123456789ab', '１８f3b6e-7c1a-7abc-8def-0123456789ab', '\ufeff018f3b6e-7c1a-7abc-8def-0123456789ab'];
    const gen2 = IDS.create({ now: () => 1700000000000, random: n => Uint8Array.from({ length: n }, () => int(0, 255)) });
    for (let i = 0; i < 30; i++) v.push(gen2.next());
    for (let i = 0; i < 40; i++) v.push(Array.from({ length: 36 }, (_, j) => [8, 13, 18, 23].includes(j) ? '-' : pick('0123456789abcdefABCDEF789'.split(''))).join(''));
    write('tests/fixtures/parity-formats-misc-ids.json', { gen: cases, text: v.map(t => ({ text: t, isValid: IDS.isValid(t), normalise: IDS.normalise(t) })) });
  }

  // ── numfmt ──
  {
    // locale table, from this Node's ICU
    const tags = ['en-US', 'en-GB', 'en-AU', 'en-CA', 'en', 'de', 'de-DE', 'de-CH', 'de-AT', 'fr', 'fr-FR', 'fr-CA', 'fr-CH', 'fr-BE', 'es', 'es-ES', 'es-MX', 'es-US', 'es-AR', 'es-CO', 'it', 'it-IT', 'it-CH', 'pt', 'pt-BR', 'pt-PT', 'nl', 'nl-BE', 'ja', 'zh', 'zh-CN', 'zh-TW', 'ko', 'es-419', 'ru', 'sv', 'nb', 'da', 'fi', 'pl', 'cs', 'tr', 'uk', 'hu', 'ro', 'el', 'he', 'id', 'vi', 'th', 'bg', 'hr', 'sk', 'sl', 'lt', 'lv', 'et', 'ca'];
    const table = {};
    for (const tag of tags) {
      let f; try { f = new Intl.NumberFormat(tag); } catch (e) { continue; }
      if (f.resolvedOptions().locale !== tag) continue;
      const part = (fm, t) => { const p = fm.formatToParts(1234567.891).find(x => x.type === t); return p ? p.value : ''; };
      table[tag] = [part(f, 'decimal'), part(f, 'group'), f.formatToParts(1234).some(x => x.type === 'group') ? 1 : 2, f.format(-1).slice(0, -1)];
    }
    write('data/numfmt_locales.json', table);
    const have = Object.keys(table);

    const clean = x => (Number.isNaN(x) ? null : x);
    const parseOut = (t, o) => { const r = N.parse(t, o); return { ok: r.ok, value: clean(r.value), ambiguous: r.ambiguous, reason: r.reason }; };
    const texts = ['1.5', '1,5', '1 234,5', '1,234.5', '1.234,5', '1,234', '1.234', '0,123', '0.123', '12,345', '123,456', '1,234,567', '1.234.567', '1,2,3', '1.2.3', '', ' ', '  12  ', '-1.5', '+1.5', '−1.5', '- 1', '1e3', '1E3', '1e-3', '1.5e+4', '1e99999', '1e', 'e3', '.5', '5.', '.', ',', '..', '1,,5', 'abc', '1a', '0x10', 'Infinity', 'NaN', '1_000', "1'234,5", '1’234.5', '1\u00a0234,5', '1\u202f234,5', '1\u2009234.5', '1  234', '1 2 3', ' 1 234 ', '12345678901234567890', '0.1e1', '00012', '1,234.567,8', '1.234,567.8', '1,23,456', '1234,567', '12,34', '999,999', '1,000', '0,000', '0.000', '10,000', '1.000,5', '1,000.5', '1,000,5', '1.000.5', '1e5,5', '+', '-', '+-1', '1e+', '1e12345', '١٢٣', '1\n2', '1\t2', '\u000b5', '5\u00a0', '5 ,5', '5, 5', '1e3.5', '-0', '-0.0', '0e0', '1,000e2', '1,5e1', '1 000 000', '1 000 000,5', '1.0', '1.00', '3,14159', '3.14159'];
    const alpha = '0123456789012345678901234567890123456789.,.,  -+eE\u2212\'\u2019\u00a0x';
    for (let i = 0; i < 250; i++) texts.push(Array.from({ length: int(0, 12) }, () => alpha[int(0, alpha.length - 1)]).join(''));
    const decs = [undefined, '.', ',', 'x', ''];
    const parse = [];
    for (const t of texts) for (const d of decs) {
      const o = d === undefined ? undefined : { decimal: d };
      const num = N.parseNumber(t, o), int_ = N.parseInteger(t, o);
      parse.push({ text: t, decimal: d === undefined ? null : d, parse: parseOut(t, o), number: clean(num), integer: clean(int_) });
    }
    const nums = [];
    for (const t of texts) nums.push({ text: t, num: clean(N.num(t)), int: clean(N.int(t)) });
    const values = [0, 1, -5, 12.5, 1e21, 123456789, 1e-9, 0.1, 1e300, -1e-7, true, null, {}, [], undefined, Infinity, NaN, 1.5, '1,5'];
    const other = values.map(v => ({ value: v === undefined ? null : v === Infinity ? '__Infinity' : Number.isNaN(v) ? '__NaN' : v, isUndefined: v === undefined, parse: (() => { const r = N.parse(v); return { ok: r.ok, value: clean(r.value), ambiguous: r.ambiguous, reason: r.reason }; })() }));

    // format
    const special = { NaN: NaN, Infinity: Infinity, '-Infinity': -Infinity, '-0': -0 };
    const vals = [0, -0, 1, -1, 0.5, 1.005, 1.015, 2.5, -2.5, 0.45, 1234, 1234.5678, 123456789.123, 0.000123, 1e-7, 1e21, 1.5e22, 999.9995, 0.9999, 99999.5, 9.9996, 12345678901234567890, 0.1 + 0.2, 1 / 3, 5e-324, 1.7976931348623157e308, 100, 1000, 10000, 99999, 123456, -1234567.891, -0.0001, 0.00049, 0.0005];
    for (let i = 0; i < 80; i++) vals.push(Math.round((rnd() - 0.5) * Math.pow(10, int(-8, 12)) * 1e6) / Math.pow(10, int(0, 8)));
    for (let i = 0; i < 40; i++) vals.push(int(-5, 5000000) / pick([1, 2, 4, 8, 10, 100, 1000]));
    const optsList = [undefined, {}, { maximumFractionDigits: 0 }, { maximumFractionDigits: 1 }, { maximumFractionDigits: 2 }, { maximumFractionDigits: 6 }, { minimumFractionDigits: 2 }, { minimumFractionDigits: 0 }, { minimumFractionDigits: 4, maximumFractionDigits: 4 }, { minimumFractionDigits: 3, maximumFractionDigits: 1 }, { minimumFractionDigits: 1, maximumFractionDigits: 20 }, { maximumFractionDigits: 0, minimumFractionDigits: 0 }, { grouping: false }, { grouping: false, maximumFractionDigits: 2, minimumFractionDigits: 2 }, { maximumFractionDigits: -1 }, { maximumFractionDigits: 101 }, { minimumFractionDigits: 101 }, { minimumFractionDigits: 100 }, { maximumFractionDigits: 100 }, { maximumFractionDigits: 15 }];
    const locs = [undefined, undefined, undefined, 'en-US', 'de', 'fr', 'es', 'it', 'pt', 'nl', 'en-GB', 'ja', 'sv', 'pl', 'pt-PT', 'es-MX', 'de-CH', 'de-AT', 'fr-CH', 'ru', 'xx', 'zz-ZZ', 'de-XX', 'en_US', 'not a locale', 'e', '', 'DE', 'de-de', ...have];
    const mkv = v => (Object.is(v, -0) ? '-0' : Number.isNaN(v) ? 'NaN' : v === Infinity ? 'Infinity' : v === -Infinity ? '-Infinity' : v);
    const fmt = [];
    const doFormat = (v, o) => { const x = N.format(v, o); return x; };
    for (const v of vals) for (let k = 0; k < 6; k++) {
      const o = pick(optsList), l = pick(locs);
      const oo = o === undefined && l === undefined ? undefined : Object.assign({}, o, l === undefined ? {} : { locale: l });
      fmt.push({ n: mkv(v), opts: oo === undefined ? null : oo, out: doFormat(v, oo) });
    }
    for (const v of [NaN, Infinity, -Infinity]) fmt.push({ n: mkv(v), opts: null, out: doFormat(v) });
    // every number against the plain default and each locale of the table
    for (const v of [1234567.891, -1234.5, 0.5, 1234, 12345, 100000, 0]) for (const l of have) fmt.push({ n: v, opts: { locale: l }, out: doFormat(v, { locale: l }) });

    // module locale
    const setl = [];
    for (const l of ['de', 'fr', 'es', 'en-GB', 'pt-PT', 'ja', 'bad locale!', '', undefined, 'xx']) {
      N.setLocale(l);
      const fi = [];
      for (const t of ['1,5', '1.5', '1,234', '1.234', '1 234,5', 'abc', '3']) fi.push({ text: t, numberType: { value: N.fromInput({ type: 'number', value: t }), int: N.intFromInput({ type: 'number', value: t }) }, textType: { value: N.fromInput({ type: 'text', value: t }), int: N.intFromInput({ type: 'text', value: t }) } });
      setl.push({ locale: l === undefined ? null : l, get: N.getLocale(), decimal: N.defaultDecimal(), formats: [1234567.891, -0.5, 1234].map(v => ({ n: v, out: N.format(v) })), input: fi.map(x => ({ text: x.text, numberType: { value: clean(x.numberType.value), int: clean(x.numberType.int) }, textType: { value: clean(x.textType.value), int: clean(x.textType.int) } })) });
    }
    N.setLocale('en-US');
    const dd = [...have, 'xx', 'zz-ZZ', 'de-XX', 'en_US', 'not a locale', '', 'DE', 'de-de', 'fr-FR', 'pt-BR', 'ru-RU', 'e', 'es-419'].map(l => ({ locale: l, out: N.defaultDecimal(l) }));
    const tis = [0, -0, 1, 1.5, -2.25, 1e21, 1e-7, 123456789012345680000, 1e-6, 1.5e-10, 0.1 + 0.2, NaN, Infinity, 5e-324, 1.7976931348623157e308, 1e20, 123e-20, 4.35, 100, 1e300].map(v => ({ n: mkv(v), out: N.toInputString(v) }));
    write('tests/fixtures/parity-formats-misc-numfmt.json', { parse, nums, other, fmt, setl, dd, tis });
  }

  // ── pathrules ──
  {
    // composition pairs for the NFC used by the names: every base + combining mark of the BMP that composes
    const marks = []; for (let c = 0x300; c < 0x10000; c++) if (c < 0xd800 || c > 0xdfff) { if (/\p{M}/u.test(String.fromCharCode(c))) marks.push(c); }
    const pairs = [];
    for (let b = 0x20; b < 0x10000; b++) {
      if (b >= 0xd800 && b <= 0xdfff) continue;
      if (b >= 0xac00 && b <= 0xd7a3) continue;           // Hangul syllables: done by arithmetic
      if (b >= 0x1100 && b <= 0x11ff) continue;
      const bs = String.fromCharCode(b);
      for (const m of marks) { const r = (bs + String.fromCharCode(m)).normalize('NFC'); if (r.length === 1 && r !== bs) pairs.push([b, m, r.charCodeAt(0)]); }
    }
    write('data/nfc_pairs.json', pairs);

    const alphabet = ['a', 'b', 'Z', '.', '.', ' ', ' ', '/', ':', '\\', '<', '>', '"', '|', '?', '*', '\n', '\t', '\u0001', '\u007f', 'é', 'e\u0301', 'ñ', 'n\u0303', 'ǘ', 'u\u0308\u0301', '\u1100\u1161', '\u1100\u1161\u11a8', '한', 'ａ', 'con', 'COM1', 'nul', 'Lpt9', 'aux.', 'prn.txt', 'com0', 'ß', 'İ', 'Σ', 'ΑΣ', '😀', '\u2028', '\u00a0', '\u3000', '.gb', '.gbk', '.fasta', '.verylongext', '-', '_', '~', '.~clonebio-', '.clonebio', 'node_modules', '.git', 'x'];
    const curated = ['', ' ', '.', '..', '...', 'a', 'a.gb', 'plasmid pUC19.gb', '.hidden', '..hidden.gb', 'con', 'CON.txt', 'com1', 'COM10', 'lpt9.x', 'aux.', 'NUL ', 'name.', 'name ', 'a/b', 'a:b', 'a\\b', 'a<b>c', 'a"b', 'a|b', 'a?b', 'a*b', 'x'.repeat(130), 'é'.repeat(130), '😀'.repeat(130), 'x'.repeat(255), 'x'.repeat(256), 'é'.repeat(128), 'é'.repeat(127), '日'.repeat(86), '日'.repeat(85), 'Ünïcödé.gb', 'e\u0301.gb', '\u1100\u1161\u11a8', 'file.\u0301', 'my file name.verylongext', 'my.file.gb', 'a.b.c.d', 'a..gb', '.gb', 'x.', 'x.1234567890', 'x.12345678', 'x.123456789', '.clonebio', '.~clonebio-abc', 'node_modules', '.git', 'readme'];
    const names = curated.slice();
    for (let i = 0; i < 160; i++) names.push(Array.from({ length: int(0, 8) }, () => pick(alphabet)).join(''));
    const plats = ['darwin', 'win32', 'linux'];
    const sanitise = [], check = [], safe = [], key = [], app = [];
    for (const nm of names) {
      for (const p of plats) {
        for (const max of [undefined, undefined, 5, 10, 120]) { if (max !== undefined && rnd() < 0.7) continue; sanitise.push({ text: nm, platform: p, max: max === undefined ? null : max, out: PR.sanitiseName(nm, max === undefined ? { platform: p } : { platform: p, max }) }); }
        check.push({ name: nm, platform: p, out: PR.checkName(nm, p) });
        let sf; try { sf = { out: PR.safeFileName(nm, p) }; } catch (e) { sf = { throws: String(e.message) }; }
        safe.push({ name: nm, platform: p, ...sf });
        key.push({ text: nm, platform: p, out: PR.pathKey(nm, p) });
      }
      app.push({ name: nm, isApp: PR.isAppName(nm), listable: PR.listable(nm, false), listableDir: PR.listable(nm, true) });
    }
    // null / undefined / default platform
    const nulls = [null, undefined].map(v => ({ sanitise: PR.sanitiseName(v), check: PR.checkName(v, 'win32'), safe: PR.safeFileName(v, 'darwin') }));
    const rels = ['', 'a', 'a/b', 'a/b/c.gb', '/a', 'a/', 'a//b', './a', 'a/./b', '../a', 'a/..', 'a/../b', 'a\\b', 'C:/x', 'a:b', 'a\u0000b', '..', '.', '...', 'a/b/', ' ', 'é/ü', 'a/b\n', 'a b/c d'];
    const relOut = rels.map(r => ({ rel: r, out: PR.checkRel(r) })).concat([5, null, undefined, {}].map(v => ({ rel: null, nonString: true, out: PR.checkRel(v) })));
    const paths = [];
    const segs = ['C:', 'Users', 'très long dossier', 'x'.repeat(30), 'y'.repeat(60), 'z'.repeat(100), 'é'.repeat(50)];
    for (let i = 0; i < 80; i++) {
      let p = rnd() < 0.2 ? '\\\\server\\share' : rnd() < 0.15 ? '\\\\?\\C:\\x' : rnd() < 0.1 ? '//host/share' : pick(['C:', 'c:', 'D:/', '/home', 'C']) ;
      const k = int(0, 9); for (let j = 0; j < k; j++) p += pick(['\\', '/']) + pick(segs);
      for (const pl of plats) paths.push({ path: p, platform: pl, length: PR.checkLength(p, pl), long: PR.longPath(p, pl) });
    }
    for (const len of [0, 1, 238, 239, 240, 241, 258, 259, 260, 261, 300]) { const p = 'C:\\' + 'a'.repeat(Math.max(0, len - 3)); paths.push({ path: p, platform: 'win32', length: PR.checkLength(p, 'win32'), long: PR.longPath(p, 'win32') }); const q = '\\\\s\\' + 'a'.repeat(Math.max(0, len - 4)); paths.push({ path: q, platform: 'win32', length: PR.checkLength(q, 'win32'), long: PR.longPath(q, 'win32') }); const e = 'é'.repeat(len); paths.push({ path: e, platform: 'win32', length: PR.checkLength(e, 'win32'), long: PR.longPath(e, 'win32') }); }
    // NFC alone, as the names use it: marks of one class after a base (no reordering), Hangul jamo, composed bases with a mark
    const nfc = [];
    const bases = 'aeiouyAEIOUYnNcCsSzZ\u00e9\u00fc\u00f1\u01d8Ωο'.split(''), ms = ['\u0300', '\u0301', '\u0302', '\u0303', '\u0308', '\u030a', '\u030c'];
    for (let i = 0; i < 150; i++) { const s = Array.from({ length: int(1, 5) }, () => pick(bases) + (rnd() < 0.7 ? pick(ms) : '') + (rnd() < 0.2 ? pick(ms) : '')).join('') + pick(['', '\u1100\u1161', '\u1100\u1161\u11a8', '\ud55c', '\u1112\u1161\u11ab']); nfc.push({ text: s, out: s.normalize('NFC') }); }
    write('tests/fixtures/parity-formats-misc-pathrules.json', { sanitise, check, safe, key, app, nulls, rels: relOut, paths, nfc, consts: { SIDECAR: PR.SIDECAR, TEMP_PREFIX: PR.TEMP_PREFIX, SKIP_DIRS: Array.from(PR.SKIP_DIRS) } });
  }
};
