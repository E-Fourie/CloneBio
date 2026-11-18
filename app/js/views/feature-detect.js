// "Find known features" for the Features tab: finds known features in the sequence and lets you add the ones you want.
// The library is built in (see scripts/gen-features.js).
//
//   const d = CloneBio.views.createFeatureDetect(container, { getDoc(), addFeatures(list) });
//   d.refresh();
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const F = CB.featuredetect;
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  function createFeatureDetect(container, options) {
    const state = { identity: 95, orfs: false, minCodons: 100, results: null, picked: new Set(), message: '' };
    container.textContent = '';
    const el = document.createElement('div');
    el.className = 'fd';
    container.appendChild(el);

    function draw() {
      const lib = root.CloneBioData.features;
      let h = '<div class="fd-bar"><label class="wb-check"><input type="checkbox" data-orfs="1"' + (state.orfs ? ' checked' : '') + '> Also list open reading frames of at least <input class="wb-search fd-min" type="number" min="30" max="2000" data-min="1" value="' + state.minCodons + '" aria-label="Smallest ORF in codons"> codons</label></div>';
      h += '<p class="fd-note">Choose <b>Sequence &gt; Find Known Features</b> to look for ' + lib.length + ' common features, peptide tags and well-known proteins on both strands. A match must be the whole feature, with only a few base changes.</p>';
      if (state.message) h += '<p class="fd-msg">' + esc(state.message) + '</p>';
      if (state.results) {
        const r = state.results;
        if (!r.length) h += '<p class="fd-note">No features from the library were found.</p>';
        else {
          h += '<table class="wb-table"><thead><tr><th>Add</th><th>Feature</th><th>Type</th><th>Where</th></tr></thead><tbody>' + r.map((x, i) =>
            '<tr class="' + (x.existing ? 'fd-have' : '') + '"><td><input type="checkbox" data-i="' + i + '"' + (state.picked.has(i) ? ' checked' : '') + (x.existing ? ' disabled' : '') + ' aria-label="Add ' + esc(x.name) + '"></td><td>' + esc(x.name) + (x.existing ? ' <span class="fd-tag">already annotated</span>' : '') + '</td><td>' + esc(x.type) + '</td><td>' + (x.from + 1) + '..' + (x.to === 0 ? options.getDoc().seq.length : x.to) + (x.strand < 0 ? ' (reverse)' : '') + '</td></tr>').join('') + '</tbody></table>' +
            '<div class="fd-bar"><button type="button" class="primary" data-act="add"' + (state.picked.size ? '' : ' disabled') + '>Add ' + state.picked.size + ' selected</button><button type="button" data-act="all">Select all new</button></div>';
        }
      }
      el.innerHTML = h;
    }

    function detect() {
      const doc = options.getDoc(), lib = root.CloneBioData.features;
      state.results = F.detect(doc, lib, { minIdentity: 0.95 }).concat(F.detectProteins(doc, root.CloneBioData.proteinFeatures || []), F.detectTags(doc, root.CloneBioData.proteinTags || [])).sort((a, b) => a.from - b.from);
      if (state.orfs) {
        const covered = x => state.results.some(r => !r.orf && Math.min(r.to <= r.from ? doc.seq.length : r.to, x.to <= x.from ? doc.seq.length : x.to) - Math.max(r.from, x.from) > 0.5 * x.codons * 3);
        const found = CB.orfs.findOrfs(doc.seq.toUpperCase(), { minCodons: state.minCodons, circular: !!doc.circular })
          .map(o => ({ name: 'ORF (' + (o.codons - 1) + ' aa)', type: 'CDS', from: o.from, to: o.to, strand: o.strand, length: o.codons * 3, orf: true, existing: false }));
        for (const x of found) x.existing = covered(x) || (doc.features || []).some(f => f.type === 'CDS' && f.strand === x.strand && f.locations.some(l => l.from === x.from && l.to === x.to));
        state.results = state.results.concat(found).sort((a, b) => a.from - b.from);
      }
      state.picked = new Set(); state.message = '';
      state.results.forEach((x, i) => { if (!x.existing && !x.orf) state.picked.add(i); });
    }

    el.addEventListener('click', e => {
      const b = e.target.closest('[data-act]');
      if (!b) return;
      const a = b.dataset.act, doc = options.getDoc();
      if (a === 'detect') { detect(); draw(); }
      else if (a === 'all') { state.picked = new Set(state.results.map((x, i) => (x.existing ? -1 : i)).filter(i => i >= 0)); draw(); }
      else if (a === 'add') {
        const n = doc.seq.length;
        const feats = [...state.picked].map(i => state.results[i]).map(x => ({ type: x.type, name: x.name, strand: x.strand, locations: [{ from: x.from, to: x.to, strand: x.strand }], qualifiers: { label: [x.name], note: [x.protein ? 'recognised by its protein (' + (x.accession || 'reference protein') + ')' : 'found by feature detection'] } }));
        options.addFeatures(feats);
        state.message = 'Added ' + feats.length + ' annotation' + (feats.length === 1 ? '' : 's') + '.';
        detect(); draw();
      }
    });
    el.addEventListener('change', e => {
      const t = e.target;
      if (t.dataset.orfs) { state.orfs = t.checked; if (state.results) { detect(); } draw(); }
      else if (t.dataset.min) state.minCodons = Math.max(30, CloneBio.numfmt.fromInput(t) || 100);
      else if (t.hasAttribute('data-pct')) state.identity = CloneBio.numfmt.fromInput(t) || 95;
      else if (t.dataset.i != null) { if (t.checked) state.picked.add(Number(t.dataset.i)); else state.picked.delete(Number(t.dataset.i)); draw(); }
    });
    draw();
    return { refresh() { draw(); }, run() { detect(); draw(); return state.results; } };
  }

  V.createFeatureDetect = createFeatureDetect;
})(self);
