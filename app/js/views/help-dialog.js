// Help > User Guide: a dialog with a list of topics on the left and the text on the right, and a box to search the guide.
//
//   CloneBio.views.openHelp(topicId?)
(function (root) {
  const V = (root.CloneBio.views = root.CloneBio.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const plain = html => html.replace(/<[^>]+>/g, ' ').replace(/&[a-z]+;/g, ' ').toLowerCase();
  let last = 'start';

  function openHelp(topic) {
    const topics = root.CloneBioData.help, dlg = document.getElementById('dlg-help'), body = dlg.querySelector('#help-body');
    let id = topics.some(t => t.id === topic) ? topic : last, query = '';
    const matches = () => (query ? topics.filter(t => (t.title + ' ' + plain(t.html)).toLowerCase().includes(query)) : topics);

    function render(keepSearch) {
      const list = matches();
      if (!list.some(t => t.id === id) && list.length) id = list[0].id;
      const t = topics.find(x => x.id === id);
      body.innerHTML = '<div class="st-layout"><nav class="st-nav" aria-label="Help topics"><input id="help-q" class="wb-search" type="search" placeholder="Search the guide" aria-label="Search the guide" value="' + esc(query) + '">' +
        list.map(x => '<button type="button" data-topic="' + x.id + '" class="' + (x.id === id ? 'active' : '') + '">' + esc(x.title) + '</button>').join('') + (list.length ? '' : '<p class="st-help">Nothing matches.</p>') +
        '</nav><div class="st-page">' + (t && list.length ? '<h3 class="st-page-title">' + esc(t.title) + '</h3><div class="help-text">' + t.html + '</div>' : '') + '</div></div>';
      if (keepSearch) { const q = body.querySelector('#help-q'); q.focus(); q.setSelectionRange(q.value.length, q.value.length); }
      last = id;
    }
    const onClick = e => { const b = e.target.closest('[data-topic]'); if (b) { id = b.dataset.topic; render(false); } };
    const onInput = e => { if (e.target.id === 'help-q') { query = e.target.value.trim().toLowerCase(); render(true); } };
    const close = () => { dlg.removeEventListener('click', onClick); dlg.removeEventListener('input', onInput); if (dlg.open) dlg.close(); };
    dlg.addEventListener('click', onClick); dlg.addEventListener('input', onInput);
    dlg.addEventListener('close', () => { dlg.removeEventListener('click', onClick); dlg.removeEventListener('input', onInput); }, { once: true });
    dlg.querySelector('#help-close').onclick = close;
    render(false);
    if (!dlg.open) dlg.showModal();
  }

  V.openHelp = openHelp;
})(self);
