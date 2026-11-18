// The Cloning tab: plan a construct from the sequences that are open. Four methods:
//   restriction  cut a vector and an insert with enzymes and ligate them
//   golden       Type IIS assembly of several parts (the first is the destination vector)
//   overlap      homology (overlap) assembly, and primers with the overlapping tails it needs
//   ends         TA or blunt insertion into a vector at a chosen place
//   synthesis    Synthesis check: limits, a fragment splitter and order lists
//   crispr       CRISPR guides: find, score by a stated heuristic, count off-targets in a given sequence, clone as oligos
//   recombinase  Cre-lox and FLP-FRT products, Gateway-style site pairing, attB primers, TOPO-style ends (core/recombinase.js); site sequences marked UNVERIFIED where not checked
// Nothing here changes an open sequence: each product is offered as a new, unsaved sequence.
//
//   const c = CloneBio.views.createCloningTab(host, { getSequences() -> [{ tabId, name, doc }], openDoc(doc) });
//   (options also takes saveFile(name, bytes, ext) for order lists)
//   c.refresh();  c.destroy();
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const dna = CB.dna, enz = CB.enzymes, A = CB.assembly, C = CB.cloning, K = CB.codon, M = CB.methylation;
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = n => CloneBio.numfmt.format(n);
  // The options for designing overlap primers. The melting-temperature conditions come from Settings (through
  // thermo.loadConditions, the one place that reads them), so cloning no longer falls back to built-in defaults.
  function primerOptions(overlap, store) { return { overlap, conditions: CB.thermo.loadConditions(store) }; }

  const METHODS = [
    ['restriction', 'Restriction cloning'],
    ['golden', 'Golden Gate'],
    ['overlap', 'Overlap assembly'],
    ['ends', 'TA / blunt'],
    ['ligation', 'Ligation calculator'],
    ['mutagenesis', 'Mutagenesis'],
    ['library', 'Degenerate library'],
    ['primers', 'Primer design'],
    ['diagnostic', 'Diagnostic digest'],
    ['synthesis', 'Synthesis check'],
    ['crispr', 'CRISPR guides'],
    ['recombinase', 'Recombinases']
  ];
  // what each wizard does, in a few words, and a small picture of it
  const SVG = body => '<svg viewBox="0 0 24 24" width="26" height="26" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + body + '</svg>';
  const ABOUT = {
    restriction: ['Cut with enzymes and join the ends that match', SVG('<path d="M3 8h7M14 8h7M3 16h7M14 16h7"/><path d="M12 4v16" stroke-dasharray="2 2.4"/>')],
    golden: ['Several parts joined through their overhangs', SVG('<rect x="2.5" y="8" width="5.5" height="8" rx="1.5"/><rect x="9.25" y="8" width="5.5" height="8" rx="1.5"/><rect x="16" y="8" width="5.5" height="8" rx="1.5"/>')],
    overlap: ['Pieces that share matching ends', SVG('<rect x="2.5" y="5.5" width="13" height="5.5" rx="2.5"/><rect x="8.5" y="13" width="13" height="5.5" rx="2.5"/>')],
    ends: ['Put an insert into one opened place', SVG('<path d="M8 5.2A8 8 0 1 0 16 5.2"/><rect x="9.5" y="2.5" width="5" height="5" rx="1.2"/>')],
    ligation: ['How much insert to add', SVG('<rect x="5" y="3" width="14" height="18" rx="2"/><path d="M8 7h8M8 12h2M12 12h2M8 16h2M12 16h2"/>')],
    mutagenesis: ['Change, delete or insert bases with the right method', SVG('<path d="M4 8h16M4 16h16"/><path d="M12 8v8" stroke-dasharray="2 2.4"/><circle cx="12" cy="12" r="2.2"/>')],
    library: ['Degenerate codons and how many clones to pick', SVG('<path d="M5 20V10M10 20V5M15 20V13M20 20V8"/>')],
    primers: ['Primers for a region, with masks and variants avoided', SVG('<path d="M3 8h13l-3-3M21 16H8l3 3"/>')],
    diagnostic: ['Enzymes that tell the right clone from wrong ones', SVG('<path d="M7 3v18M12 3v18M17 3v18"/><path d="M5 8h4M10 14h4M15 6h4" />')],
    synthesis: ['Check a sequence against synthesis limits and split it', SVG('<path d="M4 7h16M4 12h10M4 17h13"/>')],
    crispr: ['Find guides, count off-targets, clone the oligos', SVG('<circle cx="12" cy="12" r="8"/><path d="M12 2v5M12 17v5M2 12h5M17 12h5"/>')],
    recombinase: ['Cre-lox, FLP-FRT, Gateway-style and TOPO-style planning', SVG('<path d="M4 8h6l4 8h6"/><path d="M4 16h6l4-8h6"/>')]
  };

  function createCloningTab(host, options) {
    const lookup = new Map(enz.catalog.map(e => [e.name.toLowerCase(), e.name]));
    if (!document.getElementById('cb-enzymes')) {
      const dl = document.createElement('datalist');
      dl.id = 'cb-enzymes';
      for (const e of enz.catalog) dl.appendChild(new Option(e.name));
      document.body.appendChild(dl);
    }
    const state = {
      method: 'restriction',
      restriction: { vector: '', vEnz: '', insert: '', iEnz: '', vPick: null, iPick: null, n: 1 },
      codon: { host: CB.defaults.get('codonHost'), mode: CB.defaults.get('codonMode'), seed: Number(CB.defaults.get('codonSeed')) || 1, avoid: CB.defaults.get('codonAvoid') },
      golden: { enzyme: CB.defaults.get('ggEnzyme') || 'BsaI', parts: [{ tabId: '', pick: null, left: '', right: '' }, { tabId: '', pick: null, left: '', right: '' }] },
      overlap: { overlap: Number(CB.defaults.get('overlapBases')) || 30, minOverlap: Number(CB.defaults.get('overlapMin')) || 15, preset: '', pieces: [{ tabId: '', from: '', to: '', flip: false, mode: 'pcr', enzymes: '' }, { tabId: '', from: '', to: '', flip: false, mode: 'pcr', enzymes: '' }] },
      ends: { vector: '', insert: '', mode: 'ta', pos: 1, remove: 0, enzyme: '' },
      ligation: { vectorBp: 3000, vectorNg: 50, insertBp: 1000, ratio: 3 },
      design: {
        mutagenesis: { tab: '', type: 'substitution', from: '1', to: '3', seq: '', method: '', cdsFrom: '1', cdsTo: '', codons: '', scheme: 'NNK' },
        library: { scheme: 'NNK', custom: '', sites: 1, coverage: 95, want: '' },
        primers: { tab: '', from: '1', to: '100', pmin: 100, pmax: 1000, tmopt: 60, masks: '', variants: '', soft: false },
        diagnostic: { tab: '', alt1: '', alt2: '' },
        synthesis: { tab: '', profile: 'generic-gene-fragment', limits: {}, enzymes: 'BsaI BsmBI BbsI SapI' },
        recombinase: { kind: 'cre', action: 'plan', tab: '', tab2: '', gw: 'LR', sitesA: '', sitesB: '', fwd: '', rev: '', topo: 'ta', polymerase: 'proofreading' },
        crispr: { tab: '', pam: 'spcas9', from: '', to: '', u6: true, picked: '', against: '', maxMismatch: 3, overhang: 'u6-cacc', topOv: '', botOv: '', extraG: 'auto' }
      }
    };
    let result = null;   // { html, products: [doc] } for the method on show

    host.textContent = '';
    const rootEl = document.createElement('div');
    rootEl.className = 'cl';
    host.appendChild(rootEl);
    rootEl.innerHTML = '<header class="cl-top"><div><h2>Cloning wizards</h2><p class="cl-sub">Plan a construct on screen: pick the sequences, choose how to join them, and see the pieces and the result.</p></div>' + (options.onClose ? '<button type="button" class="cl-close" data-cl="close" aria-label="Close">×</button>' : '') + '</header>' +
      '<div class="cl-scroll"><div class="cl-methods" role="tablist" aria-label="Cloning method"></div>' +
      '<ol class="cl-steps" aria-label="Steps"></ol>' +
      '<section class="cl-card cl-sources" aria-label="Sequences to use"></section>' +
      '<section class="cl-card cl-form"></section><div class="cl-result" aria-live="polite"></div></div>' +
      '<footer class="cl-foot" aria-label="What is being built"></footer>';
    const methodsEl = rootEl.querySelector('.cl-methods'), formEl = rootEl.querySelector('.cl-form'), resultEl = rootEl.querySelector('.cl-result'), sourcesEl = rootEl.querySelector('.cl-sources'), stepsEl = rootEl.querySelector('.cl-steps'), footEl = rootEl.querySelector('.cl-foot');

    // DNA tabs can be used as they are. Protein tabs are turned into DNA here with the codon choice below, so a protein can go
    // straight into a wizard.
    // sequences from the open tabs, and files brought in here with "Add files" (they are not opened as tabs)
    const files = [];
    let nextFile = 1;
    const everything = () => options.getSequences().concat(files);
    const seqs = () => everything().filter(s => s.doc.molecule !== 'protein');
    const proteins = () => everything().filter(s => s.doc.molecule === 'protein');
    const isProteinTab = id => proteins().some(s => String(s.tabId) === String(id));
    const rawTab = id => everything().find(s => String(s.tabId) === String(id));
    const avoidNames = extra => [...new Set(enzNames(state.codon.avoid).names.concat(extra || []))];
    // The DNA made for a protein tab, wrapped for the method that will use it (`wrap(cds)` -> { dna, warnings }).
    function derive(entry, wrap, avoid) {
      const c = state.codon;
      const r = K.backTranslate(entry.doc.seq, { table: c.host, mode: c.mode, seed: CloneBio.numfmt.num(c.seed) || 1, avoid: avoidNames(avoid), stop: true });
      const w = wrap ? wrap(r.dna) : { dna: r.dna, warnings: [] };
      const doc = { name: entry.name + ' (' + K.table(c.host).name.split(' ').slice(0, 2).join(' ') + ' codons)', molecule: 'DNA', circular: false, seq: w.dna, primers: [], meta: {},
        features: [{ id: 1, type: 'CDS', name: entry.name, strand: 1, locations: [{ from: w.dna.indexOf(r.dna), to: w.dna.indexOf(r.dna) + r.dna.length, strand: 1 }], qualifiers: {}, color: CB.formats.colorForType('CDS') }] };
      derivedNotes.push(entry.name + ': protein turned into ' + fmt(r.dna.length) + ' bp of DNA for ' + K.table(c.host).name + ' (codon adaptation ' + r.cai.toFixed(2) + ', GC ' + r.gc.toFixed(1) + '%' + (r.changed ? ', ' + r.changed + ' codon' + (r.changed === 1 ? '' : 's') + ' changed to avoid sites' : '') + ').');
      for (const x of r.remaining) derivedNotes.push(entry.name + ': could not avoid a ' + x.enzyme + ' site at ' + (x.from + 1) + '.');
      for (const x of w.warnings) derivedNotes.push(entry.name + ': ' + x);
      return { tabId: entry.tabId, name: doc.name, doc };
    }
    let derivedNotes = [];
    // a sequence by tab: proteins are turned into DNA using the wrapper given by the method
    const byTab = (id, wrap, avoid) => {
      const raw = rawTab(id);
      if (!raw) return undefined;
      return raw.doc.molecule === 'protein' ? derive(raw, wrap, avoid) : raw;
    };
    // only Type IIS enzymes (those that cut outside their own site) can do Golden Gate: the usual ones first, then the rest
    const iisOptions = chosen => {
      const GGN = CB.enzymelists.GG.filter(n => CB.enzymes.byName[n]);
      const rest = CB.enzymes.prototypes.filter(x => CB.enzymes.isTypeIIS(x) && !GGN.includes(x.name)).map(x => x.name).sort((a, b) => a.localeCompare(b));
      const opt = n => '<option' + (n === chosen ? ' selected' : '') + '>' + esc(n) + '</option>';
      return '<optgroup label="Usual for Golden Gate">' + GGN.map(opt).join('') + '</optgroup><optgroup label="Other Type IIS enzymes">' + rest.map(opt).join('') + '</optgroup>';
    };
    const enzNames = text => {
      const names = [], bad = [];
      for (const w of String(text || '').split(/[\s,;]+/).filter(Boolean)) { const n = lookup.get(w.toLowerCase()); if (n) { if (!names.includes(n)) names.push(n); } else bad.push(w); }
      return { names, bad };
    };
    // `kind` is 'vector' when only DNA makes sense there
    function seqSelect(field, selected, noProtein) {
      const list = seqs(), prots = noProtein ? [] : proteins();
      if (!list.length && !prots.length) return '<select class="wb-select" disabled><option>(no sequences open)</option></select>';
      const opt = (s, unit) => '<option value="' + s.tabId + '"' + (String(s.tabId) === String(selected) ? ' selected' : '') + '>' + esc(s.name) + ' · ' + fmt(s.doc.seq.length) + unit + '</option>';
      return '<select class="wb-select" ' + field + '>' + list.map(s => opt(s, ' bp ' + (s.doc.circular ? '(circular)' : '(linear)'))).join('') +
        (prots.length ? '<optgroup label="Proteins (turned into DNA here)">' + prots.map(s => opt(s, ' aa')).join('') + '</optgroup>' : '') + '</select>';
    }
    // a chosen sequence that is still open, or the first open one
    function valid(id, fallbackIndex) { const s = rawTab(id) || seqs()[fallbackIndex || 0]; return s ? String(s.tabId) : ''; }

    function drawMethods() {
      methodsEl.textContent = '';
      for (const [id, label] of METHODS) {
        const b = document.createElement('button');
        b.type = 'button'; b.setAttribute('role', 'tab');
        b.innerHTML = '<span class="cl-m-icon">' + ABOUT[id][1] + '</span><span class="cl-m-text"><b>' + label + '</b><small>' + ABOUT[id][0] + '</small></span>';
        b.className = 'cl-method' + (state.method === id ? ' active' : '');
        b.setAttribute('aria-selected', String(state.method === id));
        b.onclick = () => { state.method = id; result = null; draw(); };
        methodsEl.appendChild(b);
      }
    }

    // The restriction wizard takes several inserts. Insert 1 keeps the original field names (insert, iEnz, iPick) and the later
    // ones add a number (insert2, iEnz2, iPick2, ...), so they all go through the same handlers.
    const insKeys = k => (k === 0 ? { tab: 'insert', enz: 'iEnz', pick: 'iPick' } : { tab: 'insert' + (k + 1), enz: 'iEnz' + (k + 1), pick: 'iPick' + (k + 1) });
    const resetPicks = () => { const r = state.restriction; r.vPick = null; for (let k = 0; k < r.n; k++) r[insKeys(k).pick] = null; };

    // ── forms ──
    function formHtml() {
      const m = state.method;
      if (m === 'ligation') {
        const s = state.ligation, r = C.ligation({ vectorBp: CloneBio.numfmt.num(s.vectorBp), vectorNg: CloneBio.numfmt.num(s.vectorNg), insertBp: CloneBio.numfmt.num(s.insertBp), ratio: CloneBio.numfmt.num(s.ratio) });
        return '<p class="cl-help">How much insert to add to a ligation for the molar ratio you want (1 bp of double-stranded DNA is taken as 650 g/mol).</p>' +
          '<div class="cl-grid"><label>Vector length (bp)<input class="wb-search" type="number" min="1" data-l="vectorBp" value="' + esc(s.vectorBp) + '"></label><label>Vector amount (ng)<input class="wb-search" type="number" min="0" step="any" data-l="vectorNg" value="' + esc(s.vectorNg) + '"></label>' +
          '<label>Insert length (bp)<input class="wb-search" type="number" min="1" data-l="insertBp" value="' + esc(s.insertBp) + '"></label><label>Insert : vector molar ratio<input class="wb-search" type="number" min="0" step="any" data-l="ratio" value="' + esc(s.ratio) + '"></label></div>' +
          '<div class="cl-product">' + (r ? '<b>Insert needed: ' + r.insertNg.toFixed(r.insertNg < 10 ? 2 : 1) + ' ng</b> (' + r.insertPmol.toFixed(3) + ' pmol) with ' + r.vectorPmol.toFixed(3) + ' pmol of vector.' : 'Enter all four numbers.') + '</div>';
      }
      if (m === 'library') return designForm(m);
      if (!seqs().length && !proteins().length) return '<p class="cl-note">Open the sequences you want to join (as tabs) and come back here.</p>';
      if (DESIGN.includes(m)) return designForm(m);
      if (m === 'restriction') {
        const s = state.restriction;
        const pane = (label, field, enzKey, sel, noProtein, role, tools) => '<div class="cl-pane" data-role="' + (role || field) + '"><div class="cl-pane-head"><span>' + label + '</span>' + (tools || '') + '</div><label class="cl-pane-sel">' + seqSelect('data-f="' + field + '"', sel, noProtein) + '</label>' +
          (isProteinTab(sel) ? '<p class="cl-help">This protein is turned into DNA with the enzyme sites added at its ends.</p>' : '<div class="cl-picker" data-picker="' + field + '" data-enz="' + enzKey + '"></div>') +
          '<label>Cut with' + CB.views.enzymeChipsHtml('data-f="' + enzKey + '"', s[enzKey]) + '</label></div>';
        const many = s.n > 1;
        const insertPanes = Array.from({ length: s.n }, (_, k) => {
          const key = insKeys(k);
          const tools = many ? '<span class="cl-pane-tools"><button type="button" data-ins-move="' + k + ':-1" aria-label="Move this insert earlier"' + (k === 0 ? ' disabled' : '') + '>↑</button><button type="button" data-ins-move="' + k + ':1" aria-label="Move this insert later"' + (k === s.n - 1 ? ' disabled' : '') + '>↓</button>' + (k > 0 ? '<button type="button" data-ins-del="' + k + '" aria-label="Remove this insert">×</button>' : '') + '</span>' : '';
          return pane(many ? 'Insert ' + (k + 1) : 'Insert', key.tab, key.enz, s[key.tab], false, 'insert', tools);
        }).join('');
        return '<p class="cl-help">Click up to two enzyme sites on each map (or type enzymes below), then find the products: each sequence is cut and the pieces whose ends match are joined. Add more inserts to join several pieces in one ligation: they go in between the vector\'s ends in the order shown (use the arrows to change it), each with its own enzymes. Dam/Dcm methylation is not applied to the cutting here; any enzyme that would be blocked is flagged in the result.</p>' +
          '<div class="cl-split cl-split-many' + (many ? ' multi' : '') + '">' + pane('Vector', 'vector', 'vEnz', s.vector, true) + insertPanes + '</div>' +
          '<div class="cl-actions"><button type="button" data-add-ins="1"' + (s.n >= 6 ? ' disabled' : '') + '>+ Add another insert</button><button type="button" class="primary" data-run="1">Find products</button></div>';
      }
      if (m === 'golden') {
        const s = state.golden;
        if (!enz.isTypeIIS(enz.byName[s.enzyme])) s.enzyme = 'BsaI';      // an old setting that is not a Type IIS enzyme cannot be used here
        return '<p class="cl-help">Each sequence is cut with a Type IIS enzyme: the shared one below, or its own if you choose one for that row (for example when the vector needs a different enzyme from the parts). The piece that has lost every site is kept, and pieces join through their matching overhangs. The first sequence is the destination vector; the others are parts.</p>' +
          '<div class="cl-grid"><label>Enzyme<select class="wb-select" data-f="enzyme">' + iisOptions(s.enzyme) + '</select></label></div>' +
          '<div class="cl-rows">' + s.parts.map((p, i) => '<div class="cl-row"><span class="cl-n">' + (i === 0 ? 'Vector' : 'Part ' + i) + '</span>' + seqSelect('data-part="' + i + '"', p.tabId, i === 0) + '<label class="cl-mini">enzyme<select class="wb-select" data-part="' + i + '" data-pf3="enzyme"><option value="">same as above</option>' + CB.enzymelists.GG.map(n => '<option' + (n === p.enzyme ? ' selected' : '') + '>' + n + '</option>').join('') + '</select></label>' + (i > 0 && isProteinTab(p.tabId) ? '<label class="cl-mini">left overhang<input class="wb-search" data-part="' + i + '" data-pf2="left" maxlength="4" placeholder="4 bases" value="' + esc(p.left || '') + '"></label><label class="cl-mini">right overhang<input class="wb-search" data-part="' + i + '" data-pf2="right" maxlength="4" placeholder="4 bases" value="' + esc(p.right || '') + '"></label>' : '') + (s.parts.length > 2 ? '<button type="button" data-del-part="' + i + '" aria-label="Remove this part">×</button>' : '') + '</div>').join('') + '</div>' +
          '<div class="cl-actions"><button type="button" data-add-part="1">+ Add a part</button><button type="button" class="primary" data-run="1">Assemble</button></div>';
      }
      if (m === 'overlap') {
        const s = state.overlap;
        return '<p class="cl-help">List the pieces in the order they should join around the circle. <b>Assemble</b> joins pieces that already share a matching end. <b>Design primers</b> adds the overlapping tails needed to make pieces amplified by PCR join their neighbours. A piece can also be cut out of a plasmid with enzymes: the largest piece that results is used as it is.</p>' +
          '<div class="cl-grid"><label>Kit preset (generic values)<select class="wb-select" data-o="preset"><option value="">None: the overlap length below</option>' + Object.values(CB.overlapdesign.PRESETS).map(x => '<option value="' + x.id + '"' + (s.preset === x.id ? ' selected' : '') + '>' + esc(x.label + ' (' + x.minOverlap + '–' + x.maxOverlap + ' bases)') + '</option>').join('') + '</select></label><label>Overlap at each joint (bases)<input class="wb-search" type="number" min="10" max="80" data-o="overlap" value="' + s.overlap + '"></label><label>Smallest overlap to accept (bases)<input class="wb-search" type="number" min="8" max="60" data-o="minOverlap" value="' + s.minOverlap + '"></label></div>' +
          '<div class="cl-rows">' + s.pieces.map((p, i) => '<div class="cl-row cl-piece">' + '<span class="cl-n">' + (i + 1) + '</span>' + seqSelect('data-piece="' + i + '" data-pf="tabId"', p.tabId) +
            '<label class="cl-mini">from<input class="wb-search" data-piece="' + i + '" data-pf="from" placeholder="1" value="' + esc(p.from) + '"></label><label class="cl-mini">to<input class="wb-search" data-piece="' + i + '" data-pf="to" placeholder="end" value="' + esc(p.to) + '"></label>' +
            '<label class="wb-check"><input type="checkbox" data-piece="' + i + '" data-pf="flip"' + (p.flip ? ' checked' : '') + '> reverse</label>' +
            '<select class="wb-select" data-piece="' + i + '" data-pf="mode"><option value="pcr"' + (p.mode === 'pcr' ? ' selected' : '') + '>amplify by PCR</option><option value="fixed"' + (p.mode === 'fixed' ? ' selected' : '') + '>use as it is</option><option value="digest"' + (p.mode === 'digest' ? ' selected' : '') + '>cut with enzymes</option></select>' +
            (p.mode === 'digest' ? '<label class="cl-mini">cut with' + CB.views.enzymeChipsHtml('data-piece="' + i + '" data-pf="enzymes"', p.enzymes) + '</label>' : '') +
            (s.pieces.length > 2 ? '<button type="button" data-del-piece="' + i + '" aria-label="Remove this piece">×</button>' : '') + '</div>').join('') + '</div>' +
          '<div class="cl-actions"><button type="button" data-add-piece="1">+ Add a piece</button><button type="button" data-run="assemble">Assemble</button><button type="button" class="primary" data-run="primers">Design primers</button></div>';
      }
      const s = state.ends;
      return '<p class="cl-help">Open the vector at one place (optionally removing some bases) and put the insert in. TA cloning needs a single 3′ A on the insert (as Taq makes) and 3′ T ends on the vector.</p>' +
        '<div class="cl-grid"><label>Vector' + seqSelect('data-e="vector"', s.vector, true) + '</label><label>Insert' + seqSelect('data-e="insert"', s.insert) + '</label>' +
        '<label>Open the vector after base<input class="wb-search" type="number" min="0" data-e="pos" value="' + s.pos + '"></label><label>Bases to remove there<input class="wb-search" type="number" min="0" data-e="remove" value="' + s.remove + '"></label>' +
        '<label>Or open the vector with an enzyme' + CB.views.enzymeChipsHtml('data-e="enzyme"', s.enzyme) + '</label><label>Ends<select class="wb-select" data-e="mode"><option value="ta"' + (s.mode === 'ta' ? ' selected' : '') + '>TA (single A / T overhang)</option><option value="blunt"' + (s.mode === 'blunt' ? ' selected' : '') + '>Blunt</option></select></label></div>' +
        '<div class="cl-actions"><button type="button" class="primary" data-run="1">Find products</button></div>';
    }

    // The codon choice shown when a protein is among the chosen sources.
    function usesProtein() {
      const m = state.method;
      if (DESIGN.includes(m)) return false;
      if (m === 'restriction') return Array.from({ length: state.restriction.n }, (_, k) => isProteinTab(state.restriction[insKeys(k).tab])).some(Boolean);
      if (m === 'golden') return state.golden.parts.some((p, i) => i > 0 && isProteinTab(p.tabId));
      if (m === 'overlap') return state.overlap.pieces.some(p => isProteinTab(p.tabId));
      return isProteinTab(state.ends.insert);
    }
    function codonPanel() {
      const c = state.codon;
      return '<div class="cl-codon"><h3>Codon choice for the protein</h3><p class="cl-help">A protein is turned into DNA for the host below. Sites of the enzymes this method uses are avoided automatically, and you can add more.' + (state.method === 'golden' ? ' Each protein part gets the enzyme\'s sites and the two overhangs you type, so cutting releases it ready to join.' : '') + (state.method === 'restriction' ? ' The insert gets the first insert enzyme\'s site at its start and the second\'s at its end.' : '') + '</p><div class="cl-grid">' +
        '<label>Host<select class="wb-select" data-c="host">' + K.list().map(t => '<option value="' + t.id + '"' + (t.id === c.host ? ' selected' : '') + '>' + esc(t.name) + '</option>').join('') + '</select></label>' +
        '<label>Codon choice<select class="wb-select" data-c="mode"><option value="most"' + (c.mode === 'most' ? ' selected' : '') + '>Always the favourite codon</option><option value="weighted"' + (c.mode === 'weighted' ? ' selected' : '') + '>Mixed in proportion to host use</option></select></label>' +
        (c.mode === 'weighted' ? '<label>Seed<input class="wb-search" type="number" min="1" data-c="seed" value="' + c.seed + '"></label>' : '') +
        '<label>Also avoid sites of' + CB.views.enzymeChipsHtml('data-c="avoid"', c.avoid) + '</label></div></div>';
    }

    // ── design tools (Wave 1 spec 04): mutagenesis, degenerate library, primer design, diagnostic digest ──
    const DESIGN = ['mutagenesis', 'library', 'primers', 'diagnostic', 'synthesis', 'crispr', 'recombinase'];
    const opt = (v, label, cur) => '<option value="' + esc(v) + '"' + (String(v) === String(cur) ? ' selected' : '') + '>' + esc(label) + '</option>';
    const inp = (key, label, val, extra) => '<label>' + label + '<input class="wb-search" data-n="' + key + '" value="' + esc(val) + '"' + (extra || '') + '></label>';
    const range1 = text => String(text || '').split(/[\s,;]+/).filter(Boolean).map(x => { const m = /^(\d+)(?:-(\d+))?$/.exec(x); return m ? { from: Number(m[1]) - 1, to: CloneBio.numfmt.num(m[2] || m[1]) } : null; }).filter(Boolean);
    const riskHtml = list => list && list.length ? '<h3>What could go wrong</h3><ul class="cl-notes">' + list.map(r => '<li><b>' + esc(r.severity) + '</b> · ' + esc(r.message) + '</li>').join('') + '</ul>' : '';
    const D = () => state.design;
    function designForm(m) {
      const s = D()[m];
      const help = t => '<p class="cl-help">' + t + '</p>';
      if (m === 'recombinase') return recombinaseForm(s, help);
      if (m === 'synthesis') {
        const prof = CB.synthesis.withLimits(s.profile, s.limits);
        const NAMES = { minLength: 'Shortest allowed', maxLength: 'Longest allowed', gcMin: 'GC at least', gcMax: 'GC at most', homopolymerMax: 'Longest run of one base', repeatMin: 'Report repeats of', windowSize: 'GC window', windowGcMin: 'Window GC at least', windowGcMax: 'Window GC at most', overlap: 'Overlap between fragments' };
        return help('Check a sequence against synthesis limits and split it into fragments that fit. <b>UNVERIFIED:</b> ' + esc(prof.basisText) + ' Edit any number to your supplier\'s current limit; an edited number is still shown as unverified here. To record a checked limit with its source and date, edit app/js/data/synthesis-profiles.js.') +
          '<div class="cl-grid"><label>Sequence' + seqSelect('data-n="tab"', s.tab, true) + '</label><label>Profile (generic, no supplier named)<select class="wb-select" data-n="profile">' + CB.synthesis.PROFILES.map(x => opt(x.id, x.label, s.profile)).join('') + '</select></label>' + inp('enzymes', 'Also report sites of (enzymes)', s.enzymes) + '</div>' +
          '<div class="cl-grid">' + Object.keys(prof.limits).map(k => '<label>' + esc(NAMES[k] || k) + ' (' + esc(prof.limits[k].unit) + ') · <span class="wb-flag">' + esc(prof.limits[k].status) + '</span><input class="wb-search" type="number" step="any" data-lim="' + esc(k) + '" value="' + esc(prof.limits[k].value) + '"></label>').join('') + '</div>' +
          '<div class="cl-actions"><button type="button" class="primary" data-run="1">Check</button><button type="button" data-act="split">Split into fragments</button></div>';
      }
      if (m === 'crispr') {
        const CR = CB.crispr, ov = CR.OVERHANGS.find(x => x.id === s.overhang) || CR.OVERHANGS[0];
        return help('Find guide sequences for a nuclease from its PAM, score them by plain rules (a heuristic, not a measured or published model), count near matches in a sequence you choose, and make the oligos that clone a guide. The PAM table is <b>UNVERIFIED</b> (written from memory, with its source shown). The off-target count looks only in the sequence you pick, never in a genome.') +
          '<div class="cl-grid"><label>Sequence to target' + seqSelect('data-n="tab"', s.tab, true) + '</label><label>Nuclease and PAM<select class="wb-select" data-n="pam">' + CR.PAMS.map(x => opt(x.id, x.nuclease + ' · ' + x.pam + (x.side === 'before' ? ' (PAM first)' : ''), s.pam)).join('') + '</select></label>' + inp('from', 'Region from base', s.from, ' type="number" min="1" placeholder="start"') + inp('to', 'to base', s.to, ' type="number" min="1" placeholder="end"') + '</div>' +
          '<div class="cl-grid"><label>Search for near matches in' + seqSelect('data-n="against"', s.against, true) + '</label>' + inp('maxMismatch', 'Mismatches allowed (0 to 5)', s.maxMismatch, ' type="number" min="0" max="5"') +
          '<label>Cloning overhangs<select class="wb-select" data-n="overhang">' + CR.OVERHANGS.map(x => opt(x.id, x.label, s.overhang)).join('') + '</select></label>' +
          (s.overhang === 'custom' ? inp('topOv', 'Top oligo 5′ overhang', s.topOv, ' maxlength="12"') + inp('botOv', 'Bottom oligo 5′ overhang', s.botOv, ' maxlength="12"') : '') +
          '<label>Extra 5′ G<select class="wb-select" data-n="extraG">' + [['auto', 'Add if the guide does not start with G'], ['always', 'Always add'], ['never', 'Never add']].map(([v, l]) => opt(v, l, s.extraG)).join('') + '</select></label></div>' +
          '<p class="cl-help">' + esc(ov.note) + '</p>' +
          '<div class="cl-actions"><button type="button" class="primary" data-run="1">Find guides</button></div>';
      }
      if (m === 'library') {
        const DG = CB.degenerate, info = DG.analyse(s.scheme), ms = DG.multiSite(Array.from({ length: Math.max(1, Math.min(8, CloneBio.numfmt.num(s.sites) || 1)) }, () => s.scheme), { coverage: (CloneBio.numfmt.num(s.coverage) || 95) / 100 });
        const rows = info.aas.map(a => '<tr><td>' + esc(a) + '</td><td>' + (info.perAa[a] || 0) + '</td><td>' + (100 * info.freq[a]).toFixed(1) + '%</td></tr>').join('') + (info.stops ? '<tr><td>stop</td><td>' + info.stops + '</td><td>' + (100 * info.pStop).toFixed(1) + '%</td></tr>' : '');
        return help('What a degenerate codon encodes, and how many clones to pick so that a given variant is likely to be in the library. Clones needed = ln(1 − P) / ln(1 − 1/N) for N equally likely variants (Bosley and Ostermeier 2005).') +
          '<div class="cl-grid"><label>Scheme<select class="wb-select" data-n="scheme">' + Object.keys(DG.SCHEMES).map(k => opt(k, k, s.scheme)).join('') + '</select></label>' +
          inp('custom', 'Or a codon (IUPAC)', s.custom, ' maxlength="3" placeholder="e.g. NNK"') + inp('sites', 'Sites randomised', s.sites, ' type="number" min="1" max="8"') + inp('coverage', 'Chance a variant is present (%)', s.coverage, ' type="number" min="50" max="99.9" step="any"') + '</div>' +
          '<div class="cl-product"><b>' + esc(info.name) + '</b>: ' + info.codons + ' codons, ' + info.nAA + ' amino acids' + (info.stops ? ', ' + info.stops + ' stop' + (info.stops === 1 ? '' : 's') : ', no stop') + '. ' + esc(info.about) + '</div>' +
          '<table class="wb-table cl-table"><thead><tr><th>Amino acid</th><th>Codons</th><th>Share of clones</th></tr></thead><tbody>' + rows + '</tbody></table>' +
          '<div class="cl-product"><b>' + ms.sites + ' site' + (ms.sites === 1 ? '' : 's') + ':</b> ' + fmt(ms.variantsDna) + ' DNA variants, ' + fmt(ms.variantsProtein) + ' protein variants. Pick about <b>' + fmt(ms.clonesDna) + '</b> clones to cover each DNA variant with ' + esc(s.coverage) + '% probability (' + fmt(ms.clonesProtein) + ' for the protein variants, if all were equally likely). Chance a clone has a stop codon at some site: ' + (100 * ms.pStop).toFixed(1) + '%.</div>' +
          '<div class="cl-find"><label>Find a codon for these amino acids' + '<input class="wb-search" data-n="want" value="' + esc(s.want) + '" placeholder="e.g. ADEG"></label></div>' + (s.want ? (() => { const f = DG.findCodon({ want: s.want }); return f ? '<div class="cl-product"><b>' + esc(f.codon) + '</b> encodes ' + esc(f.aas.join(' ')) + ' (' + f.codons + ' codons, ' + f.extra + ' extra amino acid' + (f.extra === 1 ? '' : 's') + ').</div>' : '<p class="cl-none">No degenerate codon covers exactly those without a stop.</p>'; })() : '');
      }
      if (m === 'mutagenesis') {
        const sat = s.type === 'saturation';
        return help('Choose the change; the methods are ranked for it and the primers for the one you pick are designed. Positions are numbered from 1. Saturation mutagenesis replaces whole codons of a coding sequence with a degenerate codon.') +
          '<div class="cl-grid"><label>Sequence' + seqSelect('data-n="tab"', s.tab, true) + '</label>' +
          '<label>Change<select class="wb-select" data-n="type">' + [['substitution', 'Substitution'], ['deletion', 'Deletion'], ['insertion', 'Insertion'], ['saturation', 'Saturation (degenerate codons)']].map(([v, l]) => opt(v, l, s.type)).join('') + '</select></label>' +
          (sat ? inp('cdsFrom', 'Coding sequence starts at base', s.cdsFrom, ' type="number" min="1"') + inp('cdsTo', 'and ends at base', s.cdsTo, ' type="number" min="1"') + inp('codons', 'Codons (numbers, e.g. 12 15 20)', s.codons) + '<label>Scheme<select class="wb-select" data-n="scheme">' + Object.keys(CB.degenerate.SCHEMES).map(k => opt(k, k, s.scheme)).join('') + '</select></label>'
            : s.type === 'insertion' ? inp('from', 'Insert after base', s.from, ' type="number" min="0"') + inp('seq', 'Bases to insert', s.seq)
            : inp('from', 'From base', s.from, ' type="number" min="1"') + inp('to', 'To base', s.to, ' type="number" min="1"') + (s.type === 'substitution' ? inp('seq', 'New bases', s.seq) : '')) +
          '<label>Method<select class="wb-select" data-n="method">' + [['', 'Best for this change']].concat(CB.mutagenesis.METHODS.map(x => [x, CB.mutagenesis.LABEL[x]])).map(([v, l]) => opt(v, l, s.method)).join('') + '</select></label></div>' +
          '<div class="cl-actions"><button type="button" class="primary" data-run="1">Design primers</button></div>';
      }
      if (m === 'primers') {
        return help('Primers for a region of a sequence. The product must contain the target. Masks are regions no primer may touch (for example repeats); variants are positions that differ between individuals, kept out of the last ' + 5 + ' bases of each primer. Give them as numbers or ranges from 1, e.g. 120-140, 300. To put a pair on the sequence as annotations, use the Design tab of its Primers tab.') +
          '<div class="cl-grid"><label>Template' + seqSelect('data-n="tab"', s.tab, true) + '</label>' + inp('from', 'Target from base', s.from, ' type="number" min="1"') + inp('to', 'to base', s.to, ' type="number" min="1"') +
          inp('pmin', 'Product at least (bp)', s.pmin, ' type="number" min="30"') + inp('pmax', 'Product at most (bp)', s.pmax, ' type="number" min="30"') + inp('tmopt', 'Primer Tm (°C)', s.tmopt, ' type="number" step="any"') +
          inp('masks', 'Masked regions', s.masks) + inp('variants', 'Variant positions', s.variants) + '<label class="wb-check"><input type="checkbox" data-n="soft"' + (s.soft ? ' checked' : '') + '> treat lower-case bases as masked</label></div>' +
          '<div class="cl-actions"><button type="button" class="primary" data-run="1">Design primers</button></div>';
      }
      return help('Pick enzymes that tell the right construct from wrong ones on a gel. Give the expected product and up to two wrong ones (the empty vector, the insert the other way round).') +
        '<div class="cl-grid"><label>Expected product' + seqSelect('data-n="tab"', s.tab, true) + '</label><label>Wrong product 1' + seqSelect('data-n="alt1"', s.alt1, true) + '</label><label>Wrong product 2' + seqSelect('data-n="alt2"', s.alt2, true) + '</label></div>' +
        '<div class="cl-actions"><button type="button" class="primary" data-run="1">Find enzymes</button></div>';
    }
    const primerTable = ps => '<table class="wb-table cl-table"><thead><tr><th>Primer</th><th>Sequence (5′ → 3′)</th><th>Length</th><th>Tm (pairing part)</th><th>Role</th></tr></thead><tbody>' + ps.map(p => '<tr><td>' + esc(p.name) + '</td><td class="mono">' + esc(p.seq) + '</td><td>' + p.length + '</td><td>' + (isFinite(p.tm) ? p.tm.toFixed(1) + ' °C' : '') + '</td><td>' + esc(p.role) + '</td></tr>').join('') + '</tbody></table>';
    let diagLast = null;       // the sequences and enzyme sets behind the table on screen, for its Show on gel buttons

    // ── Wave 2 spec 02: synthesis check and CRISPR guides ──
    const VERDICT = { pass: '✓ Pass', warn: '! Warning', fail: '✗ Fail' };
    const cell = x => '<span' + (x === 'fail' ? ' class="wb-flag"' : '') + '>' + VERDICT[x] + '</span>';
    let splitNow = false, pickNow = '';
    let synLast = null, crLast = null;
    // the notice for every place an order file is made; the links open only after the person confirms (the desktop shell asks)
    function screeningHtml() {
      const S = CB.orderexport.SCREENING;
      return '<div class="cl-product cl-screen"><b>Screen before you order</b><p class="cl-help">' + esc(S.notice) + '</p><ul class="cl-notes">' + S.services.map(x => '<li><a href="' + esc(x.url) + '" target="_blank" rel="noopener noreferrer">' + esc(x.name) + '</a> · ' + esc(x.about) + '</li>').join('') + '</ul></div>';
    }
    // a short "How this was worked out" block: fixed-rule sentences from core/explain.js, every number read from the result
    function explainHtml(spec, r) {
      try {
        const ex = CB.explain.explainConstruct({ spec, result: r });
        return ex && ex.sentences.length ? '<details class="cl-explain"><summary>How this was worked out</summary><p class="cl-help">' + esc(ex.text) + '</p></details>' : '';
      } catch (_) { return ''; }
    }
    function flash(text) {
      for (const old of resultEl.querySelectorAll('[data-flash]')) old.remove();
      const d = document.createElement('div'); d.className = 'cl-product'; d.dataset.flash = '1'; d.textContent = text;
      resultEl.insertBefore(d, resultEl.firstChild);
    }
    const cdsOf = doc => (doc.features || []).filter(f => f.type === 'CDS' && f.locations && f.locations.length === 1 && f.locations[0].from < f.locations[0].to).map(f => ({ from: f.locations[0].from, to: f.locations[0].to, strand: f.strand === -1 || f.locations[0].strand === -1 ? -1 : 1 }));
    const saveCsv = (name, text) => { if (options.saveFile) options.saveFile(name, new TextEncoder().encode(text), 'csv'); };
    // silent changes in every single-exon coding feature of a sequence; the result is offered as a new, unsaved sequence
    function domesticateEntry(entry, enzymeNames) {
      const doc = entry.doc, D8 = CB.domesticate;
      let seq = doc.seq, changed = 0;
      const notes = [];
      const cds = cdsOf(doc);
      if (!cds.length) return { notes: [entry.name + ' has no coding feature (CDS) that runs in one piece, so there is nothing to change silently.'], changed: 0 };
      for (const c of cds) {
        const r = D8.domesticate(seq, { enzymes: enzymeNames, cds: { from: c.from, to: c.to }, strand: c.strand, circular: !!doc.circular, host: state.codon.host });
        seq = r.seq; changed += r.changes.length;
      }
      const left = D8.listSites(seq.toUpperCase(), !!doc.circular, enzymeNames.map(n => enz.byName[n]).filter(Boolean));
      notes.push(entry.name + ': ' + changed + ' codon' + (changed === 1 ? '' : 's') + ' changed silently (the protein is unchanged).' + (left.length ? ' ' + left.length + ' site' + (left.length === 1 ? '' : 's') + ' could not be removed safely: ' + left.map(x => x.enzyme + ' at ' + (x.from + 1)).join(', ') + '.' : ' ' + enzymeNames.join(' and ') + ' now cut' + (enzymeNames.length === 1 ? 's' : '') + ' nowhere in it.') + ' Check the result for your host: a silent change can still affect expression.');
      if (!changed) return { notes, changed };
      const nd = Object.assign({}, doc, { name: doc.name + ' (sites removed)', seq, features: JSON.parse(JSON.stringify(doc.features || [])), primers: JSON.parse(JSON.stringify(doc.primers || [])), meta: {} });
      return { doc: nd, notes, changed };
    }
    function synthesisRun() {
      const s = D().synthesis, t = rawTab(s.tab);
      if (!t || t.doc.molecule === 'protein') return '<p class="cl-none">Choose a DNA sequence.</p>';
      const SY = CB.synthesis, prof = SY.withLimits(s.profile, s.limits), names = enzNames(s.enzymes).names;
      const r = SY.check(t.doc.seq, prof, { enzymes: names });
      const broken = r.issues.filter(i => i.severity !== 'low').length;
      let html = '<div class="cl-product"><b>' + esc(t.name) + ' against ' + esc(prof.label) + '</b> · ' + fmt(r.stats.length) + ' bp · GC ' + (r.stats.gc || 0).toFixed(1) + '% · longest run ' + (r.stats.longestRun || 0) + '<span>' + (r.ok ? '✓ No limit is broken.' : '✗ ' + broken + ' limit' + (broken === 1 ? ' is' : 's are') + ' broken.') + '</span><span class="cl-help">' + esc(r.basisText) + '</span></div>';
      if (r.issues.length) html += '<h3>Issues</h3><ul class="cl-notes">' + r.issues.map(i => '<li><b>' + esc(i.severity) + '</b> · ' + esc(i.message) + '</li>').join('') + '</ul>';
      if (r.issues.some(i => i.code === 'site') && cdsOf(t.doc).length) html += '<div class="cl-product"><button type="button" data-act="dom-syn">Remove the sites silently</button><span class="cl-help">Changes only synonymous codons of coding features; the result opens as a new, unsaved sequence.</span></div>';
      if (splitNow) {
        const sp = SY.split(t.doc.seq, prof, {});
        const frs = sp.fragments.map(f => ({ name: t.name + '_frag' + (f.index + 1), seq: f.seq, overlapNext: f.overlapNext, notes: f.issues.length ? f.issues.length + ' issue(s) against the limits' : '' }));
        synLast = { frs, name: t.name };
        const joinedOk = sp.fragments.length && SY.join(sp.fragments) === t.doc.seq.toUpperCase().replace(/\s+/g, '');
        html += '<h3>Fragments</h3>' + notes(sp.notes) + (sp.fragments.length ? '<table class="wb-table cl-table"><thead><tr><th>#</th><th>Bases</th><th>Length</th><th>Shared with next</th><th>Issues</th></tr></thead><tbody>' + sp.fragments.map(f => '<tr><td>' + (f.index + 1) + '</td><td>' + (f.from + 1) + '–' + f.to + '</td><td>' + f.length + ' bp</td><td>' + (f.overlapNext ? f.overlapNext + ' bp' : '') + '</td><td>' + (f.issues.length ? esc(f.issues.map(i => i.message).join(' ')) : 'None') + '</td></tr>').join('') + '</tbody></table><p class="cl-help">' + (joinedOk ? '✓ Joining the fragments on their overlaps gives back the sequence exactly.' : '✗ The fragments do not rebuild the sequence.') + ' ' + esc(sp.basisText) + '</p>' + (options.saveFile ? '<div class="cl-actions"><button type="button" data-act="syn-csv">Save fragment order list (CSV)</button></div>' : '') + screeningHtml() : '');
      } else synLast = null;
      return html;
    }

    // ── Wave 3 slice D (C10): recombinase-type cloning ──
    const SITE_RE = /(att[BPLR]\d+)\s*[:=]?\s*(\d+)\s*[-–]\s*(\d+)/g;
    const parseAttSites = text => { const out = []; let m; SITE_RE.lastIndex = 0; while ((m = SITE_RE.exec(String(text || '')))) out.push({ name: m[1], from: Number(m[2]) - 1, to: Number(m[3]) }); return out; };
    function recombinaseForm(s, help) {
      const RC = CB.recombinase, sys = s.kind === 'cre' || s.kind === 'flp';
      const status = id => { const st = RC.siteStatus(id); return id + ': ' + (st.verified ? 'checked (' + esc(st.checkedAgainst) + ', ' + esc(st.dateChecked) + ')' : '<b>UNVERIFIED</b> (written from memory)'); };
      let h = help('Plan recombinase-type cloning. Cre-lox and FLP-FRT: the products are written out from the sites found in your sequences. Gateway-style: which sites react and what each product holds; the att site sequences formed at the junctions are not written. TOPO-style: what the ends must look like. Recognition sequences are shown as checked or <b>UNVERIFIED</b> (' + status('loxP') + '; ' + status('FRT') + '; ' + status('attB1') + '; ' + status('attB2') + ').') +
        '<div class="cl-grid"><label>System<select class="wb-select" data-n="kind">' + [['cre', 'Cre-lox'], ['flp', 'FLP-FRT'], ['gateway', 'Gateway-style'], ['topo', 'TOPO-style ends']].map(([v, l]) => opt(v, l, s.kind)).join('') + '</select></label>';
      if (sys) h += '<label>Sequence' + seqSelect('data-n="tab"', s.tab, true) + '</label><label>What to plan<select class="wb-select" data-n="action">' + [['plan', 'Excision or inversion on this sequence'], ['integrate', 'Join a circle that has one site into this sequence'], ['exchange', 'Swap the cassettes between two sites of each']].map(([v, l]) => opt(v, l, s.action)).join('') + '</select></label>' + (s.action !== 'plan' ? '<label>Second sequence' + seqSelect('data-n="tab2"', s.tab2, true) + '</label>' : '');
      else if (s.kind === 'gateway') {
        h += '<label>Reaction<select class="wb-select" data-n="gw">' + [['LR', 'LR: entry clone with a destination vector'], ['BP', 'BP: attB product with a donor vector'], ['primers', 'attB primers for a gene']].map(([v, l]) => opt(v, l, s.gw)).join('') + '</select></label>';
        if (s.gw === 'primers') h += inp('fwd', 'Gene-specific forward primer', s.fwd) + inp('rev', 'Gene-specific reverse primer', s.rev);
        else h += '<label>' + (s.gw === 'LR' ? 'Entry clone' : 'attB product') + seqSelect('data-n="tab"', s.tab, true) + '</label>' + inp('sitesA', 'Its sites (name and bases from 1)', s.sitesA, ' placeholder="' + (s.gw === 'LR' ? 'attL1 401-500, attL2 1201-1300' : 'attB1 1-25, attB2 976-1000') + '"') +
          '<label>' + (s.gw === 'LR' ? 'Destination vector' : 'Donor vector') + seqSelect('data-n="tab2"', s.tab2, true) + '</label>' + inp('sitesB', 'Its sites', s.sitesB, ' placeholder="' + (s.gw === 'LR' ? 'attR1 1001-1100, attR2 2001-2100' : 'attP1 1001-1200, attP2 2001-2200') + '"');
      } else {
        h += '<label>Kind<select class="wb-select" data-n="topo">' + [['ta', 'TA'], ['blunt', 'Blunt'], ['directional', 'Directional']].map(([v, l]) => opt(v, l, s.topo)).join('') + '</select></label><label>Polymerase<select class="wb-select" data-n="polymerase">' + [['proofreading', 'Proofreading (blunt ends)'], ['taq', 'Not proofreading (3′ A)']].map(([v, l]) => opt(v, l, s.polymerase)).join('') + '</select></label>' +
          '<label>Insert (PCR product)' + seqSelect('data-n="tab"', s.tab, true) + '</label>' + inp('fwd', 'Forward primer, optional', s.fwd) + inp('rev', 'Reverse primer, optional', s.rev);
      }
      return h + '</div><div class="cl-actions"><button type="button" class="primary" data-run="1">Plan</button></div>';
    }
    function recombinaseRun() {
      const s = D().recombinase, RC = CB.recombinase, t = rawTab(s.tab), docs = [];
      const mk = (name, seq, circular) => { docs.push({ name, molecule: 'DNA', circular: !!circular, seq, features: [], primers: [], meta: {} }); return docs.length - 1; };
      const prod = p => { const i = mk(p.name, p.seq, p.circular); return '<div class="cl-product"><div class="cl-ptitle"><b>' + esc(p.name) + '</b> · ' + fmt(p.seq.length) + ' bp · ' + (p.circular ? 'circular' : 'linear') + '</div>' + (p.note ? '<p class="cl-note">' + esc(p.note) + '</p>' : '') + '<button type="button" data-open="' + i + '">Open as a new sequence</button></div>'; };
      const err = m => ({ html: '<p class="bl-error" role="alert">' + esc(m) + '</p>', docs });
      if (s.kind === 'cre' || s.kind === 'flp') {
        if (!t || t.doc.molecule === 'protein') return { html: '<p class="cl-none">Choose a DNA sequence.</p>', docs };
        const t2 = rawTab(s.tab2);
        if (s.action === 'plan') {
          const r = RC.recombinePlan(t.doc.seq, { system: s.kind, circular: !!t.doc.circular });
          const evs = r.events.map(e => '<h3>' + (e.type === 'excision' ? 'Excision' : 'Inversion') + ' between sites ' + (e.a + 1) + ' and ' + (e.b + 1) + '</h3>' + e.products.map(prod).join('')).join('');
          return { html: '<div class="cl-product"><b>' + esc(t.name) + '</b> · ' + r.sites.length + ' ' + esc(r.site) + ' site' + (r.sites.length === 1 ? '' : 's') + (r.sites.length ? ' at ' + r.sites.map(x => (x.from + 1) + '–' + x.to + (x.strand > 0 ? ' (forward)' : ' (reverse)')).join(', ') : '') + '</div>' + evs + notes(r.notes), docs };
        }
        if (!t2 || t2.doc.molecule === 'protein') return { html: '<p class="cl-none">Choose the second DNA sequence.</p>', docs };
        const r = s.action === 'integrate' ? RC.integrate({ seq: t.doc.seq, circular: !!t.doc.circular }, { seq: t2.doc.seq }, { system: s.kind }) : RC.exchange({ seq: t.doc.seq, circular: !!t.doc.circular }, { seq: t2.doc.seq, circular: !!t2.doc.circular }, { system: s.kind });
        if (r.error) return err(r.error);
        return { html: r.products.map(prod).join('') + notes(r.notes), docs };
      }
      if (s.kind === 'gateway') {
        if (s.gw === 'primers') {
          const r = RC.attbPrimers({ fwd: s.fwd, rev: s.rev });
          if (r.error) return err(r.error);
          return { html: '<div class="cl-product"><div class="cl-ptitle"><b>Primers with attB tails</b></div><table class="wb-table cl-table"><tbody><tr><th scope="row">Forward</th><td class="mono">' + esc(r.fwd) + '</td></tr><tr><th scope="row">Reverse</th><td class="mono">' + esc(r.rev) + '</td></tr></tbody></table></div>' + notes(r.notes), docs };
        }
        const t2 = rawTab(s.tab2);
        if (!t || !t2) return { html: '<p class="cl-none">Choose both sequences.</p>', docs };
        const r = RC.gatewayPlan({ reaction: s.gw, a: { name: t.name, seq: t.doc.seq, circular: !!t.doc.circular, sites: parseAttSites(s.sitesA) }, b: { name: t2.name, seq: t2.doc.seq, circular: !!t2.doc.circular, sites: parseAttSites(s.sitesB) } });
        if (!r.ok) return err(r.errors.join(' '));
        return { html: r.products.map(p => '<div class="cl-product"><div class="cl-ptitle"><b>' + esc(p.name) + '</b></div><p class="mono">' + esc(p.layout) + '</p><p class="cl-note">' + esc(p.note) + '</p>' + (p.parts.insert ? '<p class="cl-note">The insert is ' + fmt(p.parts.insert.seq.length) + ' bp' + (p.parts.insert.reversed ? ', reversed' : '') + ': ' + esc(p.parts.insert.label) + '.</p>' : '') + '</div>').join('') + notes(r.notes), docs };
      }
      if (!t || t.doc.molecule === 'protein') return { html: '<p class="cl-none">Choose a DNA sequence.</p>', docs };
      const r = RC.topoPlan({ kind: s.topo, seq: t.doc.seq, fwd: s.fwd, rev: s.rev, polymerase: s.polymerase });
      if (!r.ok) return err(r.error);
      return { html: '<div class="cl-product"><b>' + esc(t.name) + '</b> · ' + esc(s.topo) + ' topoisomerase-type cloning</div>' + (r.warnings.length ? '<h3>Check</h3>' + notes(r.warnings) : '') + '<h3>Steps</h3>' + notes(r.steps) + (r.primers.fwd ? '<p class="cl-note">Forward primer: <span class="mono">' + esc(r.primers.fwd) + '</span></p>' : ''), docs };
    }

    function crisprRun() {
      const s = D().crispr, t = rawTab(s.tab);
      if (!t || t.doc.molecule === 'protein') return '<p class="cl-none">Choose a DNA sequence.</p>';
      const CR = CB.crispr, spec = CR.pamOf(s.pam), n = t.doc.seq.length;
      const region = s.from !== '' || s.to !== '' ? { from: Math.max(1, CloneBio.numfmt.int(s.from) || 1) - 1, to: Math.min(n, CloneBio.numfmt.int(s.to) || n) } : null;
      const guides = CR.findGuides(t.doc.seq, { pam: s.pam, circular: !!t.doc.circular, region });
      let html = notes([CR.HEURISTIC_TEXT, spec.nuclease + ' ' + spec.pam + ': ' + spec.source + ' (UNVERIFIED: written from memory).']);
      if (!guides.length) return html + '<p class="cl-none">No ' + esc(spec.pam) + ' site was found' + (region ? ' in that region' : '') + '.</p>';
      html += '<h3>' + guides.length + ' guide' + (guides.length === 1 ? '' : 's') + ' (best score first' + (guides.length > 25 ? ', 25 shown' : '') + ')</h3><table class="wb-table cl-table"><thead><tr><th>Guide</th><th>Strand</th><th>Bases</th><th>Guide (5′ → 3′)</th><th>PAM</th><th>GC</th><th>Heuristic score</th><th>Why</th><th></th></tr></thead><tbody>' + guides.slice(0, 25).map(g => '<tr><td>' + esc(g.id) + '</td><td>' + (g.strand === 1 ? '+' : '−') + '</td><td>' + (g.from + 1) + '–' + g.to + '</td><td class="mono">' + esc(g.protospacer) + '</td><td class="mono">' + esc(g.pam) + '</td><td>' + g.gc.toFixed(0) + '%</td><td>' + g.score + '</td><td>' + esc(g.reasons.join('; ') || 'no rule fired') + '</td><td><button type="button" data-cr-pick="' + esc(g.id) + '">Choose</button></td></tr>').join('') + '</tbody></table>';
      const g = guides.find(x => x.id === (pickNow || s.picked));
      crLast = null;
      if (g) {
        s.picked = g.id;
        html += '<h3>Guide ' + esc(g.id) + '</h3>';
        const against = rawTab(s.against) || t, same = String(against.tabId) === String(t.tabId);
        const off = CR.offTargets(g.protospacer, s.pam, against.doc.seq, { maxMismatch: CloneBio.numfmt.num(s.maxMismatch) || 0, circular: !!against.doc.circular, exclude: same ? { from: g.from, to: g.to, strand: g.strand } : null });
        html += '<div class="cl-product"><b>Near matches in ' + esc(against.name) + '</b><span>' + off.counts.map((c, k) => k + ' mismatch' + (k === 1 ? '' : 'es') + ': ' + c).join(' · ') + (same ? ' (the target itself is not counted)' : '') + '</span><span class="cl-help">' + esc(off.scope) + '</span></div>';
        if (off.sites.length) html += '<table class="wb-table cl-table"><thead><tr><th>Bases</th><th>Strand</th><th>Mismatches</th><th>At guide positions</th><th>In the seed</th><th>Site</th><th>PAM</th></tr></thead><tbody>' + off.sites.slice(0, 20).map(x => '<tr><td>' + (x.from + 1) + '–' + x.to + '</td><td>' + (x.strand === 1 ? '+' : '−') + '</td><td>' + x.mismatches + '</td><td>' + esc(x.positions.join(', ') || '') + '</td><td>' + x.seedMismatches + '</td><td class="mono">' + esc(x.site) + '</td><td class="mono">' + esc(x.pam) + '</td></tr>').join('') + '</tbody></table>';
        try {
          const o = CR.cloningOligos(g.protospacer, { overhang: s.overhang, extraG: s.extraG, name: 'gRNA_' + g.id.replace(/[^A-Za-z0-9]/g, ''), top: s.overhang === 'custom' ? s.topOv : null, bottom: s.overhang === 'custom' ? s.botOv : null });
          crLast = { list: [{ name: o.topName, seq: o.top, notes: 'top oligo for ' + g.id }, { name: o.bottomName, seq: o.bottom, notes: 'bottom oligo for ' + g.id }] };
          html += '<h3>Oligos to clone this guide</h3>' + notes(o.notes.concat(spec.side === 'before' ? ['This nuclease reads the PAM before the guide: check these overhangs against your own vector.'] : [])) + primerTable([{ name: o.topName, seq: o.top, length: o.top.length, tm: NaN, role: 'top oligo' }, { name: o.bottomName, seq: o.bottom, length: o.bottom.length, tm: NaN, role: 'bottom oligo' }]) + (options.saveFile ? '<div class="cl-actions"><button type="button" data-act="cr-csv">Save oligo order list (CSV)</button></div>' : '') + screeningHtml();
        } catch (e) { html += notes([e.message]); }
      }
      return html;
    }

    function designRun(m) {
      const s = D()[m], cnd = CB.thermo.loadConditions(CB.libraryStore), t = byTab(s.tab, null, []);
      if (m === 'library') return '';
      if (m === 'synthesis') return synthesisRun();
      if (m === 'crispr') return crisprRun();
      if (!t) return '<p class="cl-none">Choose a sequence.</p>';
      const doc = t.doc, n = doc.seq.length;
      if (m === 'mutagenesis') {
        const MU = CB.mutagenesis, o = { method: s.method || null, conditions: cnd };
        let html = '';
        if (s.type === 'saturation') {
          const codons = String(s.codons).split(/[\s,;]+/).filter(Boolean).map(CloneBio.numfmt.num);
          if (!codons.length || codons.some(c => !(c >= 1))) return notes(['Enter the codon numbers to randomise, such as 12 15 20.']);
          const r = MU.saturation(doc, { cds: { from: Math.max(1, CloneBio.numfmt.num(s.cdsFrom)) - 1, to: CloneBio.numfmt.num(s.cdsTo) }, codons, scheme: s.scheme, method: s.method || 'overlapping', options: { conditions: cnd } });
          html += notes(r.notes) + '<div class="cl-product">' + esc(r.info.name) + ': ' + r.info.codons + ' codons, ' + r.info.nAA + ' amino acids. ' + codons.length + ' site' + (codons.length === 1 ? '' : 's') + ': pick about ' + fmt(r.library.clonesDna) + ' clones for 95% coverage of each DNA variant.</div>';
          for (const p of r.positions) for (const d of p.designs) html += '<h3>Codon ' + p.codonNumber + ' (' + esc(p.wildType) + ', ' + esc(p.wildTypeAa) + ')' + (p.designs.length > 1 ? ' · ' + esc(d.codon) + ' (ratio ' + d.ratio + ')' : '') + '</h3>' + notes(d.warnings.concat(d.notes)) + primerTable(d.primers.map(x => Object.assign({}, x, { name: x.name + '_' + p.codonNumber })));
          return html;
        }
        const ch = s.type === 'insertion' ? { type: 'insertion', at: Math.max(0, CloneBio.numfmt.num(s.from) || 0), insert: s.seq } : s.type === 'deletion' ? { type: 'deletion', from: Math.max(1, CloneBio.numfmt.num(s.from)) - 1, to: CloneBio.numfmt.num(s.to) } : { type: 'substitution', from: Math.max(1, CloneBio.numfmt.num(s.from)) - 1, to: CloneBio.numfmt.num(s.to), replacement: s.seq };
        const rank = MU.chooseMethod(ch, { circular: !!doc.circular }), d = MU.design(doc, ch, o);
        html += '<h3>Methods for this change</h3><table class="wb-table cl-table"><thead><tr><th>Method</th><th>Fit (rule of thumb)</th><th>Why</th></tr></thead><tbody>' + rank.map(x => '<tr><td>' + esc(x.label) + (x.method === d.method ? ' · <b>used below</b>' : '') + '</td><td>' + x.score + '</td><td>' + esc(x.reasons.concat(x.cautions).join(' ')) + '</td></tr>').join('') + '</tbody></table>';
        html += '<h3>Primers · ' + esc(d.label) + '</h3>' + notes(d.warnings.concat(d.notes)) + primerTable(d.primers) + '<div class="cl-product">Product: ' + fmt(d.productLength) + ' bp (' + (d.delta >= 0 ? '+' : '') + d.delta + ' bp).</div>' + CB.thermo.noteHtml(cnd, 'binding');
        return html;
      }
      if (m === 'primers') {
        const PD = CB.primerdesign, from = Math.max(1, CloneBio.numfmt.num(s.from) || 1) - 1, to = Math.min(n, CloneBio.numfmt.num(s.to) || n);
        const r = PD.designPrimers(s.soft ? doc.seq : doc.seq.toUpperCase(), { target: { from, to }, product: { min: CloneBio.numfmt.num(s.pmin) || 100, max: CloneBio.numfmt.num(s.pmax) || 1000 }, tm: { min: (CloneBio.numfmt.num(s.tmopt) || 60) - 3, opt: CloneBio.numfmt.num(s.tmopt) || 60, max: (CloneBio.numfmt.num(s.tmopt) || 60) + 3 }, masks: range1(s.masks), variants: range1(s.variants).map(x => ({ from: x.from, to: x.to })), softMask: !!s.soft, conditions: cnd });
        let html = notes(r.notes);
        if (r.pairs.length) html += '<h3>Primer pairs</h3><table class="wb-table cl-table"><thead><tr><th>#</th><th>Product</th><th>Forward (5′ → 3′)</th><th>Reverse (5′ → 3′)</th><th>Tm (pairing part)</th><th>Notes</th></tr></thead><tbody>' + r.pairs.map((p, i) => '<tr><td>' + (i + 1) + '</td><td>' + p.size + ' bp (' + (p.fwd.from + 1) + '–' + p.rev.to + ')</td><td class="mono">' + esc(p.fwd.seq) + '</td><td class="mono">' + esc(p.rev.seq) + '</td><td>' + p.fwd.tm.toFixed(1) + ' / ' + p.rev.tm.toFixed(1) + ' °C</td><td>' + esc(p.fwd.notes.map(x => 'forward: ' + x).concat(p.rev.notes.map(x => 'reverse: ' + x), p.notes).join('; ') + ' · 3′ stability ' + p.fwd.threePrime.toFixed(1) + ' / ' + p.rev.threePrime.toFixed(1) + ' kcal/mol') + '</td></tr>').join('') + '</tbody></table>' + CB.thermo.noteHtml(cnd, 'binding');
        return html;
      }
      const alts = [s.alt1, s.alt2].map(id => byTab(id, null, [])).filter(x => x && String(x.tabId) !== String(t.tabId));
      const r = CB.diagnostic.designDigest({ name: t.name, doc }, alts.map(a => ({ name: a.name, doc: a.doc })), {});
      if (!r.length) return notes(['No enzyme in the usual list cuts ' + t.name + ' one to four times.']);
      diagLast = { t, alts, r };
      return '<h3>Enzymes to try</h3><table class="wb-table cl-table"><thead><tr><th>Enzymes</th><th>Right clone (bp)</th>' + alts.map(a => '<th>' + esc(a.name) + '</th>').join('') + '<th>Notes</th><th></th></tr></thead><tbody>' + r.map((x, i) => '<tr><td>' + esc(x.enzymes.join(' + ')) + '</td><td>' + x.expected.join(', ') + '</td>' + x.distinguishes.map(d => '<td>' + d.pattern.join(', ') + (d.distinct ? '' : ' <span class="wb-flag">same</span>') + '</td>').join('') + '<td>' + esc(x.notes.join('; ')) + '</td><td>' + (options.onShowOnGel ? '<button type="button" data-gel="' + i + '" title="Open Simulate Gel with these enzymes on the expected product and each wrong one">Show on gel</button>' : '') + '</td></tr>').join('') + '</tbody></table><p class="cl-help">Sizes are fragment lengths in bp. The gel is drawn in Simulate Gel. Two fragments within 10% of each other would run as one band. Methylation is not applied.</p>';
    }

    function fixDefaults() {
      const r = state.restriction;
      r.vector = valid(r.vector, 0); for (let k = 0; k < r.n; k++) { const key = insKeys(k).tab; r[key] = valid(r[key], 1 + k); }
      state.golden.parts.forEach((p, i) => { p.tabId = valid(p.tabId, i); });
      state.overlap.pieces.forEach((p, i) => { p.tabId = valid(p.tabId, i); });
      state.ends.vector = valid(state.ends.vector, 0); state.ends.insert = valid(state.ends.insert, 1);
      const dz = state.design; dz.mutagenesis.tab = valid(dz.mutagenesis.tab, 0); dz.primers.tab = valid(dz.primers.tab, 0);
      dz.synthesis.tab = valid(dz.synthesis.tab, 0); dz.crispr.tab = valid(dz.crispr.tab, 0); dz.recombinase.tab = valid(dz.recombinase.tab, 0); dz.recombinase.tab2 = valid(dz.recombinase.tab2, 1);  dz.crispr.against = valid(dz.crispr.against || dz.crispr.tab, 0);
      dz.diagnostic.tab = valid(dz.diagnostic.tab, 0); dz.diagnostic.alt1 = valid(dz.diagnostic.alt1, 1); dz.diagnostic.alt2 = valid(dz.diagnostic.alt2, 2);
    }

    // ── running a method ──
    const note = t => '<li>' + esc(t) + '</li>';
    const notes = list => list && list.length ? '<ul class="cl-notes">' + list.map(note).join('') + '</ul>' : '';
    const methWarnings = (doc, names, label) => {
      const st = CB.libraryStore, opts = st ? M.fromSettings((k, d) => st.getSetting(k, d)) : {}, out = [];
      for (const nm of names) {
        const e = enz.byName[nm]; if (!e) continue;
        const bl = M.annotate(doc.seq, !!doc.circular, enz.findSites(doc.seq, !!doc.circular, e), nm, opts).filter(s => s.blocked.length);
        if (bl.length) out.push(nm + ' is blocked by ' + [...new Set(bl.flatMap(s => s.blocked))].join('/') + ' methylation at ' + bl.length + ' site' + (bl.length === 1 ? '' : 's') + ' in ' + label + ' if that DNA came from a dam+ / dcm+ strain.');
      }
      return out;
    };
    function fragTable(frags, field, pick) {
      return '<table class="wb-table cl-table"><thead><tr><th>Use</th><th>Length</th><th>Left end</th><th>Right end</th></tr></thead><tbody>' + frags.map((f, k) => {
        const l = A.endInfo(f, 'left'), r = A.endInfo(f, 'right');
        const e = x => x.kind === 'blunt' ? 'blunt' : x.kind + '′ ' + esc(x.seq);
        return '<tr><td><input type="radio" name="' + field + '" data-pick="' + field + '" value="' + k + '"' + (k === pick ? ' checked' : '') + ' aria-label="Use this piece"></td><td>' + fmt(f.top.length) + ' bp</td><td class="mono">' + e(l) + '</td><td class="mono">' + e(r) + '</td></tr>';
      }).join('') + '</tbody></table>';
    }
    // pictures of the sequences being cut: the pieces left, the one kept in colour, and the enzymes that made the cuts
    function stripsHtml(items) {
      const out = items.filter(it => it.fragments && it.fragments.length).map((it, i) => {
        const o0 = it.fragments[0].origin, n = o0.doc.seq.length;
        const pieces = it.fragments.map((f, k) => ({ from: f.origin.from, to: f.origin.to, length: f.top.length, used: k === it.pick, left: f.origin.left, right: f.origin.right }));
        return '<div><p class="cl-strip-title">' + esc(it.name) + '</p>' + CB.views.fragmentStrip({ name: it.name, length: n, circular: !!o0.doc.circular, pieces, color: it.color }) + '</div>';
      });
      return out.length ? '<h3>Cutting</h3><div class="cl-strips">' + out.join('') + '</div>' : '';
    }
    function productsHtml(list, extra) {
      if (!list.length) return '<p class="cl-none">No product forms.</p>';
      diagrams = list.map(diagramDoc);
      return list.map((p, i) => '<div class="cl-product"><div class="cl-ptitle"><b>' + esc(p.doc.name) + '</b> · ' + fmt(p.seq.length) + ' bp · circular' + (p.orientationText ? ' · ' + esc(p.orientationText) : p.orientation ? ' · insert ' + p.orientation : '') + '</div>' + (diagrams[i] ? '<div class="cl-diagram" data-diagram="' + i + '" role="img" aria-label="The pieces of this product and where they join"></div>' : '') + notes(p.notes) +
        '<button type="button" data-open="' + i + '">Open as a new sequence</button></div>').join('');
    }

    function run(kind) {
      const m = state.method;
      let html = '', products = [], spec = null;
      derivedNotes = [];
      try {
        if (m === 'recombinase') { const r = recombinaseRun(); show(r.html, r.docs); return; }
        if (DESIGN.includes(m)) { show(designRun(m)); return; }
        if (m === 'restriction') {
          const s = state.restriction, ve = enzNames(s.vEnz);
          const ies = Array.from({ length: s.n }, (_, k) => enzNames(s[insKeys(k).enz]));
          const v = byTab(s.vector);
          const ins = ies.map((ie, k) => byTab(s[insKeys(k).tab], ie.names.length ? cds => C.restrictionInsert({ enzymes: ie.names, cds }) : null, ie.names));
          if (!v || ins.some(x => !x)) { show('<p class="cl-none">Choose a vector and ' + (s.n > 1 ? 'every insert' : 'an insert') + '.</p>'); return; }
          const badNames = ve.bad.concat(...ies.map(x => x.bad));
          const problems = [].concat(badNames.length ? ['Not an enzyme: ' + badNames.join(', ')] : [], !ve.names.length ? ['Enter at least one enzyme for the vector.'] : [], ies.map((ie, k) => (ie.names.length ? null : 'Enter at least one enzyme for ' + (s.n > 1 ? 'insert ' + (k + 1) : 'the insert') + '.')).filter(Boolean));
          if (problems.length) { show(notes(problems)); return; }
          if (s.n === 1) {
            const ie = ies[0], ins0 = ins[0];
            const cloneSpec = { vector: { doc: v.doc, enzymes: ve.names, pick: s.vPick }, insert: { doc: ins0.doc, enzymes: ie.names, pick: s.iPick } };
            const r = C.restrictionClone(cloneSpec);
            s.vPick = r.vectorPick != null ? r.vectorPick : null; s.iPick = r.insertPick != null ? r.insertPick : null;
            spec = { method: 'restriction', inputs: [{ role: 'vector', doc: v.doc, tabId: s.vector }, { role: 'insert', doc: ins0.doc, tabId: s.vector }], settings: { vector: { input: 0, enzymes: ve.names, pick: r.vectorPick != null ? r.vectorPick : null }, inserts: [{ input: 1, enzymes: ie.names, pick: r.insertPick != null ? r.insertPick : null }] } };
            html += notes(derivedNotes.concat(r.notes, methWarnings(v.doc, ve.names, v.name), methWarnings(ins0.doc, ie.names, ins0.name)));
            html += stripsHtml([{ name: v.name, fragments: r.vectorFragments, pick: r.vectorPick, color: PASTEL[0] }, { name: ins0.name, fragments: r.insertFragments, pick: r.insertPick, color: PASTEL[1] }]);
            if (r.vectorFragments.length) html += '<h3>Vector pieces</h3>' + fragTable(r.vectorFragments, 'vPick', r.vectorPick);
            if (r.insertFragments.length) html += '<h3>Insert pieces</h3>' + fragTable(r.insertFragments, 'iPick', r.insertPick);
            html += '<h3>Products</h3>' + productsHtml(r.products);
            html += explainHtml(cloneSpec, r);
            products = r.products.map(p => p.doc);
          } else {
            // several inserts: joined vector → insert 1 → insert 2 → … in the order shown
            const r = C.restrictionClone({ vector: { doc: v.doc, enzymes: ve.names, pick: s.vPick, name: v.name }, inserts: ins.map((x, k) => ({ doc: x.doc, enzymes: ies[k].names, pick: s[insKeys(k).pick], name: x.name })) });
            s.vPick = r.vectorPick != null ? r.vectorPick : null;
            r.insertSets.forEach((set, k) => { s[insKeys(k).pick] = set.pick != null ? set.pick : null; });
            spec = { method: 'restriction', inputs: [{ role: 'vector', doc: v.doc, tabId: s.vector }].concat(ins.map((x, k) => ({ role: 'insert ' + (k + 1), doc: x.doc, tabId: s.vector }))), settings: { vector: { input: 0, enzymes: ve.names, pick: r.vectorPick != null ? r.vectorPick : null }, inserts: ins.map((x, k) => ({ input: k + 1, enzymes: ies[k].names, pick: r.insertSets[k] && r.insertSets[k].pick != null ? r.insertSets[k].pick : null })) } };
            html += notes(derivedNotes.concat(r.notes, methWarnings(v.doc, ve.names, v.name), ...ins.map((x, k) => methWarnings(x.doc, ies[k].names, x.name))));
            html += stripsHtml([{ name: v.name, fragments: r.vectorFragments, pick: r.vectorPick, color: PASTEL[0] }].concat(r.insertSets.map((set, k) => ({ name: 'Insert ' + (k + 1) + ': ' + ins[k].name, fragments: set.fragments, pick: set.pick, color: PASTEL[(k + 1) % PASTEL.length] }))));
            if (r.junctions.length) html += '<h3>Joints</h3><ul class="cl-notes cl-joints">' + r.junctions.map((j, i) => '<li class="' + (j.ok ? 'ok' : 'bad') + '"><b>' + (j.ok ? '✓' : '✗') + ' Joint ' + (i + 1) + ' · ' + esc(j.label) + '</b> ' + esc(j.text) + '</li>').join('') + '</ul>';
            if (r.vectorFragments.length) html += '<h3>Vector pieces</h3>' + fragTable(r.vectorFragments, 'vPick', r.vectorPick);
            r.insertSets.forEach((set, k) => { if (set.fragments.length) html += '<h3>Insert ' + (k + 1) + ' pieces</h3>' + fragTable(set.fragments, insKeys(k).pick, set.pick); });
            html += '<h3>Products</h3>' + productsHtml(r.products);
            products = r.products.map(p => p.doc);
          }
        } else if (m === 'golden') {
          const s = state.golden, e = enzNames(s.enzyme);
          if (!e.names.length) { show(notes(['Choose a Type IIS enzyme such as BsaI, BsmBI, BbsI or SapI.'])); return; }
          const parts = s.parts.map((p, i) => { const d = byTab(p.tabId, cds => C.goldenGatePart({ enzyme: p.enzyme || e.names[0], cds, left: p.left, right: p.right }), e.names.concat(p.enzyme ? [p.enzyme] : [])); return { doc: (d || {}).doc, name: (d || {}).name, pick: p.pick, enzyme: p.enzyme || undefined }; }).filter(p => p.doc);
          if (parts.length < 2) { show(notes(['Choose a vector and at least one part.'])); return; }
          const r = C.goldenGate({ enzyme: e.names[0], parts });
          spec = { method: 'golden', inputs: parts.map((p, k) => ({ role: k === 0 ? 'vector' : 'part ' + k, doc: p.doc, tabId: s.parts[0].tabId })), settings: { enzyme: e.names[0], parts: parts.map((p, k) => ({ input: k, pick: r.parts[k] && r.parts[k].pick != null ? r.parts[k].pick : (p.pick != null ? p.pick : null), enzyme: p.enzyme })) } };
          html += notes(derivedNotes.concat(r.errors, r.notes));
          if (r.fidelity && r.fidelity.junctions.length) html += '<div class="cl-product"><b>Overhang fidelity: about ' + (100 * r.fidelity.fidelity).toFixed(0) + '%</b>' + (r.fidelity.weakest ? ' (weakest overhang ' + esc(r.fidelity.weakest.overhang) + ', ' + (100 * r.fidelity.weakest.fidelity).toFixed(0) + '%)' : '') + '. ' + esc(r.fidelity.basisText) + '</div>';
          html += stripsHtml(r.parts.map((p, i) => ({ name: p.name + (p.enzyme ? ' (' + p.enzyme + ')' : ''), fragments: p.fragments, pick: p.pick, color: PASTEL[i % PASTEL.length] })));
          if (r.parts.length) html += '<h3>Pieces used</h3><table class="wb-table cl-table"><thead><tr><th></th><th>Sequence</th><th>Cuts</th><th>Piece kept</th><th>Left overhang</th><th>Right overhang</th></tr></thead><tbody>' + r.parts.map((p, i) => {
            const L = r.ends.find(x => x.part === i && x.side === 'left'), R = r.ends.find(x => x.part === i && x.side === 'right');
            const e2 = x => !x ? '' : x.kind === 'blunt' ? 'blunt' : '<span class="mono">' + esc(x.seq) + '</span>' + (x.partners.length ? '' : ' <span class="wb-flag">no match</span>');
            return '<tr><td>' + (i === 0 ? 'Vector' : 'Part ' + i) + '</td><td>' + esc(p.name) + '</td><td>' + (p.sites != null ? p.sites + ' site' + (p.sites === 1 ? '' : 's') : '') + '</td><td>' + (p.pick != null ? fmt(p.fragments[p.pick].top.length) + ' bp' : esc(p.problem)) + '</td><td>' + e2(L) + '</td><td>' + e2(R) + '</td></tr>';
          }).join('') + '</tbody></table>';
          html += '<h3>Products</h3>' + productsHtml(r.products);
          html += riskHtml(CB.diagnostic.assemblyRisks({ method: 'golden', enzyme: e.names[0], product: r.products[0] ? { seq: r.products[0].seq, circular: true } : null, parts: [] }));
          products = r.products.map(p => p.doc);
        } else if (m === 'overlap') {
          const s = state.overlap;
          const digestNotes = [];
          const pieces = s.pieces.map((p, i) => {
            const d = byTab(p.tabId, null, []); if (!d) return null;
            if (p.mode === 'digest') {
              // the piece is cut out of the sequence: the largest fragment the enzymes make
              const e = enzNames(p.enzymes);
              if (!e.names.length || e.bad.length) { digestNotes.push('Piece ' + (i + 1) + ': choose the enzymes to cut with.'); return null; }
              const r = CB.digest.digest(d.doc, e.names);
              const frags = r.fragments.filter(f => !f.uncut);
              if (!frags.length) { digestNotes.push('Piece ' + (i + 1) + ': ' + e.names.join(' + ') + ' does not cut ' + d.name + '.'); return null; }
              const big = frags.reduce((a, b) => (b.length > a.length ? b : a));
              if (frags.length > 1) digestNotes.push('Piece ' + (i + 1) + ': ' + frags.length + ' fragments result from the digest; the largest (' + fmt(big.length) + ' bp) is used.');
              return { doc: d.doc, from: big.from, to: big.to, flip: !!p.flip, mode: 'fixed', ring: true, name: d.name + ' (' + e.names.join(' + ') + ' fragment)' };
            }
            const n = d.doc.seq.length, from = p.from === '' ? 0 : Math.max(0, CloneBio.numfmt.int(p.from) - 1), to = p.to === '' ? n : Math.min(n, CloneBio.numfmt.int(p.to));
            return { doc: d.doc, from, to, flip: !!p.flip, mode: p.mode, name: d.name + (p.from !== '' || p.to !== '' ? ' ' + (from + 1) + '..' + to : '') };
          });
          if (digestNotes.length && pieces.some(p => !p)) { show(notes(digestNotes)); return; }
          if (pieces.some(p => !p || !(p.ring || p.to > p.from))) { show(notes(['Check the piece ranges: each needs a start before its end.'])); return; }
          if (kind === 'primers') {
            const r = C.designOverlapPrimers(pieces, primerOptions(CloneBio.numfmt.num(s.overlap) || 30, CB.libraryStore)), cnd = CB.thermo.loadConditions(CB.libraryStore);
            spec = { method: 'overlap-primers', inputs: pieces.map((p, k) => ({ role: 'piece ' + (k + 1), doc: p.doc, tabId: s.pieces[0].tabId })), settings: { overlap: CloneBio.numfmt.num(s.overlap) || 30, conditions: JSON.parse(JSON.stringify(cnd || null)), pieces: pieces.map((p, k) => ({ input: k, from: p.from, to: p.to, flip: !!p.flip, mode: p.mode, ring: !!p.ring, name: p.name })) } };
            html += notes(derivedNotes.concat(digestNotes, r.notes));
            html += '<h3>Primers</h3><table class="wb-table cl-table"><thead><tr><th>Piece</th><th>Primer</th><th>Sequence (5′ → 3′)</th><th>Tail</th><th>Binds</th><th>Tm (pairing part)</th></tr></thead><tbody>' + r.pieces.map(p => p.fwd ? [['fwd', p.fwd], ['rev', p.rev]].map(([k, x]) => '<tr><td>' + esc(p.name) + '</td><td>' + esc(x.name) + '</td><td class="mono">' + esc(x.seq) + '</td><td class="mono cl-tail">' + esc(x.tail) + '</td><td class="mono">' + esc(x.binding) + '</td><td>' + (isFinite(x.tm) ? x.tm.toFixed(1) + ' °C' : '') + '</td></tr>').join('') : '<tr><td>' + esc(p.name) + '</td><td colspan="5">' + (p.mode === 'fixed' ? 'used as it is, no primers' : 'no primers could be made') + '</td></tr>').join('') + '</tbody></table>' + CB.thermo.noteHtml(cnd, 'binding');
            html += '<h3>Joints</h3><table class="wb-table cl-table"><thead><tr><th>Between</th><th>Shared overlap</th><th>Tm (shared overlap)</th></tr></thead><tbody>' + r.junctions.map(j => '<tr><td>' + (j.between[0] + 1) + ' → ' + (j.between[1] + 1) + '</td><td class="mono">' + esc(j.overlap || '') + (j.note ? ' <span class="cl-note">' + esc(j.note) + '</span>' : '') + '</td><td>' + (isFinite(j.tm) ? j.tm.toFixed(1) + ' °C' : '') + '</td></tr>').join('') + '</tbody></table>' + CB.thermo.noteHtml(cnd, 'overlap');
            if (s.preset) {
              const OD = CB.overlapdesign, sq = pieces.map(p => { const x = p.ring ? dna.sliceRange(p.doc.seq, { from: p.from, to: p.to }) : p.doc.seq.slice(p.from, p.to); return { name: p.name, mode: p.mode, seq: p.flip ? dna.reverseComplement(x) : x }; });
              const plan = OD.planAssembly(sq, s.preset, { conditions: CB.thermo.loadConditions(CB.libraryStore) });
              html += '<h3>Optimised overlaps · ' + esc(plan.preset.label) + '</h3>' + notes(plan.notes) + '<table class="wb-table cl-table"><thead><tr><th>Between</th><th>Overlap</th><th>Length</th><th>From each side</th><th>Tm (pairing part)</th><th>Notes</th></tr></thead><tbody>' + plan.junctions.map(j => j.error ? '<tr><td>' + (j.between[0] + 1) + ' → ' + (j.between[1] + 1) + '</td><td colspan="5">' + esc(j.error) + '</td></tr>' : '<tr><td>' + (j.between[0] + 1) + ' → ' + (j.between[1] + 1) + '</td><td class="mono">' + esc(j.overlap) + '</td><td>' + j.length + '</td><td>' + j.a + ' + ' + j.b + '</td><td>' + j.tm.toFixed(1) + ' °C</td><td>' + esc(j.notes.join('; ')) + '</td></tr>').join('') + '</tbody></table>' +
                '<h3>Primers with the optimised tails</h3><table class="wb-table cl-table"><thead><tr><th>Piece</th><th>Primer</th><th>Sequence (5′ → 3′)</th><th>Tail</th><th>Binds</th><th>Tm (pairing part)</th></tr></thead><tbody>' + plan.pieces.map(p => p.fwd ? [p.fwd, p.rev].map(x => '<tr><td>' + esc(p.name) + '</td><td>' + esc(x.name) + '</td><td class="mono">' + esc(x.seq) + '</td><td class="mono cl-tail">' + esc(x.tail) + '</td><td class="mono">' + esc(x.binding) + '</td><td>' + x.tm.toFixed(1) + ' °C</td></tr>').join('') : '<tr><td>' + esc(p.name) + '</td><td colspan="5">used as it is, no primers</td></tr>').join('') + '</tbody></table>';
              html += riskHtml(CB.diagnostic.assemblyRisks({ method: 'overlap', overlaps: plan.junctions.map(j => ({ overlap: j.overlap, tm: j.tm, error: j.error })), parts: sq.map(x => ({ name: x.name, seq: x.seq, pcr: x.mode === 'pcr' })) }));
            }
          } else {
            const frags = pieces.map(p => { const f = A.bluntFragment(p.doc, p.from, p.to, p.name); return p.flip ? A.flip(f) : f; });
            const rings = C.overlapAssemble(frags, { minOverlap: CloneBio.numfmt.num(s.minOverlap) || 15 });
            spec = { method: 'overlap-assemble', inputs: pieces.map((p, k) => ({ role: 'piece ' + (k + 1), doc: p.doc, tabId: s.pieces[0].tabId })), settings: { minOverlap: CloneBio.numfmt.num(s.minOverlap) || 15, pieces: pieces.map((p, k) => ({ input: k, from: p.from, to: p.to, flip: !!p.flip, name: p.name })) } };
            const out = rings.map((r, i) => ({ doc: A.buildDoc(r, 'Overlap assembly' + (rings.length > 1 ? ' ' + (i + 1) : '')), seq: r.seq, notes: ['Overlaps (bases): ' + r.overlaps.join(', ')] }));
            html += notes(derivedNotes.concat(digestNotes));
            html += rings.length ? '' : notes(['These pieces do not form a ring: each needs an end of at least ' + (CloneBio.numfmt.num(s.minOverlap) || 15) + ' bases matching the start of the next. Use Design primers to add the overlaps.']);
            html += '<h3>Products</h3>' + productsHtml(out);
            if (out[0]) html += riskHtml(CB.diagnostic.assemblyRisks({ method: 'overlap', product: { seq: out[0].seq, circular: true } }));
            products = out.map(p => p.doc);
          }
        } else {
          const s = state.ends, v = byTab(s.vector), ins = byTab(s.insert, null, []);
          if (!v || !ins) { show('<p class="cl-none">Choose a vector and an insert.</p>'); return; }
          const n = v.doc.seq.length;
          let pos = Math.min(Math.max(0, CloneBio.numfmt.int(s.pos) || 0), n), rem = Math.min(Math.max(0, CloneBio.numfmt.int(s.remove) || 0), n - 1);
          const endNotes = [];
          if (enzNames(s.enzyme).names.length) {
            // an enzyme opens the vector where it cuts, instead of a typed position; one that cuts once, leaving nothing out
            const names = enzNames(s.enzyme).names, r0 = CB.digest.digest(v.doc, names);
            if (r0.cuts.length !== 1) { show(notes(['Opening the vector needs an enzyme that cuts it exactly once; ' + names.join(' + ') + ' cuts ' + r0.cuts.length + ' times.'])); return; }
            pos = r0.cuts[0].pos % n; rem = 0;
            if (r0.cuts[0].site && r0.fragments[0] && r0.fragments[0].leftEnd && r0.fragments[0].leftEnd.kind !== 'blunt') endNotes.push(names.join(' + ') + ' leaves sticky ends; the vector is opened at its cut site and treated as ' + (s.mode === 'blunt' ? 'blunt' : 'TA') + '-ended. Choose a blunt cutter for a true blunt-end clone.');
          }
          const r = C.endClone({ vector: { doc: v.doc, from: pos, to: (pos + rem) % n }, insert: { doc: ins.doc }, mode: s.mode });
          spec = { method: 'ends', inputs: [{ role: 'vector', doc: v.doc, tabId: s.vector }, { role: 'insert', doc: ins.doc, tabId: s.vector }], settings: { vector: { input: 0, from: pos, to: (pos + rem) % n }, insert: { input: 1 }, mode: s.mode } };
          html += notes(derivedNotes.concat(endNotes, r.notes)) + '<h3>Products</h3>' + productsHtml(r.products);
          products = r.products.map(p => p.doc);
        }
      } catch (e) {
        console.error(e);
        html = '<p class="cl-none">CloneBio could not work this one out. Check the sequences and settings.</p>';
      }
      show(html, products, spec);
    }
    // What was run is kept as a run record (core/provenance.js). Taking a product forward records it quietly when the sequence already keeps records; the button records it on request.
    function recordNow(quiet) {
      const sp = result && result.spec;
      if (!sp || !options.recordRun || !CB.provenance) return Promise.resolve(false);
      try {
        const run = CB.provenance.makeRun({ method: sp.method, inputs: sp.inputs, settings: sp.settings }, { version: options.version ? options.version() : 'unknown' });
        return Promise.resolve(options.recordRun(sp.inputs[0].tabId, run, quiet)).catch(() => false);
      } catch (_) { return Promise.resolve(false); }
    }
    function show(html, products, spec) {
      result = { products: products || [], spec: spec && products && products.length ? spec : null };
      if (result.spec && options.recordRun) html += '<p><button type="button" data-record="1" title="Keep the sequences, settings and results of this run with the first sequence">Record this run</button></p>';
      resultEl.innerHTML = html; mountDiagrams(); diagrams = []; drawProgress(); }

    // ── events ──
    function onChange(e) {
      const t = e.target, m = state.method;
      if (t.dataset.lim) { D().synthesis.limits[t.dataset.lim] = t.value; result = null; resultEl.textContent = ''; return; }
      if (t.dataset.n) {
        const k = t.dataset.n, d = state.design[m];
        d[k] = t.type === 'checkbox' ? t.checked : t.value;
        if (m === 'synthesis' && k === 'profile') d.limits = {};
        if (m === 'crispr' && (k === 'tab' || k === 'pam' || k === 'from' || k === 'to')) d.picked = '';
        if (m === 'library' && k === 'custom') { const c = t.value.toUpperCase(); if (/^[ACGTRYSWKMBDHVN]{3}$/.test(c)) d.scheme = c; }
        if (m === 'library' && k === 'scheme') d.custom = '';
        draw(true); if (m !== 'library') { result = null; resultEl.textContent = ''; }
        return;
      }
      if (t.dataset.f) { const s = state[m]; s[t.dataset.f] = t.value; if (m === 'restriction') { resetPicks(); draw(true); return; } }
      else if (t.dataset.c) { state.codon[t.dataset.c] = t.dataset.c === 'seed' ? CloneBio.numfmt.fromInput(t) || 1 : t.value; if (t.dataset.c === 'mode') draw(true); }
      else if (t.dataset.pf3) state.golden.parts[Number(t.dataset.part)].enzyme = t.value;
      else if (t.dataset.pf2) state.golden.parts[Number(t.dataset.part)][t.dataset.pf2] = t.value.toUpperCase();
      else if (t.dataset.part != null) { state.golden.parts[Number(t.dataset.part)].tabId = t.value; draw(true); }
      else if (t.dataset.pf) { const p = state.overlap.pieces[Number(t.dataset.piece)]; p[t.dataset.pf] = t.type === 'checkbox' ? t.checked : t.value; if (t.dataset.pf === 'tabId' || t.dataset.pf === 'mode') draw(true); }
      else if (t.dataset.o) state.overlap[t.dataset.o] = t.value;
      else if (t.dataset.l) { state.ligation[t.dataset.l] = t.value; draw(true); }
      else if (t.dataset.e) { state.ends[t.dataset.e] = t.value; if (t.dataset.e === 'insert') draw(true); }
      else if (t.dataset.pick) { state.restriction[t.dataset.pick] = CloneBio.numfmt.fromInput(t); run(); }
    }
    function onClick(e) {
      const t = e.target.closest('button');
      if (!t) return;
      const m = state.method;
      if (t.dataset.run) { splitNow = false; pickNow = ''; run(t.dataset.run === 'primers' ? 'primers' : 'assemble'); }
      else if (t.dataset.crPick) { pickNow = t.dataset.crPick; run(); pickNow = ''; }
      else if (t.dataset.act === 'split') { splitNow = true; run(); splitNow = false; }
      else if (t.dataset.act === 'syn-csv' && synLast) saveCsv(synLast.name + '-fragments', CB.orderexport.fragmentsCsv(synLast.frs));
      else if (t.dataset.act === 'cr-csv' && crLast) saveCsv('guide-oligos', CB.orderexport.oligosCsv(crLast.list));
      else if (t.dataset.act === 'dom-syn') {
        const s = D().synthesis, e = rawTab(s.tab);
        if (e) { const r = domesticateEntry(e, enzNames(s.enzymes).names); if (r.doc) options.openDoc(r.doc); flash(r.notes.join(' ')); }
      }
      else if (t.dataset.addIns) { const r = state.restriction; if (r.n < 6) { r.n++; r[insKeys(r.n - 1).tab] = valid('', r.n); r[insKeys(r.n - 1).enz] = ''; resetPicks(); draw(true); } }
      else if (t.dataset.insDel != null) { const r = state.restriction, at = Number(t.dataset.insDel); for (let i = at; i < r.n - 1; i++) { const a = insKeys(i), b = insKeys(i + 1); r[a.tab] = r[b.tab]; r[a.enz] = r[b.enz]; } const last = insKeys(r.n - 1); delete r[last.tab]; delete r[last.enz]; delete r[last.pick]; r.n--; resetPicks(); draw(true); }
      else if (t.dataset.insMove) { const r = state.restriction, [k, d] = t.dataset.insMove.split(':').map(Number), j = k + d; if (j >= 0 && j < r.n) { const a = insKeys(k), b = insKeys(j); [r[a.tab], r[b.tab]] = [r[b.tab], r[a.tab]]; [r[a.enz], r[b.enz]] = [r[b.enz], r[a.enz]]; resetPicks(); draw(true); } }
      else if (t.dataset.addPart) { state.golden.parts.push({ tabId: valid('', state.golden.parts.length), pick: null }); draw(true); }
      else if (t.dataset.delPart) { state.golden.parts.splice(Number(t.dataset.delPart), 1); draw(true); }
      else if (t.dataset.addPiece) { state.overlap.pieces.push({ tabId: valid('', state.overlap.pieces.length), from: '', to: '', flip: false, mode: 'pcr', enzymes: '' }); draw(true); }
      else if (t.dataset.delPiece) { state.overlap.pieces.splice(Number(t.dataset.delPiece), 1); draw(true); }
      else if (t.dataset.gel != null && diagLast && options.onShowOnGel) {
        const row = diagLast.r[Number(t.dataset.gel)];
        if (row) {
          const seqs = [diagLast.t].concat(diagLast.alts);
          options.onShowOnGel(seqs.map(x => ({ tabId: x.tabId, enzymes: row.enzymes.slice(), label: x.name + ' · ' + row.enzymes.join(' + ') })));
        }
      }
      else if (t.dataset.record) recordNow(false).then(ok => { if (!ok && options.notify) options.notify('The run was not recorded.'); });
      else if (t.dataset.open != null && result) { const d = result.products[Number(t.dataset.open)]; if (d) { recordNow(true); options.openDoc(d); } }
    }
    rootEl.addEventListener('change', onChange);
    rootEl.addEventListener('click', onClick);

    function draw(keepResult) {
      fixDefaults();
      drawMethods();
      for (const p of pickers.splice(0)) p.destroy();
      drawSources();
      formEl.innerHTML = formHtml() + (usesProtein() ? codonPanel() : '');
      if (!keepResult) { resultEl.textContent = ''; result = null; }
      mountPickers();
      drawProgress();
    }
    // the sequences available to the wizards: chips for each, and a place to add files
    function drawSources() {
      const list = everything();
      sourcesEl.innerHTML = '<div class="cl-src-head"><b>Sequences</b><span class="cl-src-hint">Open tabs and added files are all available below.</span>' +
        '<button type="button" class="cl-add" data-cl="import">Add files…</button></div>' +
        '<div class="cl-chips">' + (list.length ? list.map(s => '<span class="cl-chip' + (s.doc.molecule === 'protein' ? ' prot' : '') + '" title="' + esc(s.name) + '"><span class="cl-chip-name">' + esc(s.name) + '</span><span class="cl-chip-meta">' + fmt(s.doc.seq.length) + (s.doc.molecule === 'protein' ? ' aa' : ' bp' + (s.doc.circular ? ' · circular' : ' · linear')) + '</span>' +
          (s.file ? '<button type="button" class="cl-chip-x" data-cl-del="' + esc(s.tabId) + '" aria-label="Remove ' + esc(s.name) + '">×</button>' : '<span class="cl-chip-tag">tab</span>') + '</span>').join('') :
          '<span class="cl-src-empty">No sequences yet. Open sequences as tabs, or press <b>Add files…</b> (or drop files here) to bring in GenBank, FASTA, protein or .dna files.</span>') + '</div>';
    }
    async function addFiles(list) {
      let added = 0, problem = '';
      for (const f of list || []) {
        try {
          const r = CB.formats.parse(f.name, f.bytes);
          for (const d of r.docs) if (d.seq) { files.push({ tabId: 'f' + (nextFile++), name: d.name || f.name, doc: d, file: true }); added++; }
        } catch (e) { problem = f.name + ': ' + e.message; }
      }
      if (!added && !problem) problem = 'No sequences were found in that file.';
      draw(true);
      if (problem) { const p = document.createElement('p'); p.className = 'cl-problem'; p.textContent = problem; sourcesEl.appendChild(p); }
    }
    rootEl.addEventListener('click', e => {
      if (e.target.closest('[data-cl=import]')) { if (options.importFiles) options.importFiles().then(addFiles); return; }
      if (e.target.closest('[data-cl=close]')) { options.onClose(); return; }
      const del = e.target.closest('[data-cl-del]');
      if (del) { const i = files.findIndex(x => x.tabId === del.dataset.clDel); if (i >= 0) { files.splice(i, 1); draw(true); } }
    });
    // files dropped on the wizards are added to them, not opened as tabs
    for (const ev of ['dragenter', 'dragover']) rootEl.addEventListener(ev, e => { if (e.dataTransfer && [...(e.dataTransfer.types || [])].includes('Files')) { e.preventDefault(); e.stopPropagation(); rootEl.classList.add('dropping'); } });
    rootEl.addEventListener('dragleave', e => { if (!rootEl.contains(e.relatedTarget)) rootEl.classList.remove('dropping'); });
    rootEl.addEventListener('drop', async e => {
      if (!e.dataTransfer || !e.dataTransfer.files.length) return;
      e.preventDefault(); e.stopPropagation(); rootEl.classList.remove('dropping');
      const got = [];
      for (const f of e.dataTransfer.files) got.push({ name: f.name, bytes: new Uint8Array(await f.arrayBuffer()) });
      addFiles(got);
    });
    // ── where you are: the steps, and a picture of what is being built with the part you are on lit up ──
    const STEPS = {
      restriction: ['Choose the vector', 'Choose the insert', 'See the product'], ends: ['Choose the vector', 'Choose the insert', 'See the product'],
      golden: ['Choose the vector', 'Choose the parts', 'See the product'], overlap: ['Choose the pieces', 'Set the overlaps', 'See the product'], ligation: ['Enter the numbers'],
      mutagenesis: ['Choose the change', 'See the primers'], synthesis: ['Choose the sequence', 'See the checks'], crispr: ['Choose the target', 'See the guides'], recombinase: ['Choose the sequences', 'See the plan'], primers: ['Choose the target', 'See the primers'], diagnostic: ['Choose the products', 'See the enzymes'], library: ['Choose the codon']
    };
    let focusRole = 'vector';
    const roleOf = el => {
      const holder = el.closest && el.closest('[data-role]');
      if (holder) return holder.dataset.role;
      if (el.dataset && (el.dataset.e === 'insert' || el.dataset.e === 'vector')) return el.dataset.e;
      if (el.dataset && el.dataset.part != null) return Number(el.dataset.part) === 0 ? 'vector' : 'insert';
      if (el.dataset && el.dataset.piece != null) return 'insert';
      return null;
    };
    rootEl.addEventListener('focusin', e => { const r = roleOf(e.target); if (r && r !== focusRole) { focusRole = r; if (!result) drawProgress(); } });
    rootEl.addEventListener('pointerdown', e => { const r = roleOf(e.target); if (r && r !== focusRole) { focusRole = r; if (!result) drawProgress(); } });
    function drawProgress() {
      const m = state.method, steps = (STEPS[m] || []).map(t => (m === 'restriction' && state.restriction.n > 1 ? t.replace('the insert', 'the inserts') : t)), done = !!(result && result.products && result.products.length);
      const at = done ? steps.length - 1 : (m === 'ligation' || DESIGN.includes(m) ? 0 : focusRole === 'insert' && steps.length > 2 ? 1 : 0);
      stepsEl.innerHTML = steps.map((t, i) => '<li class="' + (i === at ? 'on' : i < at ? 'done' : '') + '"><span class="cl-step-n">' + (i < at ? '✓' : i + 1) + '</span>' + t + '</li>').join('');
      if (m === 'ligation' || DESIGN.includes(m)) { footEl.innerHTML = ''; footEl.hidden = true; return; }
      footEl.hidden = false;
      const hi = (on, dim) => (on ? ' on' : dim ? ' dim' : '');
      const v = !done && focusRole === 'vector', f = !done && focusRole !== 'vector';
      const n = m === 'restriction' ? state.restriction.n : m === 'golden' ? Math.max(2, state.golden.parts.length - 1) : m === 'overlap' ? Math.max(2, state.overlap.pieces.length) : 1;
      const f1c = v => Math.round(v * 10) / 10;
      const ring = (cx, cls, gap) => '<g class="cl-sch ' + cls + '"><circle cx="' + cx + '" cy="38" r="22" fill="none" stroke-width="9"' + (gap ? ' stroke-dasharray="118 20" stroke-dashoffset="-10"' : '') + '/></g>';
      let svg;
      if (m === 'overlap') {
        const pieces = Array.from({ length: n }, (_, i) => '<rect class="cl-sch ' + hi(!done, done ? false : false) + '" x="' + (30 + i * 52) + '" y="30" width="44" height="16" rx="8"/>').join('');
        svg = '<svg viewBox="0 0 560 76" role="img" aria-label="Pieces joined into a ring">' + pieces + '<text x="' + (36 + n * 52) + '" y="43" class="cl-arrow">→</text>' + ring(Math.max(200, 100 + n * 52 + 90), 'prod' + hi(done, !done), false) + '<text x="' + Math.max(200, 100 + n * 52 + 90) + '" y="72" text-anchor="middle" class="cl-lab">Product</text></svg>';
      } else {
        const parts = Array.from({ length: n }, (_, i) => '<rect class="cl-sch frag' + hi(f && (m !== 'golden' || true), !f && !done) + '" x="' + (190 + i * 62) + '" y="31" width="52" height="14" rx="5"/>').join('');
        const px = 190 + n * 62 + 70;
        svg = '<svg viewBox="0 0 ' + (px + 130) + ' 76" role="img" aria-label="Vector plus fragment gives the product">' + ring(70, 'vec' + hi(v, !v && !done), true) + '<text x="70" y="72" text-anchor="middle" class="cl-lab">Vector</text>' +
          '<text x="140" y="43" class="cl-arrow">+</text>' + parts + '<text x="' + (190 + n * 62 / 2 - 4) + '" y="72" text-anchor="middle" class="cl-lab">' + (m === 'golden' ? 'Parts' : 'Fragment') + '</text>' +
          '<text x="' + (px - 38) + '" y="43" class="cl-arrow">→</text>' + ring(px + 20, 'prod' + hi(done, !done), false) + '<path class="cl-sch frag' + hi(done, !done) + '" style="fill:none" stroke-width="9" d="M' + f1c(px + 20 - 12.6) + ' 20A22 22 0 0 1 ' + f1c(px + 20 + 12.6) + ' 20"/><text x="' + (px + 20) + '" y="72" text-anchor="middle" class="cl-lab">Product</text></svg>';
      }
      footEl.innerHTML = svg;
    }
    // the little maps where sites are clicked (restriction cloning)
    const pickers = [];
    function mountPickers() {
      if (state.method !== 'restriction') return;
      for (const box of formEl.querySelectorAll('.cl-picker')) {
        const entry = rawTab(state.restriction[box.dataset.picker]);
        if (!entry || entry.doc.molecule === 'protein') continue;
        const key = box.dataset.enz;
        try {
          pickers.push(CB.views.createSitePicker(box, { getDoc: () => entry.doc, selected: enzNames(state.restriction[key]).names, max: 2, onChange: names => { state.restriction[key] = names.join(' '); resetPicks(); draw(true); } }));
        } catch (e) { console.error(e); box.textContent = 'The map could not be drawn.'; }
      }
    }
    // a picture of each product: the pieces it is made of and where they joined
    const PASTEL = ['#cfe3f5', '#f5d9c4', '#d6efd4', '#ead6f2', '#fbeec0', '#f7d4dc'];
    let diagrams = [];
    function diagramDoc(p) {
      if (!p.ring || !p.ring.frags) return null;
      const n = p.seq.length, label = idx => (state.method === 'restriction' ? (idx === 0 ? 'Vector backbone' : state.restriction.n > 1 ? 'Insert ' + idx : 'Insert') : (idx === 0 ? 'Vector' : 'Part ' + idx));
      let at = 0;
      const features = [], sites = [];
      p.ring.frags.forEach((f, k) => {
        const len = f.top.length, o = p.ring.order[k], j = p.ring.junctions && p.ring.junctions[k];
        features.push({ id: k + 1, type: 'misc_feature', name: label(o.index) + (o.flipped ? ' (turned round)' : ''), strand: 0, color: PASTEL[o.index % PASTEL.length], locations: [{ from: at, to: at + len, strand: 0 }], qualifiers: {} });
        at += len;
        if (j) sites.push({ name: j.kind === 'blunt' ? 'blunt joint' : j.overhang + ' joint', pos: at % n, count: 1 });
      });
      return { doc: { name: p.doc.name, molecule: 'DNA', circular: true, seq: p.seq, features, primers: [], meta: {} }, sites };
    }
    function mountDiagrams() {
      diagrams.forEach((d, i) => {
        const box = resultEl.querySelector('[data-diagram="' + i + '"]');
        if (!d || !box) return;
        try { const m = CB.views.createMapView(box, { maxSites: 20 }); m.setDoc(d.doc); m.setSites(d.sites); } catch (e) { console.error(e); box.remove(); }
      });
    }
    draw();

    return {
      // Called when the tab is shown, in case sequences were opened or closed meanwhile.
      // choose which wizard is showing (from the Tools > Cloning menu)
      setMethod(id) { if (METHODS.some(m => m[0] === id)) { state.method = id; result = null; draw(); } },
      // open with sequences and enzymes already chosen: { method, vector: { name, doc, enzymes }, insert: { ... } }
      usePreset(spec) {
        const find = x => { const hit = everything().find(s => s.doc.seq === x.doc.seq); if (hit) return String(hit.tabId); files.push({ tabId: 'f' + (nextFile++), name: x.name || x.doc.name, doc: x.doc, file: true }); return 'f' + (nextFile - 1); };
        state.method = spec.method || 'restriction'; result = null;
        if (spec.vector) { state.restriction.vector = find(spec.vector); state.restriction.vEnz = (spec.vector.enzymes || []).join(' '); }
        if (spec.insert) { state.restriction.insert = find(spec.insert); state.restriction.iEnz = (spec.insert.enzymes || []).join(' '); }
        draw();
        if (spec.run) run();
      },
      refresh() {
        fixDefaults();
        for (const p of pickers.splice(0)) p.destroy();
        drawSources();
        formEl.innerHTML = formHtml() + (usesProtein() ? codonPanel() : '');
        mountPickers();
        drawProgress();
        if (!seqs().length && !proteins().length) { resultEl.textContent = ''; result = null; }
      },
      destroy() { rootEl.removeEventListener('change', onChange); rootEl.removeEventListener('click', onClick); host.textContent = ''; }
    };
  }

  V.createCloningTab = createCloningTab;
  V.cloningPrimerOptions = primerOptions;
})(self);
