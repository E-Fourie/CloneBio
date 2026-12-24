'use strict';
// explain, benchreport, onboarding, examples, protocol, scripting, i18n, diagnostic: one file each, in scripts/parity/figures/text-<name>.js.
const fs = require('node:fs');
const path = require('node:path');
module.exports = function (ctx) {
  for (const p of ['explain', 'benchreport', 'onboarding', 'protocol', 'scripting', 'i18n', 'diagnostic']) {
    const f = path.join(__dirname, 'text-' + p + '.js');
    if (fs.existsSync(f)) require(f)(ctx);
  }
};
