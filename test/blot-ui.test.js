// The two tabs reach the new core modules and every control they wire exists in their templates. Spec W1-06, section 4.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const root = path.join(__dirname, '..', 'app');
const html = fs.readFileSync(path.join(root, 'index.html'), 'utf8');
const read = f => fs.readFileSync(path.join(root, 'js', 'views', f), 'utf8');

test('index.html loads the new core modules in dependency order, before the tabs', () => {
  const order = ['hash', 'blot', 'sizecal', 'ladders', 'cellstats', 'calc'].map(n => html.indexOf('js/core/' + n + '.js'));
  assert.ok(order.every(i => i > 0), 'all present: ' + order);
  assert.deepStrictEqual(order.slice().sort((a, b) => a - b), order, 'hash before blot, and so on');
  assert.ok(html.indexOf('js/core/gel-image.js') < html.indexOf('js/core/ladders.js'), 'ladders reads the lists in gel-image.js');
  assert.ok(order[5] < html.indexOf('js/views/gel-image-tab.js') && order[5] < html.indexOf('js/views/cellcount-tab.js'));
});

test('every gel image control wired for the new features exists in the template', () => {
  const src = read('gel-image-tab.js'), tpl = src.slice(src.indexOf('const TEMPLATE'), src.indexOf('`;', src.indexOf('const TEMPLATE')));
  const ids = ['orig-note', 'editlog', 'sel-bg', 'bg-const', 'n-bgval', 'sel-bits', 'b-sens', 'sens', 'sel-model', 'sel-nmode', 'n-ntarget', 'n-nctl', 'nctl-box', 'sel-nref', 'n-ncal', 't-nloads', 'th-rel'];
  for (const id of ids) {
    assert.ok(tpl.includes('id="gi-' + id + '"'), id + ' is in the template');
    assert.ok(src.includes("$('" + id + "')") || src.includes("'" + id + "'"), id + ' is used');
  }
});

test('the gel image tab never passes display settings to a measurement', () => {
  const src = read('gel-image-tab.js');
  for (const m of src.match(/Q\.(quantify|saturation)\([^;]*;/g) || []) assert.ok(!/black|white|gamma|invert/.test(m), m);
  assert.ok(/CB\.blot\.integrity/.test(src) && /createEditLog/.test(src) && /provenance\(/.test(src));
});

test('every cell counter control wired for the new features exists in the template, and the chamber list is the core one', () => {
  const src = read('cellcount-tab.js');
  for (const k of ['depth', 'side', 'dilution', 'area', 'density', 'finalml', 'chamber']) assert.ok(src.includes('data-c="' + k + '"'), k);
  assert.ok(src.includes('CB.cellstats.chambers'));
  assert.ok(!/ul: 0\.1|ul: 0\.00625/.test(src), 'no second copy of the chamber volumes');
  assert.ok(/placeholder="required"/.test(src), 'dilution is asked for, not defaulted');
});
