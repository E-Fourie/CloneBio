// Parity fixtures for the cloning group: cloning, assembly, recombinase, fidelity, gel, gelmw, sizecal, blot, ladders, enzymelists.
// Run through scripts/rust-parity-gen.js. Writes data/*.json (the tables these modules need) and tests/fixtures/parity-cloning-*.json.
// Every case records the JS answer, or { threw: message } when the JS throws, so the Rust has to fail with the same words.
// The work is split over scripts/parity/cloning/*.js (a folder, so the generator does not take them for groups of their own).
'use strict';
const path = require('node:path');

module.exports = ctx => {
  const run = f => { try { return f(); } catch (e) { return { threw: e.message }; } };
  const req = n => require(path.join(ctx.core, n + '.js'));
  const full = Object.assign({}, ctx, { req, run });
  for (const part of ['data', 'misc', 'fidelity', 'recombinase', 'blot', 'assembly', 'cloning', 'gelmw']) require('./cloning/' + part + '.js')(full);
};
