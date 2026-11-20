// The inventory of a folder (Wave 2 slice C, L5): what the sequence files of the open folder hold and where each tube is kept, filtered and saved as CSV.
//
//   V.openInventory({ roots: [{ rootId, name }], run(rootId, { limit }) -> Promise<{ entries, scanned, unreadable, capped, limit }>, saveText(name, text) })
// Each file is read once, by the desktop, when this window opens; nothing is stored. A file's location is the qualifier /clonebio_location on its source
// feature: set it with the feature editor and it stays in the file. The dialog is built when asked for and removed after (class `keys`, as the record picker).
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = n => CloneBio.numfmt.format(n);

  function openInventory(o) {
    const dlg = document.createElement('dialog');
    dlg.className = 'keys'; dlg.id = 'dlg-inventory'; dlg.setAttribute('aria-label', 'Inventory of the files in this folder');
    dlg.style.maxWidth = '960px'; dlg.style.width = '92vw';
    dlg.innerHTML = '<h2>Inventory</h2><p class="cl-help">What the sequence files in this folder hold. Each file is read once, now, on this computer; nothing is stored. Where a tube is kept is read from the file: set it with the feature editor on the source feature, as the qualifier <code>clonebio_location</code>, so it stays with the file.</p>' +
      '<div class="cl-grid"><label>Name, notes or feature<input class="wb-search" type="search" data-f="text" aria-label="Filter by name, notes or feature name"></label>' +
      '<label>Feature type or name<input class="wb-search" type="search" data-f="feature" placeholder="e.g. CDS or GFP" aria-label="Filter by feature type or name"></label>' +
      '<label>Location<input class="wb-search" type="search" data-f="location" placeholder="e.g. freezer 2" aria-label="Filter by location"></label></div>' +
      '<p class="cl-help inv-status" aria-live="polite">Reading the files…</p><div class="wb-table-wrap inv-table" style="max-height:48vh;overflow:auto"></div>' +
      '<div class="row"><button type="button" data-act="csv" disabled>Save the shown files as CSV</button>' + (o.saveSvg ? '<button type="button" data-act="labels" disabled title="A sheet of tube labels, each with a QR code of the sequence\'s identifier (its name when it has none), the name and the place. Print it at 100 percent.">Save QR labels (SVG)</button>' : '') + '<button type="button" class="primary" data-act="close">Close</button></div>';
    const q = s => dlg.querySelector(s), status = q('.inv-status'), table = q('.inv-table'), csvBtn = q('[data-act=csv]'), labelBtn = q('[data-act=labels]');
    let all = [], notes = '';
    const filtered = () => CB.inventory.filter(all, { text: q('[data-f=text]').value, feature: q('[data-f=feature]').value, location: q('[data-f=location]').value });
    function draw() {
      const shown = filtered(), part = shown.slice(0, 500);
      table.innerHTML = part.length ? '<table class="wb-table"><thead><tr><th>File</th><th>Name</th><th>Length</th><th>Form</th><th>Location</th><th>Features</th><th>Notes</th></tr></thead><tbody>' + part.map(e => '<tr><td>' + esc(e.file) + '</td><td>' + esc(e.name) + '</td><td>' + fmt(e.length) + (e.molecule === 'protein' ? ' aa' : ' bp') + '</td><td>' + esc(e.topology || e.molecule) + '</td><td>' + esc(e.location) + '</td><td>' + esc(Object.keys(e.featureTypes).sort().map(k => k + ' ' + e.featureTypes[k]).join(', ')) + '</td><td>' + esc(e.notes) + '</td></tr>').join('') + '</tbody></table>' : '<p class="cl-help">No file matches.</p>';
      status.textContent = fmt(shown.length) + ' of ' + fmt(all.length) + ' files shown' + (shown.length > part.length ? ' (the first 500 are listed; the CSV has all of them)' : '') + '. ' + notes;
      csvBtn.disabled = !shown.length;
      if (labelBtn) labelBtn.disabled = !shown.length;
    }
    return new Promise(resolve => {
      let done = false;
      const finish = () => { if (done) return; done = true; dlg.close(); setTimeout(() => dlg.remove(), 150); resolve(); };
      dlg.addEventListener('cancel', e => { e.preventDefault(); finish(); });
      dlg.addEventListener('input', e => { if (e.target.dataset.f) draw(); });
      dlg.addEventListener('click', e => {
        const a = e.target.dataset && e.target.dataset.act;
        if (a === 'close') finish();
        else if (a === 'csv') o.saveText('inventory', CB.inventory.toCsv(filtered()));
        else if (a === 'labels') {
          const sheet = CB.inventory.toLabelSheet(filtered().slice(0, 600));
          if (!sheet.count) { status.textContent = 'None of the shown files has an identifier or a name to put in a code.'; return; }
          o.saveSvg('qr-labels', new TextEncoder().encode(sheet.svg));
          status.textContent = fmt(sheet.count) + ' label' + (sheet.count === 1 ? '' : 's') + ' saved' + (sheet.skipped ? ' (' + fmt(sheet.skipped) + ' left out: nothing to put in a code)' : '') + (filtered().length > 600 ? '. The first 600 shown files were used.' : '') + '.';
        }
      });
      document.body.appendChild(dlg); dlg.showModal(); q('[data-f=text]').focus();
      (async () => {
        let scanned = 0, bad = 0, capped = false, limit = 0, unavailable = false;
        for (const r of o.roots) {
          try {
            const res = await o.run(r.rootId, {});
            if (res.unavailable) unavailable = true;
            const prefix = o.roots.length > 1 ? r.name + '/' : '';
            for (const e of res.entries) all.push(Object.assign({}, e, { file: prefix + e.file }));
            scanned += res.scanned; bad += res.unreadable.length; capped = capped || res.capped; limit = res.limit;
          } catch (_) { bad++; }
        }
        notes = unavailable ? 'The inventory needs the desktop app.' : (bad ? fmt(bad) + ' file' + (bad === 1 ? '' : 's') + ' could not be read and ' + (bad === 1 ? 'is' : 'are') + ' not listed. ' : '') + (capped ? 'Only the first ' + fmt(limit) + ' files were read; the folder holds more.' : fmt(scanned) + ' files read.');
        draw();
      })();
    });
  }
  V.openInventory = openInventory;
})(self);
