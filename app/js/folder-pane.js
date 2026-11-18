// The folder pane: the sequence files of a bench's folders, beside the tabs. Folders open on demand and long lists come a page at a time,
// so a folder of tens of thousands of files never freezes the window. Clicking a file opens it in a tab.
//
//   const p = CloneBio.folderPane(aside, { onOpen(entry, model), onClose(), isOpen(entry, model) -> bool, onContext(entry, model, x, y), onLocate(root), onRemoveRoot(root) });
//   p.show(model)      model as made by CloneBioHost.folderModel (roots, list, details, find, read, ...)
//   p.refreshMarks()   redraw which files are open
//   An entry is { rootId, rel, name, path, kind: 'file' }.
(function (root) {
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  function folderPane(aside, options) {
    let model = null, filter = '', unsub = [], searchTimer = 0, searchSeq = 0, found = null, indexing = false;
    const dirs = new Map();               // 'rootId\0rel' -> { entries, next, open, loading }
    const info = new Map();               // 'rootId\0rel' -> details read from the file's start
    const dupRels = new Map();            // rootId -> Set of rel: files that carry the same identifier as another file (nothing in them is changed)
    const CONFLICT_TITLE = 'Looks like a copy left by a sync tool. Neither file is changed; File, Resolve Sync Conflict lets you compare and choose.';
    const DUP_TITLE = 'Same identifier as another file (a copy). Neither file is changed; saving the copy gives it an identifier of its own.';
    const isDup = (rootId, rel) => { const s = dupRels.get(rootId), d = info.get(K(rootId, rel)); return !!((s && s.has(rel)) || (d && d.dup && !s)); };
    aside.innerHTML = '<div class="fp-head"><strong class="fp-name"></strong><button type="button" class="fp-btn" data-fp="refresh" title="Look for new files" aria-label="Refresh the folder">↻</button><button type="button" class="fp-btn" data-fp="inventory" title="List what is in these files" aria-label="Inventory of the files in this folder">≣</button><button type="button" class="fp-btn" data-fp="close" title="Close the folder" aria-label="Close the folder">×</button></div>' +
      '<input type="search" class="wb-search fp-search" placeholder="Find a file…" aria-label="Find a file in this folder"><div class="fp-list" role="listbox" aria-label="Files in the folder"></div><div class="fp-foot"></div>';
    const nameEl = aside.querySelector('.fp-name'), list = aside.querySelector('.fp-list'), foot = aside.querySelector('.fp-foot'), search = aside.querySelector('.fp-search');
    const K = (rootId, rel) => rootId + '\u241f' + rel;
    const rootOf = id => model && model.roots.find(r => r.rootId === id);
    const pathOf = (r, rel) => r.path + (rel ? model.sep + rel.split('/').join(model.sep) : '');
    const entryOf = (rootId, e) => ({ rootId, rel: e.rel, name: e.name, path: pathOf(rootOf(rootId), e.rel), kind: e.kind || 'file' });
    const label = e => { const d = info.get(K(e.rootId, e.rel)); return d && d.len != null ? e.rel + ' · ' + CloneBio.numfmt.format(d.len) + (d.mol === 'protein' ? ' aa' : ' bp') : e.rel; };

    async function load(rootId, rel, more) {
      const key = K(rootId, rel);
      let d = dirs.get(key);
      if (!d) { d = { entries: [], next: null, open: true, loading: false }; dirs.set(key, d); }
      if (d.loading) return;
      d.loading = true;
      try {
        const r = await model.list(rootId, rel, more ? d.next : null);
        if (r && r.error) { if (r.stale && !more) { d.next = null; } d.error = r.error; d.entries = more ? d.entries : []; d.next = null; }
        else { d.error = null; d.entries = more ? d.entries.concat(r.entries) : r.entries; d.next = r.next; d.total = r.total; d.soft = r.soft; }
      } catch (_) { d.error = 'This folder could not be read.'; }
      d.loading = false;
      draw();
      const files = (d.entries || []).filter(e => e.kind === 'file' && !info.has(K(rootId, e.rel))).map(e => e.rel);
      for (let i = 0; i < files.length; i += 200) {
        const part = files.slice(i, i + 200);
        model.details(rootId, part).then(rows => { for (const x of rows || []) info.set(K(rootId, x.rel), x); decorate(); }).catch(() => {});
      }
    }
    // titles gain the length once the file starts have been read, without redrawing the list
    function decorate() {
      for (const b of list.querySelectorAll('.fp-file[data-key]')) {
        const [rid, rel] = b.dataset.key.split('\u241f');
        b.title = label({ rootId: rid, rel }) + (isDup(rid, rel) ? ' · same identifier as another file' : '');
        const badge = b.querySelector('.fp-dup:not(.fp-conflict)'), want = isDup(rid, rel);
        if (want && !badge) { const sp = document.createElement('span'); sp.className = 'fp-dup'; sp.title = DUP_TITLE; sp.textContent = ' \u2248'; b.appendChild(sp); }
        else if (!want && badge) badge.remove();
      }
    }

    const rowFile = (rootId, e, depth, i) => {
      const en = entryOf(rootId, e);
      const open = options.isOpen && options.isOpen(en, model);
      return '<button type="button" class="fp-file' + (open ? ' open' : '') + (depth ? ' nested' : '') + '" role="option" data-key="' + esc(K(rootId, e.rel)) + '" data-i="' + i + '" style="' + (depth > 1 ? 'padding-left:' + (8 + depth * 10) + 'px' : '') + '" title="' + esc(label(en)) + '">' + esc(e.name) + (e.cloudOnly ? ' <span class="fp-cloud" title="Stored online only: it is read when you open it">☁</span>' : '') + (isDup(rootId, e.rel) ? '<span class="fp-dup" title="' + esc(DUP_TITLE) + '"> \u2248</span>' : '') + (e.conflict ? '<span class="fp-dup fp-conflict" title="' + esc(CONFLICT_TITLE) + '"> \u21c4</span>' : '') + '</button>';
    };
    function tree(rootId, rel, depth, out, counter) {
      const d = dirs.get(K(rootId, rel));
      if (!d) return;
      if (d.error) { out.push('<p class="fp-none">' + esc(d.error) + '</p>'); return; }
      for (const e of d.entries) {
        if (e.kind === 'dir') {
          const sub = dirs.get(K(rootId, e.rel)), open = !!(sub && sub.open);
          out.push('<button type="button" class="fp-dir fp-dirbtn" data-dir="' + esc(K(rootId, e.rel)) + '" style="padding-left:' + (8 + depth * 10) + 'px" aria-expanded="' + open + '">' + (open ? '▾ ' : '▸ ') + esc(e.name) + '</button>');
          if (open) tree(rootId, e.rel, depth + 1, out, counter);
        } else { out.push(rowFile(rootId, e, depth, counter.n++)); counter.files++; }
      }
      if (d.next) out.push('<button type="button" class="fp-file fp-more" data-more="' + esc(K(rootId, rel)) + '">' + (d.loading ? 'Loading…' : 'Show more files…') + '</button>');
    }
    function draw() {
      if (!model) return;
      const top = list.scrollTop;
      nameEl.textContent = model.roots.map(r => r.name).join(', '); nameEl.title = model.roots.map(r => r.path).join('\n');
      const out = [], counter = { n: 0, files: 0 };
      const q = filter.trim();
      if (q) {
        if (found === null) out.push('<p class="fp-none">Searching…</p>');
        else if (!found.length) out.push('<p class="fp-none">' + (indexing ? 'Nothing yet; still reading the folder…' : 'No file matches.') + '</p>');
        else for (const m of found) out.push(rowFile(m.rootId, { name: m.name, rel: m.rel, cloudOnly: m.cloudOnly }, 0, 0).replace('data-i="0"', 'data-i="' + (counter.n++) + '"'));
        foot.textContent = found ? found.length + ' found' + (indexing ? ' so far' : '') : '';
      } else {
        for (const r of model.roots) {
          if (model.roots.length > 1) out.push('<div class="fp-dir">' + esc(r.name) + '</div>');
          if (r.missing) { out.push('<p class="fp-none">Folder not found.</p><button type="button" class="fp-file" data-fp="locate" data-root="' + esc(r.rootId) + '">Locate…</button><button type="button" class="fp-file" data-fp="removeroot" data-root="' + esc(r.rootId) + '">Remove</button>'); continue; }
          if (!dirs.has(K(r.rootId, ''))) { out.push('<p class="fp-none">Loading…</p>'); continue; }
          const before = out.length;
          tree(r.rootId, '', 0, out, counter);
          if (out.length === before) out.push('<p class="fp-none">No sequence files in this folder.</p>');
        }
        const top0 = model.roots.map(r => dirs.get(K(r.rootId, ''))).filter(Boolean);
        const total = top0.reduce((n, d) => n + (d.total || d.entries.length), 0);
        foot.textContent = top0.length ? total + ' item' + (total === 1 ? '' : 's') + (top0.some(d => d.soft) ? ' (a very large folder)' : '') : '';
      }
      list.innerHTML = out.join('');
      list.scrollTop = top;
    }

    function runSearch() {
      const q = filter.trim();
      if (!q) { found = null; draw(); return; }
      const seq = ++searchSeq;
      Promise.all(model.roots.filter(r => !r.missing).map(r => model.find(r.rootId, q).then(x => ({ r, x })))).then(parts => {
        if (seq !== searchSeq) return;
        found = []; indexing = false;
        for (const { r, x } of parts) { indexing = indexing || !!x.indexing; for (const m of x.matches) found.push(Object.assign({ rootId: r.rootId }, m)); }
        draw();
      }).catch(() => { found = []; draw(); });
    }

    // changes made by other programs: the folders on screen are listed again in place (the scroll position and the search are kept)
    function reloadAffected(msg) {
      const rels = new Set();
      const add = r => { const i = r.lastIndexOf('/'); rels.add(i < 0 ? '' : r.slice(0, i)); };
      for (const c of [].concat(msg.added || [], msg.removed || [], msg.changed || [])) add(c.rel);
      for (const c of msg.renamed || []) { add(c.from); add(c.to); }
      for (const [key, d] of dirs) {
        const [rid, rel] = key.split('\u241f');
        if (rid !== msg.rootId || !d.open) continue;
        if (msg.rescan || rels.has(rel)) {
          const wasLoaded = d.entries.length;
          model.list(rid, rel, null).then(async r => {
            if (r.error) return;
            d.entries = r.entries; d.next = r.next; d.total = r.total;
            while (d.next && d.entries.length < wasLoaded) { const m = await model.list(rid, rel, d.next); if (m.error) break; d.entries = d.entries.concat(m.entries); d.next = m.next; }
            for (const e of d.entries) if (e.kind === 'file') info.delete(K(rid, e.rel)) || 0;
            draw();
            const files = d.entries.filter(e => e.kind === 'file').map(e => e.rel);
            for (let i = 0; i < files.length; i += 200) model.details(rid, files.slice(i, i + 200)).then(rows => { for (const x of rows || []) info.set(K(rid, x.rel), x); decorate(); });
          }).catch(() => {});
        }
      }
      if (filter.trim()) runSearch();
    }

    aside.addEventListener('click', async e => {
      const f = e.target.closest('.fp-file[data-key]'), b = e.target.closest('[data-fp]'), dir = e.target.closest('[data-dir]'), more = e.target.closest('[data-more]');
      if (f && model) { const [rid, rel] = f.dataset.key.split('\u241f'); options.onOpen(entryOf(rid, { rel, name: rel.split('/').pop() }), model); }
      else if (dir) { const [rid, rel] = dir.dataset.dir.split('\u241f'); const d = dirs.get(K(rid, rel)); if (d) { d.open = !d.open; draw(); } else load(rid, rel, false); }
      else if (more) { const [rid, rel] = more.dataset.more.split('\u241f'); load(rid, rel, true); draw(); }
      else if (b && b.dataset.fp === 'close') options.onClose();
      else if (b && b.dataset.fp === 'inventory' && model && options.onInventory) options.onInventory(model);
      else if (b && b.dataset.fp === 'locate' && options.onLocate) options.onLocate(rootOf(b.dataset.root));
      else if (b && b.dataset.fp === 'removeroot' && options.onRemoveRoot) options.onRemoveRoot(rootOf(b.dataset.root));
      else if (b && b.dataset.fp === 'refresh' && model) { for (const r of model.roots) if (!r.missing) reloadAffected({ rootId: r.rootId, rescan: true }); }
    });
    // right-click a file for more than "open"
    aside.addEventListener('contextmenu', e => {
      const f = e.target.closest('.fp-file[data-key]');
      if (!f || !model || !options.onContext) return;
      e.preventDefault();
      const [rid, rel] = f.dataset.key.split('\u241f');
      options.onContext(entryOf(rid, { rel, name: rel.split('/').pop() }), model, e.clientX, e.clientY);
    });
    aside.addEventListener('keydown', e => {
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      const items = [...list.querySelectorAll('.fp-file, .fp-dirbtn')], at = items.indexOf(document.activeElement);
      if (!items.length) return;
      e.preventDefault();
      items[Math.max(0, Math.min(items.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1)))].focus();
    });
    search.addEventListener('input', () => { filter = search.value; found = null; clearTimeout(searchTimer); if (!filter.trim()) { draw(); return; } draw(); searchTimer = setTimeout(runSearch, 150); });

    return {
      show(m) {
        for (const u of unsub) u();
        unsub = [];
        model = m; filter = ''; search.value = ''; found = null; dirs.clear(); info.clear(); dupRels.clear();
        if (!m) { list.innerHTML = ''; return; }
        unsub.push(m.onChanged(msg => { if (!rootOf(msg.rootId)) return; if (Array.isArray(msg.dups)) { dupRels.set(msg.rootId, new Set(msg.dups)); decorate(); } reloadAffected(msg); }));
        unsub.push(m.onIndexed(msg => { if (rootOf(msg.rootId) && filter.trim()) runSearch(); }));
        draw();
        for (const r of m.roots) if (!r.missing) load(r.rootId, '', false);
      },
      refreshMarks() { draw(); }
    };
  }

  root.CloneBio.folderPane = folderPane;
})(self);
