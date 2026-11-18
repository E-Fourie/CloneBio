// The message catalogue (Wave 3 slice D, G11): the English text of messages that more than one place shows. The interface itself is NOT translated
// and not moved here; this is the framework and the first few messages, so that a later translation has somewhere to go.
//
// A message is a string with {name} placeholders. A message with a count has two entries, key_one and key_other (Intl.PluralRules picks one).
// core/i18n.js loads catalogues, falls back to English and builds the pseudo-locale used by the test.
(function (root) {
  const data = {
    locale: 'en',
    messages: {
      'num.invalid': 'This is not a number: {text}.',
      'num.ambiguous': '"{text}" could be a thousand or a decimal. Type it with a decimal point or comma and no grouping.',
      'num.needed': '{field} needs a number.',
      'fit.points_one': '{n} point',
      'fit.points_other': '{n} points',
      'fit.tooFew': 'A fit with {params} parameters needs at least {need} points; there are {n}.'
    }
  };
  if (typeof module === 'object' && module.exports) module.exports = data;
  else (root.CloneBioData = root.CloneBioData || {}).messagesEn = data;
})(typeof self !== 'undefined' ? self : this);
