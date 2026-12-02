// The calculators at the foot of the Protein tab (Wave 1 spec 05): concentration from absorbance, charge against pH and pI range, helical wheel and
// moment, protease digest, intact mass with modifications, a gel size estimate, and importing a protein by accession.
//
//   const t = CloneBio.views.createProteinTools(container, { openDoc(doc), notify(text) });
//   t.render({ seq, name })      draws for this protein (the pane calls it after it draws)
//
// Every figure that rests on a published method names it; every set of numbers not checked against its source says so.
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = (n, d) => (Number.isFinite(n) ? CloneBio.numfmt.format(n, { maximumFractionDigits: d == null ? 0 : d, minimumFractionDigits: d == null ? 0 : d }) : '–');
  const tag = s => (s === 'verified' ? '' : ' <b>not checked</b>');
  // The rule's own word for its state, in plain language rather than the code the data file uses.
  const stateWord = s => (s === 'verified' ? 'checked against a source' : 'not checked against a source');

  function createProteinTools(container, options) {
    const K = CB.proteincalc, H = CB.proteincharge, L = CB.proteolysis, G = CB.gelmw, I = CB.proteinimport;
    const Host = root.CloneBioHost;
    const st = { ss: 'none', ssN: 1, a: '', path: 1, dil: 1, base: 0, ph: 7, angle: 100, scale: 'kd', win: 11, protease: 'trypsin', missed: 0, minLen: 4, alk: false, mods: '', bonds: 0, rmMet: false, amide: false, glycan: 2500, reduced: true, acc: '', paste: '', msg: '', busy: false };
    let cur = { seq: '', name: '' };
    const el = document.createElement('div');
    el.className = 'pp-tools';
    container.appendChild(el);

    const ssOpt = () => (st.ss === 'all' ? 'all' : st.ss === 'n' ? st.ssN : 'none');
    function parseMods(text) {
      const out = [], bad = [];
      for (const part of String(text || '').split(/[,;]+/).map(x => x.trim()).filter(Boolean)) {
        const m = /^([a-z0-9-]+)\s*(?:[:x×]\s*(\d+))?$/i.exec(part);
        if (!m || !L.modifications().some(x => x.id === m[1].toLowerCase())) { bad.push(part); continue; }
        out.push({ id: m[1].toLowerCase(), count: m[2] ? Number(m[2]) : 1 });
      }
      return { mods: out, bad };
    }
    const field = (label, key, type, extra) => '<label>' + label + '<input class="wb-search" type="' + (type || 'number') + '" data-t="' + key + '" value="' + esc(st[key]) + '" ' + (extra || '') + '></label>';

    function concentration() {
      const e = K.extinction(cur.seq, { disulfides: ssOpt() });
      let h = '<h3>Concentration from absorbance</h3><div class="cl-grid"><label>Cysteines<select class="wb-select" data-t="ss"><option value="none"' + (st.ss === 'none' ? ' selected' : '') + '>all free (no disulfides)</option><option value="all"' + (st.ss === 'all' ? ' selected' : '') + '>all in disulfides (' + e.maxCystines + ' bond' + (e.maxCystines === 1 ? '' : 's') + ')</option><option value="n"' + (st.ss === 'n' ? ' selected' : '') + '>a number of disulfides</option></select></label>' +
        (st.ss === 'n' ? field('Disulfide bonds', 'ssN', 'number', 'min="0" max="' + e.maxCystines + '"') : '') +
        field('A280 reading', 'a', 'number', 'step="any" min="0"') + field('Path length (cm)', 'path', 'number', 'step="any" min="0.01"') + field('Dilution factor', 'dil', 'number', 'step="any" min="1"') + field('Baseline (A340)', 'base', 'number', 'step="any"') + '</div>';
      h += '<div class="pp-stats"><div class="pp-stat"><span>Extinction at 280 nm</span><b>' + fmt(e.epsilon) + ' M⁻¹cm⁻¹</b></div><div class="pp-stat"><span>Trp · Tyr · cystines</span><b>' + e.W + ' · ' + e.Y + ' · ' + e.cystines + '</b></div><div class="pp-stat"><span>A280 of 1 mg/mL</span><b>' + fmt(e.abs01, 3) + '</b></div>';
      if (st.a !== '' && Number.isFinite(CloneBio.numfmt.num(st.a))) { const c = K.concentration({ absorbance: CloneBio.numfmt.num(st.a), baseline: CloneBio.numfmt.num(st.base) || 0, extinction: e.epsilon, pathLength: CloneBio.numfmt.num(st.path) || 1, dilution: CloneBio.numfmt.num(st.dil) || 1, mass: e.mass }); h += '<div class="pp-stat"><span>Concentration</span><b>' + fmt(c.mgPerMl, 3) + ' mg/mL · ' + fmt(c.micromolar, 2) + ' µM</b></div>'; }
      h += '</div><p class="cl-note">' + esc(e.caveat) + ' Method: ' + esc(e.source) + '.' + (e.notes.length ? ' ' + esc(e.notes.join(' ')) : '') + '</p>';
      return h;
    }

    function charge() {
      const bonds = st.ss === 'all' ? Math.floor(K.extinction(cur.seq).C / 2) : st.ss === 'n' ? st.ssN : 0, r = H.piRange(cur.seq, { disulfides: bonds });
      const c = H.curve(cur.seq, { step: 0.25, disulfides: bonds }), W = 720, Ht = 200, L0 = 40, B = 24, T = 8;
      let mx = 1; for (const s of c.series) for (const v of s.charge) mx = Math.max(mx, Math.abs(v));
      const X = p => L0 + (p / 14) * (W - L0 - 8), Y = q => T + ((mx - q) / (2 * mx)) * (Ht - T - B);
      let svg = '<svg viewBox="0 0 ' + W + ' ' + Ht + '" class="pp-svg" role="img" aria-label="Charge against pH"><line x1="' + L0 + '" x2="' + (W - 8) + '" y1="' + Y(0) + '" y2="' + Y(0) + '" class="pp-zero"/>';
      for (let p = 0; p <= 14; p += 2) svg += '<text x="' + X(p) + '" y="' + (Ht - 8) + '" text-anchor="middle" class="pp-tick">' + p + '</text>';
      svg += '<text x="' + (L0 - 6) + '" y="' + (Y(0) + 4) + '" text-anchor="end" class="pp-tick">0</text><text x="' + (L0 - 6) + '" y="' + (T + 10) + '" text-anchor="end" class="pp-tick">+' + Math.round(mx) + '</text><text x="' + (L0 - 6) + '" y="' + (Ht - B) + '" text-anchor="end" class="pp-tick">−' + Math.round(mx) + '</text>';
      c.series.forEach(s => { svg += '<polyline class="pp-line" style="' + (s.status === 'verified' ? '' : 'stroke-dasharray:4 3;opacity:.7;') + '" points="' + s.charge.map((q, i) => X(c.pH[i]).toFixed(1) + ',' + Y(q).toFixed(1)).join(' ') + '"><title>' + esc(s.name) + '</title></polyline>'; });
      svg += '</svg>';
      let h = '<h3>Charge against pH</h3><p>Isoelectric point <b>' + (Number.isFinite(r.min) ? fmt(r.min, 2) + (r.spread > 0.005 ? ' to ' + fmt(r.max, 2) : '') : '–') + '</b>' + (r.spread > 0.005 ? ' (a spread of ' + fmt(r.spread, 2) + ' pH units across the sets below)' : '') + '</p>' + svg +
        '<div class="cl-grid">' + field('pH', 'ph', 'number', 'step="0.1" min="0" max="14"') + '</div><table class="wb-table"><thead><tr><th>pK set</th><th>pI</th><th>Charge at pH ' + fmt(CloneBio.numfmt.num(st.ph), 1) + '</th><th>Source</th></tr></thead><tbody>' +
        H.sets().map((s, i) => '<tr><td>' + esc(s.name) + tag(s.status) + '</td><td>' + fmt(r.perSet[i].pI, 2) + '</td><td>' + fmt(H.charge(cur.seq, CloneBio.numfmt.num(st.ph), s.id, { disulfides: bonds }), 2) + '</td><td class="cl-note">' + esc(s.source) + '</td></tr>').join('') + '</tbody></table>' +
        '<p class="cl-note">Published pK sets disagree, so the pI is shown as a range. A set marked "not checked" was not compared with its source. Cysteines in disulfides (chosen above) carry no charge.</p>';
      return h;
    }

    function wheel() {
      const w = K.wheel(cur.seq.slice(0, 40), { angle: CloneBio.numfmt.num(st.angle), scale: st.scale }), m = K.moment(cur.seq, { angle: CloneBio.numfmt.num(st.angle), scale: st.scale, from: 0, to: Math.min(cur.seq.length, st.win) });
      const scan = K.momentScan(cur.seq, { window: Math.min(st.win, cur.seq.length), angle: CloneBio.numfmt.num(st.angle), scale: st.scale });
      const best = scan.reduce((b, x) => (!b || x.perResidue > b.perResidue ? x : b), null), sc = K.SCALES[st.scale];
      const S = 220, R = 82, cx = S / 2, cy = S / 2;
      let svg = '<svg viewBox="0 0 ' + S + ' ' + S + '" class="pp-svg" style="max-width:260px" role="img" aria-label="Helical wheel of the first residues"><circle cx="' + cx + '" cy="' + cy + '" r="' + R + '" fill="none" class="pp-zero"/>';
      w.slice(0, 18).forEach((r, i, a) => {
        const x = cx + R * r.x * (0.55 + 0.45 * (i / Math.max(1, a.length - 1))), y = cy - R * r.y * (0.55 + 0.45 * (i / Math.max(1, a.length - 1)));
        const hydro = r.h > 0;
        svg += '<circle cx="' + x.toFixed(1) + '" cy="' + y.toFixed(1) + '" r="10" fill="' + (hydro ? 'var(--accent)' : 'none') + '" fill-opacity=".35" stroke="var(--muted)"/><text x="' + x.toFixed(1) + '" y="' + (y + 4).toFixed(1) + '" text-anchor="middle" class="pp-tick" style="fill:var(--ink)">' + r.aa + '</text>';
      });
      const a = m.direction * Math.PI / 180;
      svg += '<line x1="' + cx + '" y1="' + cy + '" x2="' + (cx + (R + 8) * Math.sin(a)).toFixed(1) + '" y2="' + (cy - (R + 8) * Math.cos(a)).toFixed(1) + '" stroke="var(--accent)" stroke-width="2"/></svg>';
      return '<h3>Helical wheel and hydrophobic moment</h3><div class="cl-grid"><label>Turn per residue<select class="wb-select" data-t="angle"><option value="100"' + (st.angle == 100 ? ' selected' : '') + '>100° (α-helix)</option><option value="120"' + (st.angle == 120 ? ' selected' : '') + '>120° (3₁₀ helix)</option><option value="160"' + (st.angle == 160 ? ' selected' : '') + '>160°</option><option value="180"' + (st.angle == 180 ? ' selected' : '') + '>180° (β-strand)</option></select></label>' +
        '<label>Scale<select class="wb-select" data-t="scale">' + Object.keys(K.SCALES).map(k => '<option value="' + k + '"' + (st.scale === k ? ' selected' : '') + '>' + K.SCALES[k].name + (K.SCALES[k].status === 'verified' ? '' : ' (not checked)') + '</option>').join('') + '</select></label>' + field('Window (residues)', 'win', 'number', 'min="5" max="40"') + '</div>' +
        '<div style="display:flex;gap:16px;flex-wrap:wrap;align-items:flex-start">' + svg + '<div><p>First ' + Math.min(cur.seq.length, st.win) + ' residues: moment <b>' + fmt(m.mu, 2) + '</b> (' + fmt(m.perResidue, 2) + ' per residue), pointing at ' + fmt(m.direction, 0) + '° on the wheel.</p>' +
        (best ? '<p>Most amphipathic ' + Math.min(st.win, cur.seq.length) + '-residue stretch: residues <b>' + (best.start + 1) + '–' + (best.start + Math.min(st.win, cur.seq.length)) + '</b> (' + fmt(best.perResidue, 2) + ' per residue).</p>' : '') +
        '<p class="cl-note">Filled circles are hydrophobic residues on the chosen scale; the line is the direction of the moment. The wheel shows the first 18 residues. Moment: ' + esc(m.source) + '. Scale: ' + esc(sc.source) + (sc.status === 'verified' ? '' : ' (not checked)') + '.</p></div></div>';
    }

    function digest() {
      let list = [], sites = [];
      try { list = L.digest(cur.seq, st.protease, { missed: st.missed, minLength: st.minLen, fixed: st.alk ? ['carbamidomethyl'] : [] }); sites = L.sites(cur.seq, st.protease); } catch (e) { /* unknown protease: nothing to show */ }
      const p = L.proteases().find(x => x.id === st.protease);
      return '<h3>Digest and peptide masses</h3><div class="cl-grid"><label>Protease<select class="wb-select" data-t="protease">' + L.proteases().map(x => '<option value="' + x.id + '"' + (x.id === st.protease ? ' selected' : '') + '>' + esc(x.name) + '</option>').join('') + '</select></label>' +
        field('Missed cleavages', 'missed', 'number', 'min="0" max="5"') + field('Shortest peptide', 'minLen', 'number', 'min="1" max="50"') + '<label class="wb-check"><input type="checkbox" data-t="alk"' + (st.alk ? ' checked' : '') + '> Cys alkylated (carbamidomethyl)</label></div>' +
        '<p class="cl-note">' + esc(p.name) + ': ' + esc(p.rule) + '. ' + sites.filter(x => !x.blocked).length + ' cut site' + (sites.filter(x => !x.blocked).length === 1 ? '' : 's') + (sites.some(x => x.blocked) ? ', ' + sites.filter(x => x.blocked).length + ' blocked by a following Pro' : '') + '. Rule: ' + esc(stateWord(p.status)) + ' (' + esc(p.source) + '). Masses use element masses from the Audi 2003 and Wieser 2006 tables; m/z is [M+zH]z+ from the monoisotopic mass.</p>' +
        '<div style="max-height:320px;overflow:auto"><table class="wb-table"><thead><tr><th>Residues</th><th>Peptide</th><th>Missed</th><th>Monoisotopic</th><th>Average</th><th>m/z 1+ · 2+ · 3+</th></tr></thead><tbody>' +
        list.slice(0, 400).map(x => '<tr><td>' + (x.from + 1) + '–' + x.to + '</td><td class="mono pp-seq">' + esc(x.seq) + '</td><td>' + x.missed + '</td><td>' + fmt(x.mono, 4) + '</td><td>' + fmt(x.average, 3) + '</td><td>' + [1, 2, 3].map(z => fmt(x.mz[z], 4)).join(' · ') + '</td></tr>').join('') + '</tbody></table></div>' + (list.length > 400 ? '<p class="cl-note">Showing the first 400 of ' + list.length + ' peptides.</p>' : '');
    }

    function intact() {
      const pm = parseMods(st.mods), r = L.intactMass(cur.seq, { mods: pm.mods, disulfides: st.bonds, removeMet: st.rmMet, cTermAmide: st.amide });
      return '<h3>Intact mass with modifications</h3><div class="cl-grid"><label>Modifications<input class="wb-search" data-t="mods" list="pp-mods" placeholder="phospho:2, acetyl" value="' + esc(st.mods) + '"></label><datalist id="pp-mods">' + L.modifications().map(m => '<option value="' + m.id + '">' + esc(m.name) + '</option>').join('') + '</datalist>' +
        field('Disulfide bonds', 'bonds', 'number', 'min="0"') + '<label class="wb-check"><input type="checkbox" data-t="rmMet"' + (st.rmMet ? ' checked' : '') + '> Start Met removed</label><label class="wb-check"><input type="checkbox" data-t="amide"' + (st.amide ? ' checked' : '') + '> C-terminal amide</label></div>' +
        (pm.bad.length ? '<p class="bl-error">Not a known modification: ' + esc(pm.bad.join(', ')) + '. Names are listed as you type.</p>' : '') +
        '<div class="pp-stats"><div class="pp-stat"><span>Monoisotopic mass</span><b>' + fmt(r.mono, 4) + ' Da</b></div><div class="pp-stat"><span>Average mass</span><b>' + fmt(r.average, 2) + ' Da</b></div><div class="pp-stat"><span>Formula</span><b>' + esc(r.formulaText) + '</b></div><div class="pp-stat"><span>m/z (monoisotopic)</span><b>' + r.ions.slice(0, 4).map(i => (i.z) + '+ ' + fmt(i.mz, 3)).join(' · ') + '</b></div></div>' +
        (r.warnings.length ? '<p class="bl-error">' + esc(r.warnings.join(' ')) + '</p>' : '') + '<p class="cl-note">Computed from element counts: residues plus one water, plus each change. Modifications: ' + L.modifications().map(m => esc(m.id)).join(', ') + '. These are the plain chain with the changes you list; processing, cleavage and other changes are not guessed.</p>';
    }

    function gel() {
      const pm = parseMods(st.mods), r = G.estimate(cur.seq, { mods: pm.mods, glycanMass: CloneBio.numfmt.num(st.glycan) || 2500, reduced: st.reduced, removeMet: st.rmMet });
      return '<h3>Size on an SDS gel</h3><div class="cl-grid">' + field('Mass added per glycan (Da)', 'glycan', 'number', 'min="0" step="100"') + '<label class="wb-check"><input type="checkbox" data-t="reduced"' + (st.reduced ? ' checked' : '') + '> Sample reduced</label></div>' +
        '<p>Mass of the chain with the modifications entered above: <b>' + fmt(r.withMods / 1000, 2) + ' kDa</b>' + (r.range.high > r.range.low ? ' (up to ' + fmt(r.range.high / 1000, 2) + ' kDa if all ' + r.glycoSites.length + ' possible glycosylation sites carry a glycan)' : '') + '. This is the size the band would have if SDS bound evenly; a band can run elsewhere.</p>' +
        (r.flags.length ? '<table class="wb-table"><thead><tr><th>Expect</th><th>Why</th><th>Rule</th></tr></thead><tbody>' + r.flags.map(f => '<tr><td>' + ({ slower: 'runs larger', faster: 'runs smaller', smear: 'smear or several bands', either: 'shifts either way', note: 'note' }[f.direction]) + ' (' + f.strength + ')</td><td>' + esc(f.text) + '</td><td class="cl-note">' + esc(f.basis) + '</td></tr>').join('') + '</tbody></table>' : '<p class="cl-note">No known reason for this protein to run away from its mass.</p>') +
        '<p class="cl-note">The thresholds behind these flags are CloneBio rules of thumb, not published constants. Calibrate against your own markers: log₁₀ size falls along a straight line with distance run (Weber and Osborn 1969).</p>';
    }

    // P5 and P6: stretches found by simple rules, each one labelled as a heuristic (core/protein-heuristics.js)
    function rules() {
      const X = CB.proteinheur, rows = [];
      const lc = X.lowComplexity(cur.seq), cc = X.coiledCoil(cur.seq), dis = X.disorder(cur.seq), mods = X.modifications(cur.seq);
      for (const r of lc.regions) rows.push([r.from, r.to, 'Low complexity', 'entropy ' + fmt(r.entropy, 2) + ' bits at its lowest window', lc.method]);
      for (const r of cc.regions) rows.push([r.from, r.to, 'Heptad repeat (coiled-coil-like)', 'score ' + fmt(r.score, 2) + ', register ' + (r.register + 1), cc.method]);
      for (const r of dis.regions) rows.push([r.from, r.to, 'Composition like an unfolded chain', 'charge-hydropathy rule', dis.method]);
      for (const m of mods.motifs.slice(0, 200)) rows.push([m.from, m.to, m.name, esc(m.match) + ' (site ' + (m.site + 1) + ')', 'Residue pattern only; it does not show the site is modified']);
      rows.sort((a, b) => a[0] - b[0]);
      const w = dis.whole;
      let h = '<h3>Stretches found by simple rules</h3><p class="cl-note"><b>HEURISTIC.</b> These are rules of thumb on the sequence alone, not predictions tested against experiment, and most of their settings are the program\'s own, not taken from a published source (each entry says which). A hit is a reason to look, never a result.</p>';
      h += Number.isFinite(w.hydropathy) ? '<p>Whole chain: mean hydropathy ' + fmt(w.hydropathy, 3) + ', mean net charge per residue ' + fmt(w.charge, 3) + ', boundary ' + fmt(w.boundary, 3) + ': ' + (w.disordered ? 'on the unfolded side' : 'on the folded side') + ' of the charge-hydropathy rule.</p>' : '';
      h += rows.length ? '<div style="max-height:320px;overflow:auto"><table class="wb-table"><thead><tr><th>Residues</th><th>Kind</th><th>Detail</th><th>Method</th></tr></thead><tbody>' + rows.map(r => '<tr><td>' + (r[0] + 1) + '–' + r[1] + '</td><td>' + esc(r[2]) + '</td><td>' + r[3] + '</td><td>' + esc(r[4]) + '</td></tr>').join('') + '</tbody></table></div>' : '<p class="cl-help">No stretch matched any rule.</p>';
      h += '<p class="cl-note">Consensus patterns used: ' + mods.catalogue.map(c => esc(c.name) + ' (' + esc(c.source) + ')').join('; ') + '. None of these patterns has been checked against its source.</p>';
      return h;
    }

    function importer() {
      const have = Host && Host.proteinFetch;
      return '<h3>Import a protein</h3><p class="cl-help">' + (have ? 'Type an accession and press the button. <b>This sends the accession, and nothing else, over the internet to NCBI\'s protein database.</b> You are asked to agree first. ' : 'Fetching by accession is available in the desktop app. ') + 'Or paste a record (GenPept, FASTA or keyed text) below. The source is kept in the document\'s comment.</p>' +
        (have ? '<div class="cl-grid"><label>Accession<input class="wb-search" data-t="acc" placeholder="NP_000509.1" value="' + esc(st.acc) + '"></label></div><div class="cl-actions"><button type="button" data-act="fetch"' + (st.busy ? ' disabled' : '') + '>' + (st.busy ? 'Asking NCBI…' : 'Fetch from NCBI…') + '</button></div>' : '') +
        '<label class="cl-wide">Pasted record<textarea class="wb-search" rows="4" data-t="paste" style="width:100%" placeholder="LOCUS ... or &gt;name ...">' + esc(st.paste) + '</textarea></label><div class="cl-actions"><button type="button" data-act="paste">Open the pasted record</button></div>' +
        (st.msg ? '<p class="' + (st.err ? 'bl-error' : 'cl-note') + '">' + esc(st.msg) + '</p>' : '');
    }

    function render(p) {
      if (p) cur = p;
      const has = cur.seq && cur.seq.length;
      const active = document.activeElement && el.contains(document.activeElement) ? document.activeElement.dataset.t : null;
      el.innerHTML = (has ? concentration() + charge() + wheel() + digest() + intact() + gel() + rules() : '') + importer();
      if (active) { const x = el.querySelector('[data-t="' + active + '"]'); if (x && x.focus) { x.focus(); if (x.setSelectionRange && x.type !== 'number') { try { x.setSelectionRange(x.value.length, x.value.length); } catch (_) { /* some inputs have no caret */ } } } }
    }

    el.addEventListener('change', e => {
      const t = e.target, k = t.dataset.t;
      if (!k) return;
      st[k] = t.type === 'checkbox' ? t.checked : t.type === 'number' ? (t.value === '' ? '' : CloneBio.numfmt.fromInput(t)) : t.value;
      if (k === 'missed') st.missed = Math.max(0, Math.min(5, CloneBio.numfmt.fromInput(t) || 0));
      if (k === 'paste' || k === 'acc') return;
      render();
    });
    el.addEventListener('click', async e => {
      const b = e.target.closest('[data-act]');
      if (!b) return;
      st.err = false; st.msg = '';
      try {
        if (b.dataset.act === 'paste') {
          const r = I.parseRecord(st.paste, { via: 'pasted' });
          options.openDoc(r.doc); st.msg = 'Opened ' + r.doc.name + ' (' + r.doc.seq.length + ' aa).' + (r.warnings.length ? ' ' + r.warnings.join(' ') : '');
        } else if (b.dataset.act === 'fetch') {
          const chk = I.checkAccession(st.acc);
          if (!chk.ok) throw new Error(chk.error);
          st.busy = true; render();
          const got = await Host.proteinFetch(chk.accession);
          st.busy = false;
          if (got.error) throw new Error(got.error);
          const r = I.parseRecord(got.text, { accession: got.accession, retrieved: got.retrieved, via: 'efetch' });
          options.openDoc(r.doc); st.msg = 'Opened ' + r.doc.name + ' (' + r.doc.seq.length + ' aa) from NCBI Protein.' + (r.warnings.length ? ' ' + r.warnings.join(' ') : '');
        }
      } catch (err) { st.busy = false; st.err = true; st.msg = err.message; }
      render();
    });
    return { render, destroy() { el.remove(); } };
  }

  V.createProteinTools = createProteinTools;
})(self);
