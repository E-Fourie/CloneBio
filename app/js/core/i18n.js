// @ts-check
// Localisation framework (Wave 3 slice D, G11): a message catalogue loader and a pseudo-locale for testing. Nothing here translates the interface.
//
//   const I = CloneBio.i18n;
//   const cat = I.createCatalogue({ en: { locale, messages }, fr: { ... } }, { fallback: 'en' });
//   cat.setLocale('fr');  cat.t('key', { n: 3 })   the message with {placeholders} filled; key_one / key_other chosen by Intl.PluralRules for params.n;
//                                                  a key missing everywhere comes back as the key in square brackets and is listed by cat.missing()
//   I.placeholders(text)         -> ['n', ...] the names used in a message
//   I.pseudo(text)               -> the text with every letter replaced by an accented one, padded about 40% longer and wrapped in ⟦ ⟧; {placeholders} untouched
//   I.pseudoCatalogue(source)    -> { locale: 'en-XA', messages } for a whole catalogue
//   I.lint(source, other)        -> [problems]: keys missing from other, extra keys, and placeholders that differ from the source's
// The pseudo-locale exists so that a test (and a person) can see text that was typed into code instead of coming from the catalogue, and text that is
// too long for its place. The accents map is plain Latin-1 letters; the 40% growth is a stated test setting, not a measured figure for any language.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).i18n = api;
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';
  /** @type {any} */
  const I = {};
  const FROM = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ', TO = 'áƀçďéƒğħíĵķĺɱñóƥɋŕšţúʋŵẋýžÁƁÇĎÉƑĞĦÍĴĶĹṀÑÓƤɊŔŠŢÚƲŴẊÝŽ';
  I.GROWTH = 0.4;
  I.placeholders = function (/** @type {string} */ text) { return [...new Set([...String(text).matchAll(/\{(\w+)\}/g)].map(m => m[1]))].sort(); };
  I.pseudo = function (/** @type {string} */ text) {
    const parts = String(text).split(/(\{\w+\})/);
    let letters = 0, out = parts.map(p => {
      if (/^\{\w+\}$/.test(p)) return p;
      return p.replace(/[A-Za-z]/g, c => { letters++; return TO[FROM.indexOf(c)]; });
    }).join('');
    const pad = '·'.repeat(Math.ceil(letters * I.GROWTH));
    return '⟦' + out + pad + '⟧';
  };
  I.pseudoCatalogue = function (/** @type {any} */ source) {
    /** @type {any} */ const messages = {};
    for (const k of Object.keys(source.messages)) messages[k] = I.pseudo(source.messages[k]);
    return { locale: 'en-XA', messages };
  };
  I.lint = function (/** @type {any} */ source, /** @type {any} */ other) {
    const problems = [];
    for (const k of Object.keys(source.messages)) {
      if (!(k in other.messages)) { problems.push('missing: ' + k); continue; }
      if (I.placeholders(source.messages[k]).join() !== I.placeholders(other.messages[k]).join()) problems.push('placeholders differ: ' + k);
    }
    for (const k of Object.keys(other.messages)) if (!(k in source.messages)) problems.push('extra: ' + k);
    return problems;
  };
  I.createCatalogue = function (/** @type {any} */ catalogues, /** @type {any} */ opts) {
    const fallback = (opts && opts.fallback) || 'en';
    let current = fallback;
    /** @type {Set<string>} */ const missing = new Set();
    const fill = (/** @type {string} */ s, /** @type {any} */ params) => s.replace(/\{(\w+)\}/g, (m, n) => (params && params[n] !== undefined ? String(params[n]) : m));
    const lookup = (/** @type {string} */ key) => { for (const l of [current, fallback]) { const c = catalogues[l]; if (c && c.messages && key in c.messages) return c.messages[key]; } return null; };
    return {
      setLocale(/** @type {string} */ l) { current = catalogues[l] ? l : fallback; return current; },
      locale() { return current; },
      t(/** @type {string} */ key, /** @type {any} */ params) {
        let k = key;
        if (params && typeof params.n === 'number') {
          let cat = 'other'; try { cat = new Intl.PluralRules(current.replace('en-XA', 'en')).select(params.n); } catch (e) { /* keep other */ }
          const pk = key + '_' + (lookup(key + '_' + cat) !== null ? cat : 'other'); if (lookup(pk) !== null) k = pk;
        }
        const m = lookup(k);
        if (m === null) { missing.add(key); return '[' + key + ']'; }
        return fill(m, params);
      },
      missing() { return [...missing].sort(); }
    };
  };
  return I;
});
