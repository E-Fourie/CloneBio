// A small right-click menu in CloneBio's own style.
//
//   CloneBio.contextMenu.show([{ label, onClick, disabled, hint }, { separator: true }, ...], x, y)
// It closes when you click elsewhere, press Escape, scroll or resize; arrow keys and Enter work too.
(function (root) {
  let menu = null, cleanup = null;

  function close() {
    if (cleanup) cleanup();
    if (menu) menu.remove();
    menu = null; cleanup = null;
  }

  function show(items, x, y) {
    close();
    const list = items.filter((it, i, a) => !(it.separator && (i === 0 || i === a.length - 1 || a[i - 1].separator)));
    if (!list.some(it => !it.separator)) return;
    menu = document.createElement('div');
    menu.className = 'ctx-menu';
    menu.setAttribute('role', 'menu');
    for (const it of list) {
      if (it.separator) { const s = document.createElement('div'); s.className = 'ctx-sep'; s.setAttribute('role', 'separator'); menu.appendChild(s); continue; }
      const b = document.createElement('button');
      b.type = 'button'; b.className = 'ctx-item'; b.setAttribute('role', 'menuitem'); b.disabled = !!it.disabled;
      b.innerHTML = '<span></span><kbd></kbd>';
      b.firstChild.textContent = it.label; b.lastChild.textContent = it.hint || '';
      b.onclick = () => { close(); if (it.onClick) it.onClick(); };
      menu.appendChild(b);
    }
    document.body.appendChild(menu);
    // keep it inside the window
    const r = menu.getBoundingClientRect();
    menu.style.left = Math.max(4, Math.min(x, window.innerWidth - r.width - 6)) + 'px';
    menu.style.top = Math.max(4, Math.min(y, window.innerHeight - r.height - 6)) + 'px';
    const away = e => { if (menu && !menu.contains(e.target)) close(); };
    const key = e => {
      if (e.key === 'Escape') { e.preventDefault(); close(); return; }
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      e.preventDefault();
      const items2 = [...menu.querySelectorAll('.ctx-item:not(:disabled)')], i = items2.indexOf(document.activeElement);
      items2[(i + (e.key === 'ArrowDown' ? 1 : -1) + items2.length) % items2.length].focus();
    };
    document.addEventListener('pointerdown', away, true);
    document.addEventListener('keydown', key, true);
    window.addEventListener('blur', close); window.addEventListener('resize', close); document.addEventListener('scroll', close, true);
    cleanup = () => { document.removeEventListener('pointerdown', away, true); document.removeEventListener('keydown', key, true); window.removeEventListener('blur', close); window.removeEventListener('resize', close); document.removeEventListener('scroll', close, true); };
  }

  root.CloneBio = root.CloneBio || {};
  root.CloneBio.contextMenu = { show, close };
})(self);
