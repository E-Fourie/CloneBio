// The record picker (Wave 2 slice A, S14): a file with many records is not opened as many tabs at once. A window lists the records, the person
// ticks the ones to open, and for one long record may open only a stretch of it.
//
//   V.askRecords({ fileName, records: [{ name, length }], title?, help?, action?, allTicked? }) -> Promise<{ indices: [number], window: { from, to } | null } | null>
//
// `window.from` and `window.to` are 0-based and half open. The dialog is built when asked for and removed after, in the style of the other dialogs
// (class `keys`, rows of `wb-check` labels, `wb-search` fields, `primary` for the main button).
(function (root) {
  const V = (root.CloneBio.views = root.CloneBio.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = n => CloneBio.numfmt.format(n);
  const LONG = 1000000;

  function askRecords(o) {
    const dlg = document.createElement('dialog');
    dlg.className = 'keys';
    dlg.id = o.id || 'dlg-records';
    dlg.setAttribute('aria-label', o.title || 'Choose records to open');
    const recs = o.records;
    const title = o.title || 'Choose what to open', action = o.action || 'Open';
    dlg.innerHTML = '<h2>' + esc(title) + '</h2><p class="cl-help">' + (o.help ? esc(o.help) : esc(o.fileName) + ' holds ' + fmt(recs.length) + ' records. Tick the ones to open; each opens in its own tab.') + '</p>' +
      '<div class="cl-grid"><label>Find<input class="wb-search" type="search" data-f="find" aria-label="Find a record by name"></label></div>' +
      '<div class="rp-list" role="group" aria-label="Records" style="max-height:40vh;overflow:auto;margin:8px 0"></div>' +
      '<p class="cl-help rp-count" aria-live="polite"></p>' +
      '<div class="rp-window" hidden><p class="cl-help">This record is long. You can open only a stretch of it; features are cut at the edges.</p>' +
      '<div class="cl-grid"><label>From base<input class="wb-search" type="number" min="1" data-f="from" value="1"></label><label>To base<input class="wb-search" type="number" min="1" data-f="to"></label></div>' +
      '<label class="wb-check"><input type="checkbox" data-f="usewin"> Open only this stretch</label></div>' +
      '<div class="row"><button type="button" data-act="all">Tick all shown</button><button type="button" data-act="none">Clear</button><button type="button" data-act="cancel">Cancel</button><button type="button" class="primary" data-act="open">' + esc(action) + '</button></div>';
    const q = s => dlg.querySelector(s), list = q('.rp-list'), count = q('.rp-count'), win = q('.rp-window'), openBtn = q('[data-act=open]');
    const ticked = new Set(o.allTicked ? recs.map((r, i) => i) : [0]);
    let shown = [];
    function draw() {
      const needle = q('[data-f=find]').value.trim().toLowerCase();
      shown = recs.map((r, i) => i).filter(i => !needle || recs[i].name.toLowerCase().includes(needle));
      const part = shown.slice(0, 500);
      list.innerHTML = part.map(i => '<label class="wb-check"><input type="checkbox" data-i="' + i + '"' + (ticked.has(i) ? ' checked' : '') + '> ' + esc(recs[i].name) + ' <span class="cl-help">' + (recs[i].length ? fmt(recs[i].length) + ' bases' : '') + '</span></label>').join('') + (shown.length > part.length ? '<p class="cl-help">…and ' + fmt(shown.length - part.length) + ' more; use Find to narrow the list.</p>' : '');
      sync();
    }
    function sync() {
      count.textContent = ticked.size + (ticked.size === 1 ? ' record ticked' : ' records ticked') + (ticked.size > 20 ? '; opening many tabs at once can be slow' : '');
      openBtn.disabled = !ticked.size;
      const one = ticked.size === 1 ? recs[[...ticked][0]] : null;
      win.hidden = !(one && one.length > LONG);
      if (one && one.length > LONG && !q('[data-f=to]').value) q('[data-f=to]').value = Math.min(one.length, LONG);
    }
    return new Promise(resolve => {
      let done = false;
      const finish = v => { if (done) return; done = true; dlg.close(); setTimeout(() => dlg.remove(), 150); resolve(v); };       // the pop-up window's own close handling runs after close(), so the element is taken away a moment later
      dlg.addEventListener('cancel', e => { e.preventDefault(); finish(null); });
      dlg.addEventListener('input', e => { if (e.target.dataset.f === 'find') draw(); });
      dlg.addEventListener('change', e => { const i = e.target.dataset.i; if (i != null) { if (e.target.checked) ticked.add(Number(i)); else ticked.delete(Number(i)); sync(); } });
      dlg.addEventListener('click', e => {
        const a = e.target.dataset && e.target.dataset.act;
        if (a === 'cancel') finish(null);
        else if (a === 'all') { shown.slice(0, 500).forEach(i => ticked.add(i)); draw(); }
        else if (a === 'none') { ticked.clear(); draw(); }
        else if (a === 'open' && ticked.size) {
          const indices = [...ticked].sort((x, y) => x - y);
          let window = null;
          if (!win.hidden && q('[data-f=usewin]').checked) {
            const one = recs[indices[0]], from = Math.floor(CloneBio.numfmt.fromInput(q('[data-f=from]'))), to = Math.floor(CloneBio.numfmt.fromInput(q('[data-f=to]')));
            if (from >= 1 && to >= from && to <= one.length) window = { from: from - 1, to };
            else { count.textContent = 'The stretch must lie between base 1 and base ' + fmt(one.length) + ', with the end not before the start.'; return; }
          }
          finish({ indices, window });
        }
      });
      document.body.appendChild(dlg);
      draw();
      dlg.showModal();
      list.querySelector('input') && list.querySelector('input').focus();
    });
  }

  // The question for a sequence too short to tell DNA from protein (spec: ask, never silently decide).
  //   V.askMolecule({ name, letters, fileName }) -> Promise<'DNA' | 'protein' | null>      null when closed with Escape (the guess then stays, with its note)
  function askMolecule(o) {
    const dlg = document.createElement('dialog');
    dlg.className = 'keys';
    dlg.id = 'dlg-molecule';
    dlg.setAttribute('aria-label', 'DNA or protein?');
    const shown = String(o.letters || '').slice(0, 60);
    dlg.innerHTML = '<h2>Is this DNA or protein?</h2><p class="cl-help">' + esc(o.name) + (o.fileName && o.fileName !== o.name ? ' (from ' + esc(o.fileName) + ')' : '') + ' is too short to tell: <span class="mono">' + esc(shown) + '</span>' + (String(o.letters || '').length > 60 ? '…' : '') + '</p>' +
      '<div class="row"><button type="button" data-act="DNA" class="primary">DNA</button><button type="button" data-act="protein">Protein</button></div>';
    return new Promise(resolve => {
      let done = false;
      const finish = v => { if (done) return; done = true; dlg.close(); setTimeout(() => dlg.remove(), 150); resolve(v); };
      dlg.addEventListener('cancel', e => { e.preventDefault(); finish(null); });
      dlg.addEventListener('click', e => { const a = e.target.dataset && e.target.dataset.act; if (a === 'DNA' || a === 'protein') finish(a); });
      document.body.appendChild(dlg);
      dlg.showModal();
      dlg.querySelector('[data-act=DNA]').focus();
    });
  }

  V.askRecords = askRecords;
  V.askMolecule = askMolecule;
})(typeof self !== 'undefined' ? self : this);
