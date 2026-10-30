// The folder pane: a list of the sequence files in a folder, beside the tabs. Clicking a file opens it in a tab.
//
//   const p = CloneBio.folderPane(aside, { onOpen(entry, folder), onClose(), isOpen(entry, folder) -> bool, onContext(entry, folder, x, y) });
//   p.show(folder)   folder as returned by CloneBioHost.openFolder()
//   p.refreshMarks() redraw which files are open
(function (root) {
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  function folderPane(aside, options) {
    let folder = null, filter = '';
    aside.innerHTML = '<div class="fp-head"><strong class="fp-name"></strong><button type="button" class="fp-btn" data-fp="refresh" title="Look for new files" aria-label="Refresh the folder">↻</button><button type="button" class="fp-btn" data-fp="close" title="Close the folder" aria-label="Close the folder">×</button></div>' +
      '<input type="search" class="wb-search fp-search" placeholder="Find a file…" aria-label="Find a file in this folder"><div class="fp-list" role="listbox" aria-label="Files in the folder"></div><div class="fp-foot"></div>';
    const nameEl = aside.querySelector('.fp-name'), list = aside.querySelector('.fp-list'), foot = aside.querySelector('.fp-foot'), search = aside.querySelector('.fp-search');

    function draw() {
      if (!folder) return;
      nameEl.textContent = folder.name; nameEl.title = folder.path || folder.name;
      const q = filter.trim().toLowerCase();
      const shown = folder.entries.map((e, i) => ({ e, i })).filter(x => !q || x.e.rel.toLowerCase().includes(q));
      let html = '', lastDir = null;
      for (const { e, i } of shown) {
        const dir = e.rel.includes('/') || e.rel.includes('\\') ? e.rel.replace(/[\\/][^\\/]*$/, '') : '';
        if (dir !== lastDir) { if (dir) html += '<div class="fp-dir">' + esc(dir) + '</div>'; lastDir = dir; }
        html += '<button type="button" class="fp-file' + (options.isOpen && options.isOpen(e, folder) ? ' open' : '') + (dir ? ' nested' : '') + '" role="option" data-i="' + i + '" title="' + esc(e.rel) + '">' + esc(e.name) + '</button>';
      }
      list.innerHTML = html || '<p class="fp-none">' + (folder.entries.length ? 'No file matches.' : 'No sequence files in this folder.') + '</p>';
      foot.textContent = folder.entries.length + ' file' + (folder.entries.length === 1 ? '' : 's') + (folder.truncated ? ' (more not shown)' : '');
    }

    aside.addEventListener('click', async e => {
      const f = e.target.closest('.fp-file'), b = e.target.closest('[data-fp]');
      if (f && folder) options.onOpen(folder.entries[Number(f.dataset.i)], folder);
      else if (b && b.dataset.fp === 'close') options.onClose();
      else if (b && b.dataset.fp === 'refresh' && folder) { const next = await folder.refresh(); if (next) { folder = next; draw(); } }
    });
    // right-click a file for more than "open"
    aside.addEventListener('contextmenu', e => {
      const f = e.target.closest('.fp-file');
      if (!f || !folder || !options.onContext) return;
      e.preventDefault();
      options.onContext(folder.entries[Number(f.dataset.i)], folder, e.clientX, e.clientY);
    });
    aside.addEventListener('keydown', e => {
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      const items = [...list.querySelectorAll('.fp-file')], at = items.indexOf(document.activeElement);
      if (!items.length) return;
      e.preventDefault();
      items[Math.max(0, Math.min(items.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1)))].focus();
    });
    search.addEventListener('input', () => { filter = search.value; draw(); });

    return {
      show(f) { folder = f; filter = ''; search.value = ''; draw(); },
      refreshMarks() { draw(); }
    };
  }

  root.CloneBio.folderPane = folderPane;
})(self);
