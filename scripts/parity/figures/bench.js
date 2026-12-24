'use strict';
// qr, explain, benchreport, onboarding, examples, protocol, scripting, i18n, diagnostic.
module.exports = function (ctx) {
  require('./qr.js')(ctx);
  require('./text.js')(ctx);
};
