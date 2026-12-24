// The data tables the cloning group needs, as JSON the Rust includes at build time.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

module.exports = ({ write, root, req }) => {
  const dataDir = path.join(root, 'app', 'js', 'data');

  // ligation counts: four 256 x 256 matrices (one per enzyme) in the order of `order`
  const lig = require(path.join(dataDir, 'ligation-data.js'));
  const order = Object.keys(lig.counts);
  const sets = {};
  for (const id of Object.keys(lig.sets)) {
    const d = lig.sets[id];
    sets[id] = { meta: d.meta, matrix: order.map(x => order.map(y => d.counts[x][y])) };
  }
  write('data/ligation.json', { order, model: lig.model, list: lig.list, sets });

  write('data/recombinase.json', require(path.join(dataDir, 'recombinase-data.js')));

  write('data/gel-ladders.json', req('gel').LADDERS);

  // enzyme-sets.js is a browser file that hangs its table on window
  const sandbox = { window: {} };
  vm.runInNewContext(fs.readFileSync(path.join(dataDir, 'enzyme-sets.js'), 'utf8'), sandbox);
  write('data/enzyme-sets.json', sandbox.window.CloneBioData.enzymeSets);
};
