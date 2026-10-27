// In the desktop app, every pop-up (the primer, annotation, insert, settings, help ... windows) opens as a real, separate window with
// the system's own close / minimise / maximise buttons, instead of a box drawn over the page.
//
// How: the window's <dialog> element is moved into the new window's document (the same page code keeps running and its buttons keep
// working), shown there as an ordinary open dialog that fills the window, and moved back when the window or the dialog is closed.
// Dialogs that must stay in the page (the licence question) and the web version keep the plain in-page pop-up.
(function (root) {
  'use strict';
  if (!root.cloneBioHost || typeof root.HTMLDialogElement !== 'function') return;     // the web version keeps in-page pop-ups
  const STAY = new Set(['dlg-license', 'dlg-egg']);
  const SIZE = { 'dlg-settings': [860, 640], 'dlg-help': [860, 680], 'dlg-keys': [560, 600], 'dlg-primer': [820, 700], 'dlg-feature': [600, 620], 'dlg-insert': [620, 600], 'dlg-edit': [600, 560] };
  const TITLE = { 'dlg-insert': 'Insert bases', 'dlg-primer': 'Primer', 'dlg-feature': 'Annotation', 'dlg-settings': 'Settings', 'dlg-help': 'User guide', 'dlg-keys': 'Keyboard shortcuts', 'dlg-edit': 'Edit' };
  const wins = new Map();                      // dialog element -> { win, home, next }
  const origShowModal = root.HTMLDialogElement.prototype.showModal;

  // The pop-up code looks its own elements up with document.getElementById; those elements now live in another window's document.
  const origGet = root.Document.prototype.getElementById, origQuery = root.Document.prototype.querySelector;
  const inDialogs = fn => { for (const w of wins.values()) { try { const r = fn(w.win.document); if (r) return r; } catch (_) { /* window is gone */ } } return null; };
  root.document.getElementById = function (id) { return origGet.call(this, id) || inDialogs(d => origGet.call(d, id)); };
  root.document.querySelector = function (sel) { return origQuery.call(this, sel) || inDialogs(d => origQuery.call(d, sel)); };

  function copyLook(from, to) {
    to.documentElement.className = from.documentElement.className;
    for (const a of from.documentElement.attributes) if (a.name !== 'class') to.documentElement.setAttribute(a.name, a.value);
    const meta = to.createElement('meta'); meta.name = 'color-scheme'; meta.content = 'light dark'; to.head.appendChild(meta);
    const loads = [];
    for (const l of from.querySelectorAll('link[rel="stylesheet"]')) {
      const n = to.createElement('link'); n.rel = 'stylesheet'; n.href = l.href;
      loads.push(new Promise(res => { n.onload = n.onerror = res; }));
      to.head.appendChild(n);
    }
    const st = to.createElement('style');
    st.textContent = 'html, body { margin: 0; height: 100%; background: var(--panel, #fff); }' +
      'dialog.in-window { position: static; display: flex; flex-direction: column; width: 100% !important; max-width: none !important; height: 100% !important; max-height: none !important; margin: 0 !important; border: 0 !important; border-radius: 0 !important; box-shadow: none !important; overflow: auto; }' +
      'dialog.in-window.settings-dlg > div:first-of-type { flex: 1 1 auto; min-height: 0; }' +
      'dialog.in-window.edit-dlg, dialog.in-window.insert-dlg, dialog.in-window.primer-dlg, dialog.in-window.feature-dlg, dialog.in-window.keys { display: block; }';
    st.textContent += 'dialog.in-window { padding-top: 62px !important; } dialog.in-window.settings-dlg { padding-top: 46px !important; }' +
      'dialog.in-window > h2:first-of-type { display: none !important; }' +
      '.dlg-titlebar { position: fixed; top: 0; left: 0; right: 0; z-index: 50; height: 46px; display: flex; align-items: center; padding: 0 16px; box-sizing: border-box; background: var(--bg, #ffffff); border-bottom: 1px solid var(--line, #dcd7c9); font: 600 14px system-ui, -apple-system, sans-serif; color: var(--ink, #20242a); -webkit-app-region: drag; user-select: none; }' +
      'html.platform-darwin .dlg-titlebar { padding-left: 84px; }' +
      'html.platform-win32 .dlg-titlebar { padding-right: calc(100vw - env(titlebar-area-x, 0px) - env(titlebar-area-width, 100vw) + 8px); }';
    to.head.appendChild(st);
    return Promise.all(loads);
  }

  function openInWindow(dlg) {
    if (wins.has(dlg)) { wins.get(dlg).win.focus(); return; }
    const title = TITLE[dlg.id] || (dlg.querySelector('h2') || {}).textContent || dlg.getAttribute('aria-label') || 'CloneBio';
    const [w, h] = SIZE[dlg.id] || [640, 560];
    const left = Math.round(root.screenX + (root.outerWidth - w) / 2), top = Math.round(root.screenY + (root.outerHeight - h) / 3);
    const win = root.open('', 'cb-dialog-' + dlg.id, 'popup=yes,width=' + w + ',height=' + h + ',left=' + left + ',top=' + top);
    if (!win) { origShowModal.call(dlg); return; }                 // pop-ups refused: fall back to the in-page box
    const rec = { win, home: dlg.parentNode, next: dlg.nextSibling, done: false };
    wins.set(dlg, rec);
    dlg.setAttribute('open', ''); dlg.style.visibility = 'hidden';
    const finish = () => {
      if (rec.done) return; rec.done = true;
      wins.delete(dlg);
      try { dlg.classList.remove('in-window'); dlg.style.visibility = ''; dlg.removeAttribute('open'); rec.home.insertBefore(root.document.adoptNode(dlg), rec.next && rec.next.parentNode === rec.home ? rec.next : null); } catch (_) { /* nothing more to restore */ }
      try { if (!win.closed) win.close(); } catch (_) { /* already closed */ }
    };
    // the dialog's own close() (Done, Cancel, Save ...) closes the window; closing the window counts as Cancel
    dlg.addEventListener('close', function onClose() { dlg.removeEventListener('close', onClose); finish(); });
    const cancel = () => { if (!dlg.open) return; const ev = new Event('cancel', { cancelable: true }); dlg.dispatchEvent(ev); if (!ev.defaultPrevented && dlg.open) dlg.close(); };
    const poll = setInterval(() => { if (win.closed) { clearInterval(poll); if (!rec.done) { cancel(); finish(); } } }, 250);
    win.addEventListener('unload', () => { clearInterval(poll); if (!rec.done) { cancel(); finish(); } });
    root.addEventListener('beforeunload', () => { try { win.close(); } catch (_) { /* gone */ } });
    win.document.title = title;
    copyLook(root.document, win.document).then(() => {
      if (rec.done) return;
      const bar = win.document.createElement('div'); bar.className = 'dlg-titlebar';
      const h2 = dlg.querySelector('h2');
      const setTitle = () => { const t = TITLE[dlg.id] === 'Insert bases' && h2 ? h2.textContent : (h2 && h2.textContent) || title; bar.textContent = t || title; win.document.title = bar.textContent; };
      setTitle();
      if (h2) new root.MutationObserver(setTitle).observe(h2, { childList: true, characterData: true, subtree: true });
      win.document.body.appendChild(bar);
      win.document.body.appendChild(win.document.adoptNode(dlg));
      dlg.classList.add('in-window'); dlg.style.visibility = '';
      win.document.addEventListener('keydown', e => { if (e.key === 'Escape' && !e.defaultPrevented) { e.preventDefault(); cancel(); } });
      win.focus();
      const first = dlg.querySelector('[autofocus], input:not([type=hidden]):not([type=radio]):not([type=checkbox]), textarea, select');
      if (first && typeof first.focus === 'function') first.focus();
    });
  }

  root.HTMLDialogElement.prototype.showModal = function () {
    if (this.open) return;
    if (STAY.has(this.id)) return origShowModal.call(this);
    try { openInWindow(this); } catch (e) { console.error(e); origShowModal.call(this); }
  };
})(self);
