// The "check this edit" window. Before an insertion, deletion or replacement is made it shows what will be
// added and removed, in context, and what else changes. Enter applies it, Esc cancels it. Every edit is checked here first.
//
//   V.askEdit({ plan, describe(plan) -> { title, html }, onKey(key, plan, event) -> plan | undefined })
//     -> Promise<plan | null>   (null when cancelled)
// While the window is open, keys can still adjust the edit: onKey is given each one and returns a changed plan
// (more typed bases, one more base deleted) or undefined to ignore it.
(function (root) {
  const V = (root.CloneBio.views = root.CloneBio.views || {});
  let busy = false;

  function askEdit(o) {
    const dlg = document.getElementById('dlg-edit');
    if (!dlg || busy) return Promise.resolve(null);
    busy = true;
    return new Promise(resolve => {
      let plan = o.plan, finished = false;
      const title = dlg.querySelector('#edit-title'), body = dlg.querySelector('#edit-body'), apply = dlg.querySelector('#edit-apply'), cancel = dlg.querySelector('#edit-cancel');

      const render = () => {
        const d = o.describe(plan);
        title.textContent = d.title;
        body.innerHTML = d.html;
        apply.disabled = !!d.blocked;
      };
      const finish = result => {
        if (finished) return;
        finished = true;
        dlg.removeEventListener('keydown', onKey, true);
        dlg.removeEventListener('cancel', onCancel);
        apply.onclick = cancel.onclick = null;
        if (dlg.open) dlg.close();
        busy = false;
        resolve(result);
      };
      const onCancel = e => { e.preventDefault(); finish(null); };
      const onKey = e => {
        if (e.key === 'Enter' && !e.shiftKey && !apply.disabled) { e.preventDefault(); e.stopPropagation(); finish(plan); return; }
        if (e.key === 'Escape') { e.preventDefault(); finish(null); return; }
        if (e.ctrlKey || e.metaKey || e.altKey) return;
        const next = o.onKey(e.key, plan, e);
        if (next) { e.preventDefault(); plan = next; render(); }
      };
      apply.onclick = () => finish(plan);
      cancel.onclick = () => finish(null);
      dlg.addEventListener('keydown', onKey, true);
      dlg.addEventListener('cancel', onCancel);
      render();
      dlg.showModal();
      apply.focus();
    });
  }

  V.askEdit = askEdit;
})(self);
