// Styled dropdowns. Every <select> in the page is wrapped, as it appears, in a button that opens CloneBio's own menu (the system's menu
// cannot be styled). The original <select> stays in the page, hidden, and is kept in step with the button: choosing an item sets it and
// fires its `input` and `change` events, and setting its `value` or `selectedIndex` from code updates the button. So nothing that reads or
// listens to a <select> needs to know about this.
(function (root) {
  const doc = root.document;
  const proto = root.HTMLSelectElement.prototype;
  const valueDesc = Object.getOwnPropertyDescriptor(proto, 'value'), indexDesc = Object.getOwnPropertyDescriptor(proto, 'selectedIndex');
  const CHEVRON = '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M2.5 4.5 6 8l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  let openMenu = null;      // { close() } for the menu that is showing

  function closeMenu() { if (openMenu) { const m = openMenu; openMenu = null; m.close(); } }

  function upgrade(sel) {
    if (sel.multiple || sel.size > 1 || sel.dataset.dd) return;
    sel.dataset.dd = '1';
    const wrap = doc.createElement('div');
    wrap.className = 'dd';
    sel.parentNode.insertBefore(wrap, sel);
    const btn = doc.createElement('button');
    btn.type = 'button'; btn.className = 'dd-btn'; btn.setAttribute('role', 'combobox'); btn.setAttribute('aria-haspopup', 'listbox'); btn.setAttribute('aria-expanded', 'false');
    btn.innerHTML = '<span class="dd-label"></span><span class="dd-caret">' + CHEVRON + '</span><span class="dd-sizer" aria-hidden="true"></span>';
    wrap.append(btn, sel);
    sel.classList.add('dd-native'); sel.tabIndex = -1; sel.setAttribute('aria-hidden', 'true');
    const label = btn.querySelector('.dd-label'), sizer = btn.querySelector('.dd-sizer');

    function refresh() {
      const o = sel.options[indexDesc.get.call(sel)];
      label.textContent = o ? o.text : '';
      label.classList.toggle('empty', !o || o.value === '');
      sizer.innerHTML = [...sel.options].map(x => '<span>' + esc(x.text) + '</span>').join('');
      btn.disabled = sel.disabled;
      const al = sel.getAttribute('aria-label'); if (al) btn.setAttribute('aria-label', al);
      wrap.classList.toggle('disabled', sel.disabled);
    }
    // code that sets the value of the <select> updates the button too
    Object.defineProperty(sel, 'value', { configurable: true, get() { return valueDesc.get.call(sel); }, set(v) { valueDesc.set.call(sel, v); refresh(); } });
    Object.defineProperty(sel, 'selectedIndex', { configurable: true, get() { return indexDesc.get.call(sel); }, set(v) { indexDesc.set.call(sel, v); refresh(); } });
    new MutationObserver(refresh).observe(sel, { childList: true, subtree: true, attributes: true, attributeFilter: ['disabled', 'label', 'selected'], characterData: true });
    sel.addEventListener('change', refresh);
    refresh();

    function choose(i) {
      indexDesc.set.call(sel, i); refresh();
      sel.dispatchEvent(new Event('input', { bubbles: true })); sel.dispatchEvent(new Event('change', { bubbles: true }));
    }

    function open() {
      closeMenu();
      if (btn.disabled) return;
      const menu = doc.createElement('div');
      menu.className = 'dd-menu'; menu.setAttribute('role', 'listbox');
      const items = [];            // { el, index }
      const add = (parent, o) => {
        const d = doc.createElement('div');
        d.className = 'dd-opt' + (o.disabled ? ' off' : '') + (o.index === indexDesc.get.call(sel) ? ' sel' : '');
        d.setAttribute('role', 'option'); d.setAttribute('aria-selected', String(o.index === indexDesc.get.call(sel)));
        d.innerHTML = '<span class="dd-tick">' + (o.index === indexDesc.get.call(sel) ? '✓' : '') + '</span><span class="dd-text">' + esc(o.text) + '</span>';
        d.dataset.i = o.index; parent.appendChild(d);
        if (!o.disabled) items.push({ el: d, index: o.index });
      };
      let k = 0;
      for (const child of sel.children) {
        if (child.tagName === 'OPTGROUP') {
          const g = doc.createElement('div'); g.className = 'dd-group'; g.textContent = child.label; menu.appendChild(g);
          for (const o of child.children) add(menu, { index: k++, text: o.text, disabled: o.disabled || child.disabled });
        } else if (child.tagName === 'OPTION') add(menu, { index: k++, text: child.text, disabled: child.disabled });
      }
      (sel.closest('dialog') || doc.body).appendChild(menu);
      const r = btn.getBoundingClientRect();
      menu.style.minWidth = r.width + 'px';
      const mh = Math.min(menu.scrollHeight, 340), below = innerHeight - r.bottom - 12, above = r.top - 12;
      const up = mh > below && above > below;
      menu.style.maxHeight = Math.max(120, Math.min(340, up ? above : below)) + 'px';
      menu.style.left = Math.max(8, Math.min(r.left, innerWidth - menu.offsetWidth - 8)) + 'px';
      menu.style.top = up ? Math.max(8, r.top - Math.min(mh, above) - 6) + 'px' : (r.bottom + 6) + 'px';
      btn.setAttribute('aria-expanded', 'true'); wrap.classList.add('open');
      let active = Math.max(0, items.findIndex(x => x.index === indexDesc.get.call(sel)));
      const mark = () => { items.forEach((x, n) => x.el.classList.toggle('active', n === active)); const el = items[active] && items[active].el; if (el) el.scrollIntoView({ block: 'nearest' }); };
      mark();
      let typed = '', typedAt = 0;
      const onKey = e => {
        if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeMenu(); btn.focus(); }
        else if (e.key === 'ArrowDown') { e.preventDefault(); active = Math.min(items.length - 1, active + 1); mark(); }
        else if (e.key === 'ArrowUp') { e.preventDefault(); active = Math.max(0, active - 1); mark(); }
        else if (e.key === 'Home') { e.preventDefault(); active = 0; mark(); }
        else if (e.key === 'End') { e.preventDefault(); active = items.length - 1; mark(); }
        else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); const x = items[active]; closeMenu(); if (x) choose(x.index); btn.focus(); }
        else if (e.key === 'Tab') closeMenu();
        else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) {
          const now = Date.now(); typed = now - typedAt > 700 ? e.key.toLowerCase() : typed + e.key.toLowerCase(); typedAt = now;
          const hit = items.findIndex(x => sel.options[x.index].text.toLowerCase().startsWith(typed));
          if (hit >= 0) { active = hit; mark(); }
        }
      };
      const onDown = e => { if (!menu.contains(e.target) && !btn.contains(e.target)) closeMenu(); };
      const onScroll = e => { if (!menu.contains(e.target)) closeMenu(); };
      menu.addEventListener('pointerdown', e => { const o = e.target.closest('.dd-opt'); if (!o || o.classList.contains('off')) { e.preventDefault(); return; } e.preventDefault(); closeMenu(); choose(Number(o.dataset.i)); btn.focus(); });
      menu.addEventListener('pointermove', e => { const o = e.target.closest('.dd-opt'); if (o && !o.classList.contains('off')) { const n = items.findIndex(x => x.el === o); if (n >= 0 && n !== active) { active = n; mark(); } } });
      doc.addEventListener('keydown', onKey, true); doc.addEventListener('pointerdown', onDown, true); doc.addEventListener('scroll', onScroll, true); root.addEventListener('resize', closeMenu); root.addEventListener('blur', closeMenu);
      openMenu = { close() {
        doc.removeEventListener('keydown', onKey, true); doc.removeEventListener('pointerdown', onDown, true); doc.removeEventListener('scroll', onScroll, true); root.removeEventListener('resize', closeMenu); root.removeEventListener('blur', closeMenu);
        menu.remove(); btn.setAttribute('aria-expanded', 'false'); wrap.classList.remove('open');
      } };
    }
    btn.addEventListener('click', () => { if (wrap.classList.contains('open')) closeMenu(); else open(); });
    btn.addEventListener('keydown', e => { if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); open(); } });
  }

  function scan(node) {
    if (node.nodeType !== 1) return;
    if (node.tagName === 'SELECT') upgrade(node);
    else if (node.querySelectorAll) for (const s of node.querySelectorAll('select')) upgrade(s);
  }
  function start() {
    scan(doc.body);
    new MutationObserver(list => { for (const m of list) for (const n of m.addedNodes) scan(n); }).observe(doc.body, { childList: true, subtree: true });
  }
  if (doc.readyState === 'loading') doc.addEventListener('DOMContentLoaded', start); else start();
  root.CloneBioDropdown = { upgrade, close: closeMenu };
})(self);
