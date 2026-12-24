'use strict';
// i18n: placeholders, pseudo, pseudoCatalogue, lint, catalogue lookups and the plural categories Intl.PluralRules gives.
module.exports = function ({ write, makeRng, load }) {
  const I = load('i18n');
  const { rnd, int, pick } = makeRng(0xf16a14);
  const out = { placeholders: [], pseudo: [], pseudoCatalogue: [], lint: [], plurals: [], catalogue: [], growth: I.GROWTH };
  const bits = ['Hello', ' {name} ', '{n} items', '{ n }', '{}', '{a_b1}', 'x{y}z{y}', '{Z}{a}', 'Ünï', 'cut {n', 'n}', '{{x}}', '', ' ', 'ABC xyz', '5\' end', '{n}{n}', '日本 {n}', '😀{p}😀', '{a-b}'];
  const text = () => Array.from({ length: int(0, 4) }, () => pick(bits)).join(pick(['', ' ', ', ']));
  for (let i = 0; i < 80; i++) { const t = text(); out.placeholders.push({ t, out: I.placeholders(t) }); out.pseudo.push({ t, out: I.pseudo(t) }); }
  const cat = (extra) => { const m = {}; for (let i = 0, n = int(0, 6); i < n; i++) m[pick(['a', 'b.c', 'save', 'cut_one', 'cut_other', '2', '10', '1', 'zz', 'k' + i])] = text(); return Object.assign({ locale: 'en', messages: m }, extra); };
  for (let i = 0; i < 25; i++) {
    const a = cat(), b = rnd() < 0.5 ? { locale: 'fr', messages: Object.assign({}, a.messages) } : cat();
    if (rnd() < 0.6) for (const k of Object.keys(b.messages)) if (rnd() < 0.4) b.messages[k] = text();
    if (rnd() < 0.3) delete b.messages[Object.keys(b.messages)[0]];
    out.pseudoCatalogue.push({ source: a, out: I.pseudoCatalogue(a) });
    out.lint.push({ source: a, other: b, out: I.lint(a, b) });
  }
  // plural categories by Intl.PluralRules, for the languages written out in Rust, over whole numbers and fractions
  const langs = ['en', 'en-GB', 'en-XA', 'de', 'de-AT', 'nl', 'sv', 'da', 'nb', 'fi', 'et', 'it', 'es', 'es-MX', 'pt', 'pt-PT', 'fr', 'fr-CA', 'ca', 'ja', 'zh', 'zh-Hans-CN', 'ko', 'vi', 'th', 'id', 'ms', 'ru', 'uk', 'pl', 'cs', 'sk', 'bad_tag', 'e', ''];
  const nums = [0, 1, 2, 3, 4, 5, 10, 11, 12, 13, 14, 15, 21, 22, 25, 31, 100, 101, 102, 111, 112, 1000, 1000000, 2000000, 1e9, 1e15, 0.5, 1.5, 2.5, 0.1, 21.5, 1.0000001, 0.0001, 1e-7, -1, -2, -0.5, NaN, Infinity, 1.1, 5.25, 100.5];
  for (const l of langs) for (const n of nums) {
    let cat; try { cat = new Intl.PluralRules(l.replace('en-XA', 'en')).select(n); } catch (e) { cat = 'other'; }
    out.plurals.push({ l, n: Number.isFinite(n) ? n : String(n), cat });
  }
  // catalogue lookups
  const sources = {
    en: { locale: 'en', messages: { hi: 'Hello {name}', cut_one: '{n} cut', cut_other: '{n} cuts', only_other_other: 'x {n}', bare: 'bare {n} {n} {z}', nul: null, 'k.1': 'v' } },
    fr: { locale: 'fr', messages: { hi: 'Bonjour {name}', cut_one: '{n} coupe', cut_many: '{n} de coupes', cut_other: '{n} coupes', fr_only: 'seul' } },
    'en-XA': I.pseudoCatalogue({ messages: { hi: 'Hello {name}', cut_one: '{n} cut', cut_other: '{n} cuts' } })
  };
  const keys = ['hi', 'cut', 'only_other', 'bare', 'nul', 'fr_only', 'absent', 'k.1', 'cut_one', 'ünï'];
  const prm = [undefined, {}, { name: 'Ada' }, { n: 1 }, { n: 2 }, { n: 0 }, { n: 1.5 }, { n: '1' }, { n: 1000000, name: 'M' }, { n: null }, { name: null }, { name: 0, n: 3 }, { name: false }, { n: -1 }];
  for (const [fallback, locales] of [[undefined, ['en', 'fr', 'de', 'en-XA']], ['fr', ['fr', 'en', 'xx']], ['', ['fr']]]) {
    const c = I.createCatalogue(sources, fallback === undefined ? undefined : { fallback });
    const steps = [];
    for (const l of locales) {
      steps.push({ op: 'setLocale', l, out: c.setLocale(l) });
      steps.push({ op: 'locale', out: c.locale() });
      for (const k of keys) for (const p of prm) steps.push({ op: 't', k, p: p === undefined ? null : p, out: c.t(k, p) });
      steps.push({ op: 'missing', out: c.missing() });
    }
    out.catalogue.push({ sources, fallback: fallback === undefined ? null : fallback, steps });
  }
  write('tests/fixtures/parity-figures-i18n.json', out);
};
