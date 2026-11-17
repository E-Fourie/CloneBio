// The automatic accessibility checks (Wave 2 slice C, G7), as one function that runs inside the page. test/e2e/scenarios/a11y-audit.js evaluates it in each tool
// and compares the findings with its reviewed list. It reads the page and changes nothing.
//
//   findings = auditPage(root) -> [{ rule, where, text }]
// Rules (the numbers are the ones in docs/ACCESSIBILITY.md):
//   A1 every visible button, link and form control has an accessible name (text, aria-label, aria-labelledby, a label, an alt, a title as the last resort)
//   A2 every canvas that is visible and large enough to carry information has a name (aria-label, aria-labelledby) or is marked presentation
//   A3 every image has an alt attribute
//   A4 every dialog has a name and holds the focus when it is open
//   A5 every element with the tab role is inside a tablist and says whether it is selected
//   A6 no element has a positive tabindex
//   A7 ids are unique
//   A8 the page has a language
//   A9 every table has a caption, an aria-label or a heading above it, and column headers are marked as headers (th)
function auditPage(root) {
  const out = [];
  const visible = el => { const r = el.getBoundingClientRect(), cs = getComputedStyle(el); return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none' && !el.closest('[hidden],[inert]'); };
  const text = el => (el.textContent || '').replace(/\s+/g, ' ').trim();
  const labelled = id => id.split(/\s+/).map(i => { const t = document.getElementById(i); return t ? text(t) : ''; }).join(' ').trim();
  const nameOf = el => {
    if (el.getAttribute('aria-label') && el.getAttribute('aria-label').trim()) return el.getAttribute('aria-label').trim();
    if (el.getAttribute('aria-labelledby') && labelled(el.getAttribute('aria-labelledby'))) return labelled(el.getAttribute('aria-labelledby'));
    if (el.labels && el.labels.length) { const t = [...el.labels].map(text).join(' ').trim(); if (t) return t; }
    if (el.closest('label') && text(el.closest('label'))) return text(el.closest('label'));
    const tag = el.tagName;
    if ((tag === 'INPUT') && /^(button|submit|reset)$/.test(el.type) && el.value) return el.value;
    if (tag === 'IMG' && el.alt) return el.alt;
    if (tag !== 'INPUT' && tag !== 'SELECT' && tag !== 'TEXTAREA') { const t = text(el); if (t) return t; const img = el.querySelector('img[alt]:not([alt=""])'); if (img) return img.alt; const svg = el.querySelector('svg[aria-label],svg title'); if (svg) return svg.getAttribute('aria-label') || svg.textContent; }
    if (el.title && el.title.trim()) return el.title.trim();
    return '';
  };
  const describe = el => (el.tagName.toLowerCase() + (el.id ? '#' + el.id : '') + (el.getAttribute('data-f') ? '[data-f=' + el.getAttribute('data-f') + ']' : '') + (el.getAttribute('data-act') ? '[data-act=' + el.getAttribute('data-act') + ']' : '') + (el.className && typeof el.className === 'string' ? '.' + el.className.trim().split(/\s+/).slice(0, 2).join('.') : '')).slice(0, 80);
  const add = (rule, el, why) => out.push({ rule, where: describe(el), text: (why || text(el)).slice(0, 60) });
  const scope = root || document;
  // A1
  for (const el of scope.querySelectorAll('button, a[href], input:not([type=hidden]), select, textarea, [role=button], [role=tab], [role=checkbox], [role=switch], [role=menuitem], [role=option], [role=slider]')) {
    if (!visible(el) || el.disabled && false) continue;
    if (el.tagName === 'INPUT' && el.type === 'file' && el.hidden) continue;
    if (!nameOf(el)) add('A1', el, el.type || '');
  }
  // A2
  for (const c of scope.querySelectorAll('canvas')) { if (!visible(c)) continue; const r = c.getBoundingClientRect(); if (r.width < 40 || r.height < 24) continue; if (!c.getAttribute('aria-label') && !c.getAttribute('aria-labelledby') && c.getAttribute('role') !== 'presentation' && c.getAttribute('aria-hidden') !== 'true' && !c.closest('[aria-label]')) add('A2', c, 'no name'); }
  // A3
  for (const i of scope.querySelectorAll('img')) if (visible(i) && !i.hasAttribute('alt')) add('A3', i, i.getAttribute('src') || '');
  // A4
  for (const d of scope.querySelectorAll('dialog[open], [role=dialog], [role=alertdialog]')) {
    if (d.tagName === 'DIALOG' ? !d.open : !visible(d)) continue;
    if (!d.getAttribute('aria-label') && !(d.getAttribute('aria-labelledby') && labelled(d.getAttribute('aria-labelledby')))) add('A4', d, 'dialog has no name');
    if (!d.contains(document.activeElement)) add('A4', d, 'focus is not inside the open dialog');
  }
  // A5
  for (const t of scope.querySelectorAll('[role=tab]')) { if (!visible(t)) continue; if (!t.closest('[role=tablist]')) add('A5', t, 'tab outside a tablist'); else if (!t.hasAttribute('aria-selected')) add('A5', t, 'tab without aria-selected'); }
  // A6
  for (const e of scope.querySelectorAll('[tabindex]')) if (Number(e.getAttribute('tabindex')) > 0) add('A6', e, 'tabindex ' + e.getAttribute('tabindex'));
  // A7
  const seen = new Map(); for (const e of document.querySelectorAll('[id]')) seen.set(e.id, (seen.get(e.id) || 0) + 1);
  for (const [id, n] of seen) if (n > 1) out.push({ rule: 'A7', where: '#' + id, text: n + ' elements share this id' });
  // A8
  if (!document.documentElement.getAttribute('lang')) out.push({ rule: 'A8', where: 'html', text: 'no lang attribute' });
  // A9
  for (const t of scope.querySelectorAll('table')) {
    if (!visible(t)) continue;
    const named = t.querySelector('caption') || t.getAttribute('aria-label') || t.getAttribute('aria-labelledby') || (t.previousElementSibling && /^H[1-6]$/.test(t.previousElementSibling.tagName)) || t.closest('[aria-label]');
    if (!named) add('A9', t, 'table without a name');
    if (!t.querySelector('th')) add('A9', t, 'table without header cells');
  }
  return out;
}
// the source text of the function, to be run in the page: `(${auditPage})(document)`
module.exports = { auditPage, source: '(' + auditPage.toString() + ')(document)' };
