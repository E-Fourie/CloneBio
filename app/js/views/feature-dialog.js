// The window for changing an annotation or a primer: double-click one in the map or the sequence.
//
//   CloneBio.views.editFeature({ feature, length, circular, onSave(changes), onDelete() })
// `changes` is { name, type, strand, locations, color, note }; locations is a list of { from, to } (0-based, half-open), one for each part.
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const TYPES = ['CDS', 'gene', 'promoter', 'terminator', 'rep_origin', 'regulatory', 'enhancer', 'RBS', 'sig_peptide', 'polyA_signal', 'protein_bind', 'tag', 'misc_recomb', 'misc_feature', 'repeat_region', 'primer_bind', 'intron', 'exon'];

  function editFeature(o) {
    const dlg = document.getElementById('dlg-feature');
    if (!dlg || dlg.open) return;
    const f = o.feature, isPrimer = f.type === 'primer_bind', parts = f.locations;
    const types = TYPES.includes(f.type) ? TYPES : TYPES.concat(f.type);
    const note = (f.qualifiers.note || []).join('\n');
    dlg.querySelector('#fd-title').textContent = isPrimer ? 'Primer' : o.isNew ? 'New annotation' : 'Annotation';
    const body = dlg.querySelector('#fd-body');
    body.innerHTML =
      '<div class="fe-grid"><label>Name<input id="fe-name" value="' + esc(f.name) + '" autocomplete="off"></label>' +
      '<label>Type<select id="fe-type">' + types.map(t => '<option value="' + esc(t) + '"' + (t === f.type ? ' selected' : '') + '>' + esc(t) + '</option>').join('') + '</select></label>' +
      '<label>Direction<select id="fe-strand"><option value="1"' + (f.strand > 0 ? ' selected' : '') + '>Forward (top strand)</option><option value="-1"' + (f.strand < 0 ? ' selected' : '') + '>Reverse (bottom strand)</option><option value="0"' + (f.strand === 0 ? ' selected' : '') + '>No direction</option></select></label>' +
      '<label>Colour<input id="fe-color" type="color" value="' + esc(/^#[0-9a-f]{6}$/i.test(f.color || '') ? f.color : '#b8bec6') + '"></label>' +
      '<div class="fe-wide fe-segs"><div class="fe-seg-head"><b>Position</b><span id="fe-total" class="fe-note"></span><span class="tb-spacer"></span><button type="button" id="fe-addseg">Add a part</button></div><div id="fe-segrows"></div></div>' +
      '<label class="fe-wide">Notes<textarea id="fe-note" rows="3" spellcheck="false">' + esc(note) + '</textarea></label></div>' +
      '<p class="fe-error" id="fe-error" role="alert"></p>';
    const err = body.querySelector('#fe-error');
    // the parts of the annotation, one row each, in 1-based positions. A part can be split in two, removed, or added.
    let segs = parts.map(l => ({ from: l.from + 1, to: l.to === 0 ? o.length : l.to }));
    const rowsEl = body.querySelector('#fe-segrows');
    const size = g => (g.from <= g.to ? g.to - g.from + 1 : o.length - g.from + 1 + g.to);
    function drawSegs() {
      rowsEl.innerHTML = segs.map((g, i) => '<div class="fe-seg" data-i="' + i + '"><span class="fe-seg-n">' + (i + 1) + '</span><input type="number" data-k="from" min="1" max="' + o.length + '" value="' + g.from + '" aria-label="Part ' + (i + 1) + ' starts at base"><span>to</span><input type="number" data-k="to" min="1" max="' + o.length + '" value="' + g.to + '" aria-label="Part ' + (i + 1) + ' ends at base"><span class="fe-seg-size">' + (size(g) >= 0 ? sizeCloneBio.numfmt.format((g)) + ' bp' : '') + '</span><button type="button" data-act="split" title="Split this part in two"' + (size(g) < 2 ? ' disabled' : '') + '>Split</button><button type="button" data-act="del" title="Remove this part"' + (segs.length < 2 ? ' disabled' : '') + '>×</button></div>').join('');
      const tot = segs.reduce((t, g) => t + Math.max(0, size(g)), 0);
      body.querySelector('#fe-total').textContent = segs.length > 1 ? segs.length + ' parts, ' + CloneBio.numfmt.format(tot) + ' bp in all' : '';
    }
    rowsEl.addEventListener('change', e => { const row = e.target.closest('.fe-seg'); if (!row) return; const v = CloneBio.numfmt.intFromInput(e.target); if (v >= 1) segs[Number(row.dataset.i)][e.target.dataset.k] = Math.min(o.length, v); drawSegs(); });
    rowsEl.addEventListener('click', e => {
      const b = e.target.closest('button'); if (!b) return;
      const i = Number(b.closest('.fe-seg').dataset.i), g = segs[i];
      if (b.dataset.act === 'del' && segs.length > 1) segs.splice(i, 1);
      else if (b.dataset.act === 'split' && g.from < g.to) { const m = Math.floor((g.from + g.to) / 2); segs.splice(i, 1, { from: g.from, to: m }, { from: m + 1, to: g.to }); }
      drawSegs();
    });
    body.querySelector('#fe-addseg').onclick = () => { const l = segs[segs.length - 1]; const from = Math.min(o.length, l.to + 1); segs.push({ from, to: Math.min(o.length, from + 9) }); drawSegs(); };
    drawSegs();
    // an intron is a black bar, so it has no colour
    body.querySelector('#fe-color').addEventListener('input', e => { e.target.dataset.touched = '1'; });      // an untouched colour is left as it was
    const typeSel = body.querySelector('#fe-type'), colourLabel = body.querySelector('#fe-color').closest('label');
    const syncColour = () => { colourLabel.style.display = /intron/i.test(typeSel.value) ? 'none' : ''; };
    typeSel.addEventListener('change', syncColour); syncColour();
    const finish = () => { dlg.removeEventListener('keydown', onKey); dlg.removeEventListener('cancel', cancel); save.onclick = cancelBtn.onclick = del.onclick = null; if (dlg.open) dlg.close(); };
    const save = dlg.querySelector('#fd-save'), cancelBtn = dlg.querySelector('#fd-cancel'), del = dlg.querySelector('#fd-delete');
    const cancel = e => { if (e) e.preventDefault(); finish(); };
    const commit = () => {
      // a position typed but not yet confirmed (Enter pressed straight away) counts too
      rowsEl.querySelectorAll('.fe-seg').forEach(row => row.querySelectorAll('input[data-k]').forEach(inp => { const v = CloneBio.numfmt.intFromInput(inp); if (v >= 1 && segs[Number(row.dataset.i)]) segs[Number(row.dataset.i)][inp.dataset.k] = Math.min(o.length, v); }));
      const name = body.querySelector('#fe-name').value.trim();
      if (!name) { err.textContent = 'Give it a name.'; return; }
      const out = { name, type: body.querySelector('#fe-type').value, strand: CloneBio.numfmt.fromInput(body.querySelector('#fe-strand')), color: body.querySelector('#fe-color').dataset.touched ? body.querySelector('#fe-color').value : (f.color || body.querySelector('#fe-color').value), note: body.querySelector('#fe-note').value.trim() };
      const locs = [];
      for (const g of segs) {
        if (!(g.from >= 1 && g.to >= 1 && g.from <= o.length && g.to <= o.length)) { err.textContent = 'The positions must be between 1 and ' + o.length + '.'; return; }
        if (g.from > g.to && !o.circular) { err.textContent = 'A part must start before it ends (only a circular sequence can run over the origin).'; return; }
        locs.push({ from: g.from - 1, to: g.to });
      }
      // the parts of one annotation may not share bases (a part may still run over the end of a circular sequence)
      const clash = CB.layout.partsOverlap(segs, o.length);
      if (clash) {
        err.textContent = 'Part ' + (clash.a + 1) + ' (' + segs[clash.a].from + ' to ' + segs[clash.a].to + ') and part ' + (clash.b + 1) + ' (' + segs[clash.b].from + ' to ' + segs[clash.b].to + ') overlap, and the parts of one annotation cannot share bases.' +
          (clash.part != null ? ' Part ' + (clash.part + 1) + ' can end at ' + clash.endAtMost + ' at the latest.' : '');
        return;
      }
      out.locations = locs;
      finish();
      o.onSave(out);
    };
    const onKey = e => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey || e.target.tagName === 'INPUT')) { e.preventDefault(); commit(); } else if (e.key === 'Escape') cancel(e); };
    save.onclick = commit; cancelBtn.onclick = cancel;
    del.style.display = o.isNew ? 'none' : '';
    del.onclick = () => { finish(); if (o.onDelete) o.onDelete(); };
    dlg.addEventListener('keydown', onKey); dlg.addEventListener('cancel', cancel);
    dlg.showModal();
    body.querySelector('#fe-name').select();
  }

  V.editFeature = editFeature;
})(self);
