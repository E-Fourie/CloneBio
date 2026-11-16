// Carry annotations from another open sequence onto this one, by alignment (Wave 1 spec 07, S10). The result lists every annotation with what happened
// to it, in words and with a sign as well as a colour: whole, changed, cut short or not found. Nothing is added until the person ticks and adds.
//
//   const t = CloneBio.views.createTransferPane(host, { getDoc() -> doc, getSequences() -> [{ tabId, name, doc }], addFeatures([annotation]) });
//   t.refresh()      the list of sequences to carry from is read again
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const SIGN = { identical: ['✓', 'Whole'], mutated: ['≠', 'Changed'], truncated: ['✂', 'Cut short'], lost: ['✗', 'Not found'] };

  function createTransferPane(host, options) {
    const state = { result: null, picks: new Set() };
    const box = document.createElement('div');
    box.className = 'tr-box';
    host.appendChild(box);
    box.innerHTML = '<h4>Carry annotations from another sequence</h4><p class="wb-muted">Lines this sequence up with one that is open and copies its annotations across. Each one says whether it arrived whole, with changes, cut short, or not at all.</p>' +
      '<div class="tr-form"><label class="wb-field"><span>Carry from</span><select class="wb-select" data-tr="source" aria-label="Sequence to carry annotations from"></select></label><button type="button" class="wb-btn" data-tr="go">Compare</button></div><div class="tr-out" aria-live="polite"></div>';
    const sel = box.querySelector('[data-tr="source"]'), out = box.querySelector('.tr-out');

    function refresh() {
      const list = options.getSequences ? options.getSequences() : [];
      const keep = sel.value;
      sel.innerHTML = list.length ? list.map(x => '<option value="' + esc(x.tabId) + '">' + esc(x.name) + '</option>').join('') : '<option value="">No other sequence is open</option>';
      if (list.some(x => String(x.tabId) === keep)) sel.value = keep;
      box.querySelector('[data-tr="go"]').disabled = !list.length;
    }
    function show() {
      const r = state.result;
      if (!r) { out.innerHTML = ''; return; }
      const head = '<p>' + (r.orientation === 'reverse' ? 'The other sequence lines up as its reverse complement, so strands are flipped. ' : '') + 'Identity ' + (r.identity * 100).toFixed(1) + '% over ' + r.aligned.toLocaleString('en-US') + ' bases. ' +
        (r.weak ? '<b class="tr-warn">⚠ These two sequences are not very alike; check the results carefully.</b> ' : '') +
        r.counts.identical + ' whole, ' + r.counts.mutated + ' changed, ' + r.counts.truncated + ' cut short, ' + r.counts.lost + ' not found.</p>';
      if (!r.features.length) { out.innerHTML = head + '<p class="wb-muted">The other sequence has no annotations to carry.</p>'; return; }
      let h = head + '<table class="wb-table" aria-label="Annotations carried across"><thead><tr><th><span class="wb-sr">Add</span></th><th>Name</th><th>Type</th><th>Result</th><th>Details</th></tr></thead><tbody>';
      r.features.forEach((e, i) => {
        const sg = SIGN[e.status];
        h += '<tr><td>' + (e.target ? '<input type="checkbox" data-pick="' + i + '"' + (state.picks.has(i) ? ' checked' : '') + ' aria-label="Add ' + esc(e.source.name) + '">' : '') + '</td><td>' + esc(e.source.name) + '</td><td>' + esc(e.source.type) + '</td><td class="tr-' + e.status + '"><span aria-hidden="true">' + sg[0] + '</span> ' + sg[1] + '</td><td>' + esc(e.notes.join(' ')) + '</td></tr>';
      });
      const n = state.picks.size;
      out.innerHTML = h + '</tbody></table><button type="button" class="wb-btn primary" data-tr="add"' + (n ? '' : ' disabled') + '>Add ' + (n || '') + ' selected</button>';
    }
    box.addEventListener('click', e => {
      const b = e.target.closest('[data-tr]');
      if (b && b.dataset.tr === 'go') {
        const src = (options.getSequences ? options.getSequences() : []).find(x => String(x.tabId) === sel.value);
        if (!src) return;
        try { state.result = CB.transfer.transfer(src.doc, options.getDoc()); } catch (err) { state.result = null; out.innerHTML = '<p class="tr-warn">' + esc(err.message) + '</p>'; return; }
        state.picks = new Set(state.result.features.map((f, i) => (f.target && f.status !== 'lost' ? i : -1)).filter(i => i >= 0));
        show();
      } else if (b && b.dataset.tr === 'add' && state.result) {
        const list = CB.transfer.featuresToAdd(state.result, [...state.picks]);
        if (list.length) options.addFeatures(list);
        state.result = null; state.picks.clear(); show();
      }
    });
    box.addEventListener('change', e => {
      const k = e.target.dataset && e.target.dataset.pick;
      if (k === undefined) return;
      if (e.target.checked) state.picks.add(Number(k)); else state.picks.delete(Number(k));
      const add = out.querySelector('[data-tr="add"]');
      if (add) { add.disabled = !state.picks.size; add.textContent = 'Add ' + (state.picks.size || '') + ' selected'; }
    });
    refresh();
    return { refresh };
  }
  V.createTransferPane = createTransferPane;
})(self);
