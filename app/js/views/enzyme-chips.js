// A chip-based enzyme picker: type to filter the enzyme names, click (or press Enter) to add a chip, click its × to remove it.
// The chosen names are kept as text (separated by spaces) in a hidden input that carries the attributes the caller gives, and a
// `change` event is fired from it, so a form that already listens for changes needs nothing more.
//
//   CloneBio.views.enzymeChipsHtml('data-f="avoid"', 'BsaI BsmBI')   -> markup to put in a form
// Clicks and typing are handled for the whole page (set up once, below).
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const lookup = new Map(CB.enzymes.catalog.map(e => [e.name.toLowerCase(), e.name]));
  const names = text => { const out = []; for (const t of String(text || '').split(/[\s,;+]+/).filter(Boolean)) { const n = lookup.get(t.toLowerCase()); if (n && !out.includes(n)) out.push(n); } return out; };

  // `labels` (optional) is { enzymeName: 'small extra text' }, such as how many times it cuts
  const chipsInner = (list, labels) => list.map(n => '<span class="chip' + (labels && labels[n] && labels[n].warn ? ' warn' : '') + '">' + esc(n) + (labels && labels[n] ? '<small>' + esc(labels[n].text || labels[n]) + '</small>' : '') + '<button type="button" class="chip-x" data-chip="' + esc(n) + '" aria-label="Remove ' + esc(n) + '"><svg viewBox="0 0 10 10" width="8" height="8" aria-hidden="true"><path d="M1.5 1.5l7 7m0-7l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg></button></span>').join('');

  function chipsHtml(attrs, value, labels) {
    const list = names(value);
    return '<div class="chips" data-chips><input type="hidden" ' + attrs + ' value="' + esc(list.join(' ')) + '"><span class="chip-list">' + chipsInner(list, labels) + '</span><input class="chip-in" type="text" autocomplete="off" spellcheck="false" placeholder="Type an enzyme name" aria-label="Add an enzyme"><div class="chip-menu" role="listbox" hidden></div></div>';
  }

  function current(box) { return names(box.querySelector('input[type=hidden]').value); }
  function commit(box, list) {
    const hid = box.querySelector('input[type=hidden]');
    hid.value = list.join(' ');
    box.querySelector('.chip-list').innerHTML = chipsInner(list);
    hid.dispatchEvent(new Event('change', { bubbles: true }));
  }
  function add(box, text) {
    const list = current(box);
    for (const n of names(text)) if (!list.includes(n)) list.push(n);
    const input = box.querySelector('.chip-in');
    input.value = ''; menu(box);
    commit(box, list);
    input.focus();
  }
  function menu(box) {
    const input = box.querySelector('.chip-in'), m = box.querySelector('.chip-menu'), q = input.value.trim().toLowerCase();
    if (!q) { m.hidden = true; m.textContent = ''; return; }
    const have = new Set(current(box));
    const hits = CB.enzymes.catalog.map(e => e.name).filter(n => !have.has(n) && n.toLowerCase().includes(q)).sort((a, b) => (a.toLowerCase().startsWith(q) ? 0 : 1) - (b.toLowerCase().startsWith(q) ? 0 : 1) || a.localeCompare(b)).slice(0, 8);
    m.innerHTML = hits.length ? hits.map((n, i) => '<button type="button" class="chip-opt' + (i === 0 ? ' on' : '') + '" role="option" data-add="' + esc(n) + '">' + esc(n) + '</button>').join('') : '<span class="chip-none">No such enzyme</span>';
    m.hidden = false;
    const r = input.getBoundingClientRect();
    m.style.left = Math.max(8, Math.min(r.left, innerWidth - 200)) + 'px';
    const below = innerHeight - r.bottom - 12, up = below < 180 && r.top > below;
    m.style.maxHeight = Math.max(120, Math.min(260, up ? r.top - 12 : below)) + 'px';
    m.style.top = up ? 'auto' : (r.bottom + 4) + 'px'; m.style.bottom = up ? (innerHeight - r.top + 4) + 'px' : 'auto';
  }

  document.addEventListener('input', e => { const box = e.target.closest && e.target.closest('[data-chips]'); if (box && e.target.classList.contains('chip-in')) menu(box); });
  document.addEventListener('mousedown', e => {
    const opt = e.target.closest && e.target.closest('.chip-opt');
    if (opt) { e.preventDefault(); add(opt.closest('[data-chips]'), opt.dataset.add); }
  });
  document.addEventListener('click', e => {
    const x = e.target.closest && e.target.closest('.chip-x');
    if (x) { const box = x.closest('[data-chips]'); commit(box, current(box).filter(n => n !== x.dataset.chip)); return; }
    const box = e.target.closest && e.target.closest('[data-chips]');
    if (box && !e.target.closest('.chip-menu')) box.querySelector('.chip-in').focus();
  });
  document.addEventListener('keydown', e => {
    const box = e.target.closest && e.target.closest('[data-chips]');
    if (!box || !e.target.classList.contains('chip-in')) return;
    const input = e.target;
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      const first = box.querySelector('.chip-opt');
      add(box, lookup.has(input.value.trim().toLowerCase()) ? input.value : first ? first.dataset.add : input.value);
    } else if (e.key === 'Backspace' && !input.value) { const l = current(box); if (l.length) commit(box, l.slice(0, -1)); }
    else if (e.key === 'Escape') { input.value = ''; menu(box); }
  });
  document.addEventListener('paste', e => {
    const box = e.target.closest && e.target.closest('[data-chips]');
    if (!box || !e.target.classList.contains('chip-in')) return;
    e.preventDefault(); add(box, (e.clipboardData || window.clipboardData).getData('text'));
  });
  document.addEventListener('focusout', e => { const box = e.target.closest && e.target.closest('[data-chips]'); if (box) setTimeout(() => { if (!box.contains(document.activeElement)) { const m = box.querySelector('.chip-menu'); if (m) m.hidden = true; } }, 120); });

  // redraws the chips of one picker with new labels (for example after the cut counts change), leaving the typing box alone
  function setLabels(box, labels) { const hid = box.querySelector('input[type=hidden]'); box.querySelector('.chip-list').innerHTML = chipsInner(names(hid.value), labels); }
  V.enzymeChipsHtml = chipsHtml;
  V.setEnzymeChipLabels = setLabels;
})(self);
