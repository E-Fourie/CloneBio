// The accessibility audit of the running app (Wave 2 slice C, G7.2 ): every tool is opened in turn and the automatic checks of test/e2e/a11y-checks.js are run in the
// page (see docs/ACCESSIBILITY.md for the rules A1 to A9). The findings are counted per tool and printed. A finding that is not on the reviewed list below fails the run,
// so the list can only shrink: when a finding is fixed, delete its line. With A11Y_PRINT=1 every finding is printed in the form the list uses.
const fs = require('node:fs');
const path = require('node:path');
const checks = require('../a11y-checks.js');
const PLASMID = path.join(__dirname, '..', '..', 'golden', 'seq', 'small-circular.gb');

// Reviewed findings: 'rule where' keys that are known and not yet fixed. Each is a real gap, listed in docs/ACCESSIBILITY.md section 4.
const KNOWN = [
  'A2 canvas.gel-canvas',        // Simulate Gel draws the gel on a canvas with no name (gel-view.js; the gel tab is being reworked by another change)
  'A7 #map-sel',                 // map-view.js writes the id map-sel into every map it draws, so two open maps share it (it should be a class)
  'A9 table.wb-table'            // the dock tables (cuts, digest fragments, history, protein) have no caption or name of their own
];

module.exports = {
  phases: [
    async ctx => {
      const { run, sleep, waitFor, dialogs, assert, win } = ctx;
      const found = new Map();                                    // key -> { tools: Set, text }
      const audit = async tool => {
        const list = await run(checks.source);
        for (const f of list) { const k = f.rule + ' ' + f.where; if (!found.has(k)) found.set(k, { tools: new Set(), text: f.text }); found.get(k).tools.add(tool); }
        console.log('[a11y] ' + tool + ': ' + list.length + ' findings on screen');
      };
      const closeDialogs = () => run("document.querySelectorAll('dialog[open]').forEach(d => d.close())");
      const lang = await run("document.documentElement.getAttribute('lang')");
      assert.ok(lang, 'the page has a language');

      // a sequence, with each of its dock tabs
      dialogs.open = () => [PLASMID];
      await run("document.getElementById('btn-open').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      await sleep(800);
      await audit('sequence');
      for (const name of ['Cuts', 'Digest', 'Primers', 'Align', 'Features', 'History', 'Protein']) {
        await run(`(() => { const b = [...document.querySelectorAll('.wb-tab')].find(x => x.textContent.trim() === ${JSON.stringify(name)}); if (b) b.click(); })()`);
        await sleep(400);
        await audit('sequence: ' + name);
      }
      // the tools of the sidebar
      for (const [id, tool, ready] of [['btn-gel', 'Simulate Gel', '.gt'], ['btn-gelimg', 'Gel Image Editor', '#gi-viewport, .gi'], ['btn-cells', 'Cell Counter', '.cc'], ['btn-plate', 'Plate', '.pl'], ['btn-align', 'Alignment', '.al-tools, .pp'], ['btn-cloning', 'Cloning wizards', '.cl-grid, .pp']]) {
        await run(`document.getElementById(${JSON.stringify(id)}).click()`);
        await waitFor(`!!document.querySelector(${JSON.stringify(ready)})`);
        await sleep(500);
        await audit(tool);
      }
      ctx.win.webContents.send('menu', 'new-sanger');
      await waitFor("[...document.querySelectorAll('h2')].some(h => /Sanger reads/.test(h.textContent))");
      await sleep(300);
      await audit('Sanger reads');
      // the dialogs: settings, the user guide, the keyboard shortcuts
      for (const [id, tool] of [['btn-settings', 'Settings'], ['btn-help', 'User guide'], ['btn-keys', 'Keyboard shortcuts']]) {
        await run(`document.getElementById(${JSON.stringify(id)}).click()`);
        await sleep(600);
        const open = await run("document.querySelectorAll('dialog[open], [role=dialog]').length");
        if (open) await audit(tool); else console.log('[a11y] ' + tool + ': no dialog opened');
        await closeDialogs(); await sleep(200);
      }

      const keys = [...found.keys()].sort();
      if (process.env.A11Y_PRINT) for (const k of keys) console.log("  '" + k + "', // " + [...found.get(k).tools].join(', ') + ': ' + found.get(k).text);
      const unknown = keys.filter(k => !KNOWN.includes(k)), stale = KNOWN.filter(k => !found.has(k));
      console.log('[a11y] ' + keys.length + ' distinct findings; ' + unknown.length + ' not on the reviewed list; ' + stale.length + ' on the list no longer found');
      assert.deepStrictEqual(unknown, [], 'new accessibility findings (fix them, or review and list them):\n' + unknown.map(k => k + '  [' + [...found.get(k).tools].join(', ') + '] ' + found.get(k).text).join('\n'));
      assert.deepStrictEqual(stale, [], 'findings that are fixed: delete them from the reviewed list:\n' + stale.join('\n'));
    }
  ]
};
