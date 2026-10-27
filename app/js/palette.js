// The command box (Ctrl or Cmd + K): type to find an open item or an action, and press Enter. Items are { label, hint?, group?, icon?, run }.
//
//   CloneBio.palette.open(getItems)      getItems() is called each time it opens and returns the list
(function (root) {
  const CB = root.CloneBio = root.CloneBio || {};
  const doc = root.document;
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  function open(getItems) {
    const items = getItems();
    let dlg = doc.getElementById('dlg-cmd');
    if (!dlg) {
      dlg = doc.createElement('dialog');
      dlg.id = 'dlg-cmd'; dlg.className = 'cmd';
      dlg.setAttribute('aria-label', 'Search or run a command');
      doc.body.appendChild(dlg);
      dlg.addEventListener('click', e => { if (e.target === dlg) dlg.close(); });
    }
    dlg.innerHTML = '<div class="cmd-box"><span class="cmd-icon" aria-hidden="true">' + (root.CloneBioIcons ? root.CloneBioIcons.search : '') + '</span><input class="cmd-in" type="text" spellcheck="false" autocomplete="off" placeholder="Search open items, or type a command" aria-label="Search or run a command"></div><div class="cmd-list" role="listbox"></div>';
    const input = dlg.querySelector('.cmd-in'), list = dlg.querySelector('.cmd-list');
    let shown = [], active = 0;
    const pos = /^\s*(?:go to |goto |@)?(\d[\d,]*)\s*$/i;
    function draw() {
      const q = input.value.trim().toLowerCase();
      shown = items.filter(it => !q || (it.label + ' ' + (it.group || '') + ' ' + (it.keywords || '')).toLowerCase().includes(q));
      const m = pos.exec(input.value);
      const extra = m && items.goTo ? [{ label: 'Go to base ' + m[1], group: 'Move', run: () => items.goTo(Number(m[1].replace(/,/g, ''))) }] : [];
      shown = extra.concat(shown);
      active = Math.min(active, Math.max(0, shown.length - 1));
      let last = '', h = '';
      shown.forEach((it, i) => {
        if (it.group !== last) { last = it.group; h += '<div class="cmd-group">' + esc(last || '') + '</div>'; }
        h += '<div class="cmd-item' + (i === active ? ' on' : '') + '" role="option" data-i="' + i + '">' + (it.icon ? '<span class="cmd-ico" aria-hidden="true">' + it.icon + '</span>' : '') + '<span class="cmd-label">' + esc(it.label) + '</span>' + (it.hint ? '<kbd>' + esc(it.hint) + '</kbd>' : '') + '</div>';
      });
      list.innerHTML = h || '<div class="cmd-none">Nothing matches.</div>';
      const on = list.querySelector('.on'); if (on) on.scrollIntoView({ block: 'nearest' });
    }
    function run(i) { const it = shown[i]; if (!it) return; dlg.close(); setTimeout(it.run, 0); }
    input.addEventListener('input', () => { active = 0; draw(); });
    input.addEventListener('keydown', e => {
      if (e.key === 'ArrowDown') { e.preventDefault(); active = Math.min(shown.length - 1, active + 1); draw(); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); active = Math.max(0, active - 1); draw(); }
      else if (e.key === 'Enter') { e.preventDefault(); run(active); }
    });
    list.addEventListener('pointerdown', e => { const it = e.target.closest('.cmd-item'); if (it) { e.preventDefault(); run(Number(it.dataset.i)); } });
    list.addEventListener('pointermove', e => { const it = e.target.closest('.cmd-item'); if (it && Number(it.dataset.i) !== active) { active = Number(it.dataset.i); list.querySelectorAll('.cmd-item').forEach(x => x.classList.toggle('on', Number(x.dataset.i) === active)); } });
    draw();
    if (!dlg.open) dlg.showModal();
    input.focus();
  }

  CB.palette = { open };
})(self);
