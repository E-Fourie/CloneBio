// The Protein tab: what a protein is like (mass, charge, hydropathy, ...), and moving between protein and DNA.
//   in a protein file   properties, hydropathy plot, back-translation to DNA for a chosen host
//   in a DNA file       pick a coding feature: its protein's properties, how well the codons suit a host,
//                       the protein as a new tab, and a re-coded DNA for another host
//
//   const p = CloneBio.views.createProteinPane(container, { getDoc() -> doc, openDoc(doc), getEnzymeLists() -> [[label, [names]]] });
//   p.show();  p.setSelection(range);  p.destroy();
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const P = CB.protein, C = CB.codon, dna = CB.dna;
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = (n, d) => (Number.isFinite(n) ? CloneBio.numfmt.format(n, { maximumFractionDigits: d == null ? 0 : d, minimumFractionDigits: d == null ? 0 : d }) : '–');

  const cdsLength = (doc, f) => f.locations.reduce((s, l) => s + (l.from <= l.to ? l.to - l.from : doc.seq.length - l.from + l.to), 0);

  function createProteinPane(container, options) {
    const D = CB.defaults;
    const state = { vpos: '', vlen: 1, vbases: '', feature: null, host: D.get('codonHost'), window: Number(D.get('hydropathyWindow')) || 9, mode: D.get('codonMode'), seed: Number(D.get('codonSeed')) || 1, avoidText: D.get('codonAvoid'), result: null, error: '' };
    if (!C.list().some(t => t.id === state.host)) state.host = 'e_coli';
    container.textContent = '';
    const el = document.createElement('div');
    el.className = 'pp';
    container.appendChild(el);

    // the calculators at the foot of the tab (views/protein-tools.js); the node survives each redraw of this pane
    const toolsHost = document.createElement('div');
    const tools = V.createProteinTools(toolsHost, { openDoc: d => options.openDoc(d) });
    const isProtein = () => options.getDoc().molecule === 'protein';
    const cdsList = () => options.getDoc().features.filter(f => f.type === 'CDS');

    // The protein being looked at, with its DNA when it came from a coding feature.
    function source() {
      const doc = options.getDoc();
      if (doc.molecule === 'protein') return { name: doc.name, protein: doc.seq, dna: null };
      const list = cdsList();
      if (!list.length) return null;
      const f = list.find(x => x.id === state.feature) || list[0];
      state.feature = f.id;
      // joins (exons), strands, codon_start and transl_table are honoured (core/gencode.js)
      const t = CB.gencode.translateCds(doc, f);
      return { name: f.name || doc.name, protein: t.protein.replace(/\*+$/, ''), dna: t.dna, feature: f, partial: t.partial, notes: t.notes, table: t.table, splitCodons: t.splitCodons };
    }

    function draw() {
      const doc = options.getDoc(), src = source();
      if (!src) { el.innerHTML = '<h2>Protein</h2><p class="cl-help">This sequence has no coding feature (CDS) to look at. Add a CDS annotation in the Features tab, or open a protein file.</p>'; el.appendChild(toolsHost); tools.render({ seq: '', name: '' }); return; }
      const props = P.properties(src.protein);
      let h = '<h2>Protein</h2>';
      if (!isProtein()) {
        h += '<div class="cl-grid"><label>Coding feature<select class="wb-select" data-f="feature">' + cdsList().map(f => '<option value="' + f.id + '"' + (f.id === state.feature ? ' selected' : '') + '>' + esc(f.name) + ' · ' + fmt(cdsLength(doc, f)) + ' bp</option>').join('') + '</select></label>' +
          '<label>Host for codon use<select class="wb-select" data-f="host">' + C.list().map(t => '<option value="' + t.id + '"' + (t.id === state.host ? ' selected' : '') + '>' + esc(t.name) + '</option>').join('') + '</select></label></div>';
        if (src.partial) h += '<p class="bl-error">This feature is not a whole number of codons (' + src.dna.length + ' bases), so its last bases are left out of the protein.</p>';
        if (src.table !== 1) h += '<p class="cl-note">Translated with genetic code table ' + src.table + ' (' + esc(CB.gencode.get(src.table).name) + ').</p>';
        if (src.splitCodons.length) h += '<p class="cl-note">' + src.splitCodons.length + (src.splitCodons.length === 1 ? ' codon is' : ' codons are') + ' split across a join in this feature and read through it.</p>';
        h += variantSection(doc, src);
      }
      h += '<div class="pp-stats">' + [
        ['Length', fmt(props.length) + ' aa'],
        ['Mass', fmt(props.mass / 1000, 2) + ' kDa (' + fmt(props.mass, 1) + ' Da)'],
        ['Isoelectric point (pI)', fmt(props.pI, 2)],
        ['Charge at pH 7', fmt(props.charge7, 1)],
        ['Extinction at 280 nm', fmt(props.extinctionReduced) + ' (all Cys reduced) · ' + fmt(props.extinctionOxidised) + ' (all Cys as cystines) M⁻¹cm⁻¹'],
        ['A280 of 1 mg/mL', props.mass ? fmt(props.extinctionReduced / props.mass, 2) + ' to ' + fmt(props.extinctionOxidised / props.mass, 2) : '–'],
        ['GRAVY (hydropathy)', fmt(props.gravy, 3)],
        ['Instability index', fmt(props.instability, 1) + (props.instability > 40 ? ' (above 40: predicted unstable)' : ' (40 or below: predicted stable)')],
        ['Aliphatic index', fmt(props.aliphatic, 1)]
      ].map(([k, v]) => '<div class="pp-stat"><span>' + k + '</span><b>' + v + '</b></div>').join('') + '</div>';
      if (props.unknown.length) h += '<p class="cl-note">Left out of these figures because they are not the 20 standard amino acids: ' + esc(props.unknown.join(', ')) + '.</p>';
      h += '<p class="cl-note">Figures follow ExPASy ProtParam methods (mass from free amino acids less water; Pace et al. extinction; Kyte–Doolittle hydropathy; Guruprasad instability). They describe the plain chain: tags, cleavage, modifications and folding change real values.</p>';
      h += '<h3>Hydropathy</h3><div class="cl-grid"><label>Window (residues)<input class="wb-search" type="number" min="3" max="41" step="2" data-f="window" value="' + state.window + '"></label></div><div class="pp-plot">' + plot(src.protein) + '</div>';
      h += '<h3>Composition</h3><div class="pp-comp">' + props.composition.map(c => '<span title="' + c.aa + ': ' + c.count + '"><i style="height:' + Math.round(Math.min(100, c.percent * 5)) + 'px"></i>' + c.aa + '<small>' + fmt(c.percent, 1) + '</small></span>').join('') + '</div>';
      h += '<div class="cl-actions">' + (isProtein() ? '' : '<button type="button" data-act="open-protein">Open this protein as a new tab</button>') + '</div>';

      // codon use and DNA design
      if (src.dna) {
        const a = C.cai(src.dna, state.host);
        h += '<h3>Codon use in ' + esc(C.table(state.host).name) + '</h3><p>Codon adaptation index <b>' + fmt(a.cai, 2) + '</b> (1 means every codon is the host\'s favourite; counted over ' + fmt(a.counted) + ' codons) · GC content <b>' + fmt(C.gc(src.dna), 1) + '%</b></p>';
      }
      h += '<h3>' + (src.dna ? 'Re-code for a host' : 'Back-translate to DNA') + '</h3><p class="cl-help">Makes DNA that codes for this protein using a host\'s codon preferences' + (src.dna ? '' : ' (choose the host, then press the button)') + '. Optionally it avoids enzyme sites, so the result can be cut and joined cleanly. The protein stays exactly the same.</p>' +
        '<div class="cl-grid">' + (src.dna ? '' : '<label>Host<select class="wb-select" data-f="host">' + C.list().map(t => '<option value="' + t.id + '"' + (t.id === state.host ? ' selected' : '') + '>' + esc(t.name) + '</option>').join('') + '</select></label>') +
        '<label>Codon choice<select class="wb-select" data-f="mode"><option value="most"' + (state.mode === 'most' ? ' selected' : '') + '>Always the favourite codon</option><option value="weighted"' + (state.mode === 'weighted' ? ' selected' : '') + '>Mixed in proportion to host use</option></select></label>' +
        (state.mode === 'weighted' ? '<label>Seed (same seed, same DNA)<input class="wb-search" type="number" min="1" data-f="seed" value="' + state.seed + '"></label>' : '') +
        '<label>Avoid sites of' + V.enzymeChipsHtml('data-f="avoid"', state.avoidText) + '</label></div>' +
        '<div class="cl-actions"><button type="button" class="primary" data-act="design">' + (src.dna ? 'Re-code the DNA' : 'Back-translate') + '</button></div>';
      if (state.error) h += '<p class="bl-error">' + esc(state.error) + '</p>';
      if (state.result) {
        const r = state.result;
        h += '<div class="cl-product"><div class="cl-ptitle"><b>' + fmt(r.dna.length) + ' bp</b> · CAI ' + fmt(r.cai, 2) + ' · GC ' + fmt(r.gc, 1) + '%' + (r.changed ? ' · ' + r.changed + ' codon' + (r.changed === 1 ? '' : 's') + ' changed to remove sites' : '') + '</div>' +
          (r.remaining.length ? '<p class="bl-error">Could not remove: ' + esc([...new Set(r.remaining.map(x => x.enzyme + ' at ' + (x.from + 1)))].join(', ')) + '. These need a change to the protein or another seed.</p>' : '') +
          '<pre class="pp-dna">' + esc(r.dna.replace(/(.{60})/g, '$1\n')) + '</pre><button type="button" data-act="open-dna">Open as a new sequence</button></div>';
      }
      el.innerHTML = h;
      el.appendChild(toolsHost);
      tools.render({ seq: src.protein, name: src.name });
    }

    // S13: what a change to the DNA does to this coding feature
    const WORDS = { synonymous_variant: 'Silent: the same amino acid', missense_variant: 'Missense: a different amino acid', stop_gained: 'Stop gained: the protein ends early', stop_lost: 'Stop lost: the protein runs on', start_lost: 'Start lost: the first codon no longer starts translation', frameshift_variant: 'Frameshift: the reading frame changes', inframe_insertion: 'In-frame insertion', inframe_deletion: 'In-frame deletion', inframe_indel: 'In-frame replacement of a different length', intron: 'Between two parts of the feature (an intron)', spans_junction: 'Touches a join of the feature; not worked out', outside: 'Outside this feature' };
    function variantSection(doc, src) {
      let h = '<h3>Effect of a change</h3><p class="cl-help">Type where a change is and what replaces the bases there; the effect on this protein is worked out by rule. Leave "Bases replaced" at 0 to insert.</p>' +
        '<div class="cl-grid"><label>At base<input class="wb-search" type="number" min="1" data-f="vpos" value="' + esc(state.vpos) + '"></label><label>Bases replaced<input class="wb-search" type="number" min="0" data-f="vlen" value="' + esc(state.vlen) + '"></label><label>New bases<input class="wb-search" data-f="vbases" value="' + esc(state.vbases) + '" placeholder="e.g. T, or leave empty to delete"></label></div>';
      if (state.vpos === '') return h;
      try {
        const pos = CloneBio.numfmt.num(state.vpos) - 1, len = Math.max(0, CloneBio.numfmt.num(state.vlen) || 0);
        const ref = doc.seq.slice(pos, pos + len).toUpperCase();
        const e = CB.variant.effect(doc, src.feature, { pos, ref, alt: String(state.vbases || '').toUpperCase().replace(/[^ACGTN]/g, '') });
        h += '<div class="pp-stats"><div class="pp-stat"><span>Effect</span><b>' + esc(WORDS[e.consequence] || e.consequence) + '</b></div>' + (e.hgvs ? '<div class="pp-stat"><span>Protein change</span><b>' + esc(e.hgvs) + '</b></div>' : '') + (e.refCodon && e.altCodon ? '<div class="pp-stat"><span>Codon</span><b>' + esc(e.refCodon) + ' → ' + esc(e.altCodon) + '</b></div>' : '') + (e.so ? '<div class="pp-stat"><span>Sequence Ontology term (UNVERIFIED id)</span><b>' + esc(e.so) + '</b></div>' : '') + '</div>';
        if (e.notes.length) h += '<p class="cl-note">' + esc(e.notes.join(' ')) + '</p>';
      } catch (err) { h += '<p class="bl-error">' + esc(err.message) + '</p>'; }
      return h;
    }

    function plot(seq) {
      const w = Math.max(3, Math.min(41, state.window | 1)), v = P.hydropathy(seq, w), W = 720, H = 170, L = 36, B = 22, T = 8;
      const pts = v.map((y, i) => (y == null || !Number.isFinite(y) ? null : [L + (i / Math.max(1, v.length - 1)) * (W - L - 6), T + ((4.5 - y) / 9) * (H - T - B)])).filter(Boolean);
      if (pts.length < 2) return '<p class="cl-note">The protein is shorter than the window.</p>';
      const zero = T + (4.5 / 9) * (H - T - B);
      let s = '<svg viewBox="0 0 ' + W + ' ' + H + '" class="pp-svg" role="img" aria-label="Hydropathy plot"><line x1="' + L + '" x2="' + (W - 6) + '" y1="' + zero + '" y2="' + zero + '" class="pp-zero"/>';
      for (const t of [-4, -2, 2, 4]) s += '<text x="' + (L - 6) + '" y="' + (T + ((4.5 - t) / 9) * (H - T - B) + 4) + '" text-anchor="end" class="pp-tick">' + t + '</text>';
      s += '<text x="' + (L - 6) + '" y="' + (zero + 4) + '" text-anchor="end" class="pp-tick">0</text>';
      const step = seq.length > 600 ? 100 : seq.length > 200 ? 50 : 20;
      for (let p = step; p < seq.length; p += step) { const x = L + (p / Math.max(1, seq.length - 1)) * (W - L - 6); s += '<text x="' + x + '" y="' + (H - 6) + '" text-anchor="middle" class="pp-tick">' + p + '</text>'; }
      return s + '<polyline class="pp-line" points="' + pts.map(p => p[0].toFixed(1) + ',' + p[1].toFixed(1)).join(' ') + '"/><text x="' + (W - 6) + '" y="' + (T + 10) + '" text-anchor="end" class="pp-tick">hydrophobic ↑</text></svg>';
    }

    function design() {
      const src = source();
      state.error = ''; state.result = null;
      const names = String(state.avoidText || '').split(/[\s,;]+/).filter(Boolean);
      const bad = names.filter(n => !CB.enzymes.byName[n]);
      if (bad.length) { state.error = 'Not an enzyme: ' + bad.join(', '); return; }
      try { state.result = C.backTranslate(src.protein, { table: state.host, mode: state.mode, seed: CloneBio.numfmt.num(state.seed) || 1, avoid: names, stop: true }); }
      catch (e) { state.error = e.message; }
    }

    el.addEventListener('change', e => {
      const f = e.target.dataset.f;
      if (!f) return;
      state[f === 'avoid' ? 'avoidText' : f] = f === 'feature' ? CloneBio.numfmt.fromInput(e.target) : e.target.value;
      if (f === 'feature') state.result = null;
      if (f === 'window') state.window = Math.max(3, Math.min(41, CloneBio.numfmt.fromInput(e.target) || 9));
      draw();
    });
    el.addEventListener('click', e => {
      const b = e.target.closest('[data-act]');
      if (!b) return;
      const src = source();
      if (b.dataset.act === 'open-protein') options.openDoc({ name: src.name + ' protein', molecule: 'protein', seq: src.protein, features: [], circular: false });
      else if (b.dataset.act === 'design') { design(); draw(); }
      else if (b.dataset.act === 'open-dna' && state.result) {
        const n = state.result.dna.length;
        options.openDoc({ name: src.name + ' (' + C.table(state.host).name.split(' ').slice(0, 2).join(' ') + ')', molecule: 'DNA', seq: state.result.dna, circular: false, features: [{ type: 'CDS', name: src.name, strand: 1, locations: [{ from: 0, to: n, strand: 1 }], qualifiers: { label: [src.name], translation: [src.protein] } }] });
      }
    });
    draw();

    return {
      show() { draw(); },
      // A selection that lies inside a coding feature picks that feature.
      setSelection(r) {
        if (!r || isProtein()) return;
        const f = cdsList().find(x => x.locations.some(l => l.from <= r.from && r.to <= l.to));
        if (f && f.id !== state.feature) { state.feature = f.id; state.result = null; }
      },
      destroy() { tools.destroy(); container.textContent = ''; }
    };
  }

  V.createProteinPane = createProteinPane;
})(self);
