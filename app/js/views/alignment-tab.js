// The Alignment tab: line up sequences and see where they match and differ.
//   reads    align each sequence to a reference (end gaps are free, reads are turned round if they fit the other way)
//   global   align whole sequences end to end
//   local    the best matching stretch of two sequences
//   bam      the reads of a BAM file shown against a reference, with coverage and variants (desktop app)
//
//   const t = CloneBio.views.createAlignmentTab(host, { getSequences() -> [{ tabId, name, doc }], referenceTab, startMode, importFiles() -> [{ name, bytes }],
//                                                      bam: { choose(), analyze(query) } | null, saveFile(name, bytes, ext) });
//   t.useReference(tabId, mode);  t.refresh();  t.destroy();
// Opened from a sequence, the tab aligns against that sequence: bring in a FASTA or multi-FASTA file (or paste, or tick other open sequences) to align to it.
// The left side sets the alignment up; the right shows the result: a summary card for each sequence, the alignment in wrapped blocks with
// differences marked, a conservation bar, and a list of differences you can click to jump to.
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const A = CB.align, dna = CB.dna;
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = n => CloneBio.numfmt.format(n);
  const MODES = [['reads', 'Against a reference', 'Reads or sequences compared with one reference'], ['global', 'Whole sequences', 'Every sequence aligned end to end'], ['local', 'Best matching part', 'The best stretch two sequences share'], ['bam', 'BAM file', 'The reads of a BAM file shown against the reference']];
  const BARS = '▁▂▃▄▅▆▇█';

  function createAlignmentTab(host, options) {
    const state = { msg: '', codon: false, table: 1, figure: null, model: 'p', cmp: null, mode: 'reads', picked: new Set(), ref: null, pasted: [], dots: true, colour: false, size: 13, pasteOpen: false, seqMode: 'reads', bam: null, bamView: null, scoring: { match: Number(CB.defaults.get('alignMatch')), mismatch: Number(CB.defaults.get('alignMismatch')), gapOpen: Number(CB.defaults.get('alignGapOpen')), gapExtend: Number(CB.defaults.get('alignGapExtend')) }, result: null, error: '', busy: false, per: 60 };
    let nextPaste = 1;
    const modes = () => MODES.filter(m => m[0] !== 'bam' || options.bam);

    host.textContent = '';
    const el = document.createElement('div');
    el.className = 'al';
    host.appendChild(el);
    el.innerHTML = '<aside class="al-side"></aside><section class="al-main" aria-live="polite"></section><div class="al-droptip" aria-hidden="true">Drop a BAM file or sequence files (FASTA, GenBank) here</div>';
    const form = el.querySelector('.al-side'), out = el.querySelector('.al-main');

    const open = () => options.getSequences();
    // everything that can be aligned: open tabs, then imported and pasted sequences
    const all = () => open().map(s => ({ key: 't' + s.tabId, name: s.name, seq: s.doc.seq, molecule: s.doc.molecule, source: 'open', doc: s.doc })).concat(state.pasted.map(p => ({ key: p.key, name: p.name, seq: p.seq, molecule: p.molecule, pasted: true, source: p.source || 'pasted' })));
    const unit = s => (s.molecule === 'protein' ? ' aa' : ' bp');

    // ── the set-up side ──
    function drawForm() {
      const bamMode = state.mode === 'bam';
      const seqs = all().filter(s => !bamMode || s.molecule !== 'protein');
      for (const k of [...state.picked]) if (!all().some(s => s.key === k)) state.picked.delete(k);
      if (state.ref && !all().some(s => s.key === state.ref)) state.ref = null;
      if (!bamMode && state.ref && !state.picked.has(state.ref)) state.ref = null;
      if (!state.ref && !bamMode && state.picked.size) state.ref = [...state.picked][0];
      const refSeq = seqs.find(s => s.key === state.ref);
      let h = '<div class="al-head"><h2>Alignment</h2><p class="al-sub">' + (bamMode ? 'Show the reads of a BAM file against a reference.' : 'Tick the sequences to compare, then press Align.') + '</p></div>';
      // the BAM view is a different job, so it is a separate choice; the three ways of lining up sequences are under More options
      if (options.bam) h += '<div class="al-seg" role="group" aria-label="What to do">' + [['seq', 'Align sequences', !bamMode], ['bam', 'Show BAM reads', bamMode]].map(([id, label, on]) => '<button type="button" data-top="' + id + '" class="' + (on ? 'on' : '') + '" aria-pressed="' + on + '">' + label + '</button>').join('') + '</div>';
      if (bamMode) {
        h += '<div class="al-refcard' + (refSeq ? '' : ' empty') + '"><span class="al-badge">Reference</span>' + (refSeq ? '<b title="' + esc(refSeq.name) + '">' + esc(refSeq.name) + '</b><span class="al-meta">' + fmt(refSeq.seq.length) + unit(refSeq) + '</span>' : '<span class="al-meta">Choose the sequence the reads were aligned to.</span>') + '</div>';
        h += '<div class="al-label">Reads</div><div class="al-bamfile">' + (state.bam ? '<span class="al-iname" title="' + esc(state.bam.path || state.bam.name) + '">' + esc(state.bam.name) + '</span><span class="al-meta">' + state.bam.references.length + ' reference' + (state.bam.references.length === 1 ? '' : 's') + '</span>' : '<span class="al-meta">No BAM file chosen yet.</span>') + '</div>';
        h += '<button type="button" class="al-add" data-act="choosebam">' + (state.bam ? 'Choose another BAM file…' : 'Choose a BAM file…') + '</button>';
      }
      h += '<div class="al-label">' + (bamMode ? 'Reference sequence' : 'Sequences') + (bamMode ? '' : ' <span class="al-count">' + state.picked.size + ' ticked</span>') + '</div>';
      h += '<div class="al-list">' + (seqs.length ? seqs.map(s => {
        const on = state.picked.has(s.key), isRef = bamMode && state.ref === s.key;
        return '<div class="al-item' + (on || isRef ? ' on' : '') + (isRef ? ' ref' : '') + '">' +
          (bamMode ? '<button type="button" class="al-pickref" data-makeref="' + esc(s.key) + '" aria-pressed="' + isRef + '"><span class="al-iname" title="' + esc(s.name) + '">' + esc(s.name) + '</span></button>' :
            '<label class="al-pick"><input type="checkbox" data-pick="' + esc(s.key) + '"' + (on ? ' checked' : '') + '><span class="al-iname" title="' + esc(s.name) + '">' + esc(s.name) + '</span></label>') +
          '<span class="al-meta">' + fmt(s.seq.length) + unit(s) + '</span>' +
          (s.pasted ? '<button type="button" class="al-x" data-del="' + esc(s.key) + '" aria-label="Remove ' + esc(s.name) + '">×</button>' : '') + '</div>';
      }).join('') : '<p class="al-empty">No sequences yet. Open sequences as tabs, or add one below.</p>') + '</div>';
      h += '<div class="al-adds"><button type="button" class="al-add" data-act="import">Open a file…</button><button type="button" class="al-add" data-act="togglepaste" aria-expanded="' + state.pasteOpen + '">Paste a sequence</button></div>';
      if (state.pasteOpen) h += '<div class="al-paste"><input class="wb-search" data-paste="name" placeholder="Name (optional)"><textarea class="st-text mono" rows="4" data-paste="text" placeholder="Paste bases or amino acids, or FASTA" spellcheck="false"></textarea><button type="button" data-act="paste">Add to the list</button></div>';
      if (!bamMode) {
        const sc = state.scoring, picked = seqs.filter(x => state.picked.has(x.key));
        // with more than one ticked and the usual way of working, which one is the reference is the only question that matters
        if (state.mode === 'reads' && picked.length >= 2) h += '<label class="al-refsel">Compare the others with<select data-refsel>' + picked.map(x => '<option value="' + esc(x.key) + '"' + (x.key === state.ref ? ' selected' : '') + '>' + esc(x.name) + '</option>').join('') + '</select></label>';
        h += '<details class="al-adv"><summary>More options</summary>' +
          '<label class="al-how">How to line them up<select data-how>' + [['reads', 'Against one reference (reads)'], ['global', 'Whole sequences, end to end'], ['local', 'Best matching part of two']].map(([v, l]) => '<option value="' + v + '"' + (state.mode === v ? ' selected' : '') + '>' + l + '</option>').join('') + '</select></label>' +
          '<label class="wb-check al-codon"><input type="checkbox" data-codon' + (state.codon ? ' checked' : '') + '> Keep codons together (coding DNA, whole sequences)</label>' +
          (state.codon ? '<label class="al-how">Genetic code<select data-table aria-label="Genetic code">' + CB.gencode.list().map(t => '<option value="' + t.id + '"' + (t.id === state.table ? ' selected' : '') + '>' + t.id + ' · ' + esc(t.name) + '</option>').join('') + '</select></label>' : '') +
          '<div class="al-score">' + [['match', 'Match (DNA)'], ['mismatch', 'Mismatch (DNA)'], ['gapOpen', 'Gap open'], ['gapExtend', 'Gap extend']].map(([k, l]) => '<label>' + l + '<input class="wb-search" type="number" step="any" data-sc="' + k + '" value="' + sc[k] + '"></label>').join('') + '</div><p class="al-note">A gap of k bases costs the opening cost plus (k − 1) × the extension cost. Proteins use BLOSUM62.</p></details>';
        h += '<button type="button" class="primary al-run" data-act="run"' + (state.picked.size < 2 || state.busy ? ' disabled' : '') + '>' + (state.busy ? 'Aligning…' : 'Align') + '</button>';
        h += '<p class="al-hint">' + (state.picked.size < 2 ? 'Tick at least two sequences.' : state.mode === 'local' && state.picked.size !== 2 ? 'A best-matching-part alignment compares exactly two sequences.' : '') + '</p>';
      } else {
        h += '<p class="al-hint">' + (!state.bam ? 'Choose a BAM file to see its reads.' : !state.ref ? 'Choose the reference sequence.' : 'Showing the reads. Duplicate, secondary and supplementary reads are left out.') + '</p>';
      }
      form.innerHTML = h;
    }

    // ── running ──
    function parsePaste(name, text) {
      const t = String(text || '').trim();
      if (!t) return null;
      const fa = t.startsWith('>') ? t.split(/\r?\n/) : null;
      let nm = name || '', body = t;
      if (fa) { nm = nm || fa[0].slice(1).trim().split(/\s+/)[0]; body = fa.slice(1).join(''); }
      const letters = body.replace(/[^A-Za-z*-]/g, '').replace(/-/g, '').toUpperCase();
      if (!letters) return null;
      const isDna = /^[ACGTRYSWKMBDHVNU]+$/.test(letters);
      return { key: 'p' + (nextPaste++), name: nm || 'Pasted ' + (state.pasted.length + 1), seq: isDna ? letters.replace(/U/g, 'T') : letters, molecule: isDna ? 'DNA' : 'protein', source: 'pasted' };
    }

    const tick = () => new Promise(r => setTimeout(r, 0));
    const progress = txt => { const b = out.querySelector('.al-busy'); if (b) b.lastChild.textContent = txt; };
    async function run() {
      const picked = all().filter(s => state.picked.has(s.key));
      state.error = ''; state.msg = ''; state.result = null; state.figure = null; state.cmp = null;
      if (picked.length < 2) { state.error = 'Choose at least two sequences.'; return drawOut(); }
      const mols = new Set(picked.map(s => s.molecule));
      if (mols.size > 1) { state.error = 'DNA and protein sequences cannot be aligned to each other. Choose sequences of one kind.'; return drawOut(); }
      const molecule = [...mols][0];
      const opts = Object.assign({ molecule }, state.scoring);
      state.busy = true; drawForm(); killBamView(); out.innerHTML = '<div class="al-busy"><span class="al-spin" aria-hidden="true"></span>Aligning…</div>';
      // let the page paint "Aligning…" before the work starts; a long job reports where it is and lets the page breathe between steps
      await tick();
      {
        try {
          if (state.mode === 'reads') {
            const refIdx = Math.max(0, picked.findIndex(s => s.key === state.ref));
            const ref = picked[refIdx], reads = picked.filter((s, i) => i !== refIdx);
            const turned = [], seqs = [ref.seq];
            let done = 0;
            for (const r of reads) {
              if (reads.length > 1) { progress('Aligning ' + (++done) + ' of ' + reads.length + '…'); await tick(); }
              const p = A.readAgainstReference(ref.seq, r.seq, Object.assign({}, opts, { mode: 'overlap' }));
              turned.push(p.reversed); seqs.push(p.reversed ? dna.reverseComplement(r.seq) : r.seq);
            }
            const m = reads.length === 1 ? pairRows(ref.seq, seqs[1], opts) : A.multiple(seqs, Object.assign({}, opts, { center: 0, mode: 'overlap' }));
            state.result = { kind: 'reads', names: [ref.name].concat(reads.map(r => r.name)), rows: m.rows, turned: [false].concat(turned), molecule, refKey: ref.key, reads: reads.map(r => ({ name: r.name, seq: r.seq })) };
          } else if (state.mode === 'global') {
            if (picked.length > 2) { progress('Aligning ' + picked.length + ' sequences…'); await tick(); }
            let m, notes = [];
            if (state.codon && molecule === 'DNA') { const c = CB.codonalign.codonAlign(picked.map(s => s.seq), { table: state.table, gapOpen: opts.gapOpen, gapExtend: opts.gapExtend }); m = { rows: c.rows }; notes = c.notes; }
            else m = picked.length === 2 ? pairRows(picked[0].seq, picked[1].seq, Object.assign({}, opts, { mode: 'global' })) : A.progressive(picked.map(s => s.seq), opts);
            state.result = { kind: 'global', names: picked.map(s => s.name), keys: picked.map(s => s.key), rows: m.rows, molecule, score: m.score, star: !!m.star, codon: !!(state.codon && molecule === 'DNA'), notes };
          } else {
            if (picked.length !== 2) throw new Error('A local alignment compares exactly two sequences. Tick two.');
            const r = A.pairwise(picked[0].seq, picked[1].seq, Object.assign({}, opts, { mode: 'local' }));
            state.result = { kind: 'local', names: picked.map(s => s.name), rows: [r.a, r.b], molecule, score: r.score, local: r, offsets: [r.aFrom, r.bFrom] };
          }
        } catch (e) { state.error = e.message; }
        state.busy = false; drawForm(); drawOut();
      }
    }
    function pairRows(a, b, opts) { const r = A.pairwise(a, b, opts); return { rows: [r.a, r.b], score: r.score }; }

    // ── the result side ──
    // how many columns fit in a line: measure one letter at the chosen size
    function columnsThatFit(nameW) {
      const probe = document.createElement('span');
      probe.className = 'al-probe'; probe.style.fontSize = state.size + 'px'; probe.textContent = 'ACGTACGTAC';
      el.appendChild(probe);
      const cw = probe.getBoundingClientRect().width / 10 || 8;
      probe.remove();
      const avail = out.clientWidth - 48 - nameW * (state.size * 0.62) - 84;
      return Math.max(20, Math.floor(avail / cw / 10) * 10);
    }

    function stats(ref, row) {
      let both = 0, same = 0, gaps = 0, sub = 0;
      for (let k = 0; k < ref.length; k++) {
        const x = ref[k], y = row[k];
        if (x !== '-' && y !== '-') { both++; if (x === y) same++; else sub++; } else if ((x === '-') !== (y === '-')) gaps++;
      }
      return { both, same, gaps, sub };
    }

    function killBamView() { if (state.bamView) { state.bamView.destroy(); state.bamView = null; } }

    // the BAM view fills the result side once there is a file and a reference
    function drawBam() {
      killBamView();
      const refSeq = all().find(s => s.key === state.ref);
      if (!state.bam || !refSeq) {
        out.innerHTML = '<div class="al-placeholder"><div class="al-ph-icon" aria-hidden="true">' + root.CloneBioIcons.align + '</div><h3>Show the reads of a BAM file</h3><p>Choose the <b>reference sequence</b> the reads were aligned to, then <b>choose a BAM file</b>. You will see read depth, the variants called from the reads, and every read stacked against the reference with its differences coloured.</p></div>';
        return;
      }
      out.textContent = '';
      state.bamView = V.createBamView(out, { getDoc: () => ({ name: refSeq.name, seq: refSeq.seq, molecule: 'DNA' }), bam: state.bam, analyze: q => options.bam.analyze(q), saveFile: options.saveFile });
    }

    function drawOut() {
      killBamView();
      if (state.error) { out.innerHTML = '<div class="al-banner error" role="alert">' + esc(state.error) + '</div>'; return; }
      if (state.mode === 'bam') return drawBam();
      const r = state.result;
      if (!r) {
        out.innerHTML = '<div class="al-placeholder"><div class="al-ph-icon" aria-hidden="true">' + root.CloneBioIcons.align + '</div><h3>Nothing aligned yet</h3><p>Choose a reference and the sequences to compare on the left, then press <b>Align</b>. The result appears here: how well each sequence matches, the alignment itself with every difference marked, and a list of the differences.</p></div>';
        return;
      }
      const rows = r.rows, len = rows[0].length, prot = r.molecule === 'protein', ref = rows[0];
      let h = '<div class="al-bar"><div class="al-title">' + (r.kind === 'reads' ? 'Against ' + esc(r.names[0]) : r.kind === 'local' ? 'Best matching part' : 'Whole sequences') + ' <span class="al-meta">' + fmt(len) + ' columns' + (r.score != null ? ' · score ' + (Math.round(r.score * 10) / 10) : '') + '</span></div>' +
        '<div class="al-tools">' +
        (r.kind === 'reads' && /^t\d+$/.test(r.refKey || '') && options.showOnReference && r.molecule !== 'protein' ? '<button type="button" class="primary" data-act="show-under">Show under ' + esc(r.names[0]) + '</button>' : '') +
        '<button type="button" data-act="fasta">Save as FASTA</button><button type="button" data-act="copy">Copy</button>' +
        '<details class="al-display"><summary>Display</summary><div class="al-displaybox"><label class="wb-check"><input type="checkbox" data-dots' + (state.dots ? ' checked' : '') + '> Dots for matches</label>' +
        '<label class="wb-check"><input type="checkbox" data-colour' + (state.colour ? ' checked' : '') + '> Colour the letters</label>' +
        '<label class="al-size">Text <input type="range" min="10" max="18" value="' + state.size + '" data-size aria-label="Text size"></label></div></details></div></div>';
      for (const n of r.notes || []) h += '<p class="al-note">' + esc(n) + '</p>';
      if (r.codon) h += '<p class="al-note">Codons were kept whole: each gap is a whole number of codons, and the alignment was found on the translated proteins.</p>';
      if (r.star) h += '<p class="al-note">These sequences are long, so they were lined up in pairs against the most central one (a star alignment) rather than all together. That is quick and fine for sequences that are mostly alike.</p>';
      // a card for each sequence compared with the first
      h += '<div class="al-cards">' + rows.slice(1).map((row, i) => {
        const s = stats(ref, row), pct = s.both ? s.same / s.both * 100 : 0, cls = pct >= 98 ? 'good' : pct >= 90 ? 'ok' : 'low';
        return '<div class="al-card"><div class="al-card-name" title="' + esc(r.names[i + 1]) + '">' + esc(r.names[i + 1]) + (r.turned && r.turned[i + 1] ? ' <span class="al-tag">reverse strand</span>' : '') + '</div>' +
          (s.both ? '<div class="al-pct ' + cls + '">' + (Math.round(pct * 10) / 10) + '<small>% identical</small></div><div class="al-meter"><span class="' + cls + '" style="width:' + pct.toFixed(1) + '%"></span></div>' +
            '<div class="al-facts"><span>' + fmt(s.both) + ' aligned ' + (prot ? 'residues' : 'bases') + '</span><span>' + fmt(s.sub) + ' ' + (s.sub === 1 ? 'difference' : 'differences') + '</span><span>' + fmt(s.gaps) + ' gap' + (s.gaps === 1 ? '' : 's') + '</span></div>' : '<div class="al-pct low">–<small>no overlap</small></div>') + '</div>';
      }).join('') + '</div>';
      // the alignment in wrapped blocks
      const cons = A.consensus(rows);
      const nameW = Math.min(18, Math.max(6, ...r.names.map(n => n.length)));
      const per = columnsThatFit(nameW), light = len * rows.length > 80000;
      state.per = per;
      const label = n => esc(n.length > nameW ? n.slice(0, nameW - 1) + '…' : n);
      const offs = r.offsets || rows.map(() => 0);
      const pos = rows.map((x, i) => offs[i] || 0);
      const colourOn = state.colour && !light;
      const cell = (c, i, k) => {
        if (c === '-') return ['g', '–'];
        if (i > 0 && ref[k] === '-') return ['ins', c];
        if (i > 0 && c !== ref[k]) return ['d', c];
        if (i > 0 && state.dots) return ['m', '·'];
        return [colourOn ? 'b-' + c : '', c];
      };
      h += '<div class="al-view" role="group" aria-label="Alignment" style="font-size:' + state.size + 'px">';
      for (let s = 0; s < len; s += per) {
        const e = Math.min(len, s + per), blockIndex = Math.floor(s / per);
        h += '<div class="al-block" data-block="' + blockIndex + '">';
        let ruler = '';
        for (let k = s; k < e; k += 10) ruler += String(k + 1).padEnd(Math.min(10, e - k));
        h += '<div class="al-line al-rule"><span class="al-nm"></span><span class="al-bases">' + esc(ruler) + '</span><span class="al-pos"></span></div>';
        rows.forEach((row, i) => {
          let line = '', run = '', cur = null;
          const flush = () => { if (run) line += cur ? '<span class="' + cur + '">' + esc(run) + '</span>' : esc(run); run = ''; };
          for (let k = s; k < e; k++) {
            const [cls, ch] = cell(row[k], i, k);
            if (cls !== cur) { flush(); cur = cls; }
            run += ch;
          }
          flush();
          let n = 0; for (let k = s; k < e; k++) if (row[k] !== '-') n++;
          pos[i] += n;
          h += '<div class="al-line' + (i === 0 ? ' al-refline' : '') + '"><span class="al-nm" title="' + esc(r.names[i]) + '">' + label(r.names[i]) + '</span><span class="al-bases">' + line + '</span><span class="al-pos">' + pos[i] + '</span></div>';
        });
        let bar = '';
        for (let k = s; k < e; k++) { const v = cons.conservation[k]; bar += BARS[Math.max(0, Math.min(7, Math.round(v * 7)))]; }
        h += '<div class="al-line al-cons"><span class="al-nm">match</span><span class="al-bases">' + bar + '</span><span class="al-pos"></span></div>';
        h += '</div>';
      }
      h += '</div>';
      // the differences from the reference, each a jump to its place in the alignment
      if (r.kind === 'reads' || r.kind === 'global') {
        let t = '', count = 0;
        rows.slice(1).forEach((row, i) => {
          for (const v of A.variants(ref, row)) {
            count++;
            const change = v.type === 'substitution' ? '<span class="mono">' + esc(v.ref) + ' → ' + esc(v.alt) + '</span>' : v.type === 'insertion' ? 'extra <span class="mono">' + esc(v.alt) + '</span>' : 'missing <span class="mono">' + esc(v.ref) + '</span>';
            const where = v.type === 'insertion' ? 'after ' + v.refPos : v.type === 'deletion' && v.ref.length > 1 ? v.refPos + '–' + (v.refPos + v.ref.length - 1) : v.refPos;
            t += '<tr class="al-var" data-col="' + v.column + '" tabindex="0"><td>' + esc(r.names[i + 1]) + '</td><td><span class="al-pill ' + v.type + '">' + v.type + '</span></td><td>' + where + '</td><td>' + change + '</td></tr>';
          }
        });
        h += '<h3 class="al-h">Differences from ' + esc(r.names[0]) + (count ? ' <span class="al-meta">' + fmt(count) + '</span>' : '') + '</h3>' +
          (count ? '<div class="al-tablewrap"><table class="wb-table al-table"><thead><tr><th>Sequence</th><th>Type</th><th>Position in ' + esc(r.names[0]) + '</th><th>Change</th></tr></thead><tbody>' + t + '</tbody></table></div>' : '<p class="al-note">No differences where the sequences overlap.</p>');
      }
      if (r.kind === 'global') h += moreSection(r);
      out.innerHTML = h;
    }

    // Beyond the alignment itself (Wave 2): add ticked sequences to it, a tree, a logo, and a feature-aware comparison of two open sequences.
    function moreSection(r) {
      const have = new Set(r.keys || []), extra = all().filter(x => state.picked.has(x.key) && !have.has(x.key) && x.molecule === r.molecule);
      let h = '<h3 class="al-h">Add, tree and logo</h3>' + (state.msg ? '<div class="al-banner error" role="alert">' + esc(state.msg) + '</div>' : '') + '<div class="al-tools">';
      if (extra.length) h += '<button type="button" data-act="addmore">Add ' + extra.length + ' more ticked ' + (extra.length === 1 ? 'sequence' : 'sequences') + ' to this alignment</button>';
      h += '<label class="al-how">Distance<select data-model aria-label="Distance for the tree"><option value="p"' + (state.model === 'p' ? ' selected' : '') + '>Proportion different</option><option value="jc"' + (state.model === 'jc' ? ' selected' : '') + '>Corrected for repeated changes</option></select></label>' +
        '<button type="button" data-act="tree"' + (r.rows.length < 2 ? ' disabled' : '') + '>Draw a tree</button><button type="button" data-act="logo">Draw a logo</button>';
      const picked = all().filter(x => (r.keys || []).includes(x.key));
      if (picked.length === 2 && picked.every(x => x.doc && x.molecule === 'DNA')) h += '<button type="button" data-act="compare">Compare features</button>';
      h += '</div>';
      if (state.figure) h += '<div class="al-figure" style="background:#fff;padding:8px;overflow:auto;border-radius:6px">' + state.figure.svg + '</div><div class="al-tools"><button type="button" data-act="fig-svg">Save as SVG</button><button type="button" data-act="fig-pdf">Save as PDF</button>' + (state.figure.newick ? '<button type="button" data-act="fig-newick">Save tree as Newick text</button>' : '') + '</div>' +
        (state.figure.note ? '<p class="al-note">' + esc(state.figure.note) + '</p>' : '');
      if (state.cmp) {
        const c = state.cmp;
        h += '<h3 class="al-h">Features compared</h3><p class="al-note">' + esc(r.names[0]) + ' and ' + esc(r.names[1]) + ': ' + (Math.round(c.identity * 1000) / 10) + '% of the longer sequence is shared in order. ' + c.diff.lines.map(esc).join(' ') + '</p>' +
          (c.features.length ? '<div class="al-tablewrap"><table class="wb-table al-table"><thead><tr><th>Difference</th></tr></thead><tbody>' + c.features.map(f => '<tr><td>' + esc(f.text) + '</td></tr>').join('') + '</tbody></table></div>' : '<p class="al-note">No feature differs.</p>');
      }
      return h;
    }
    const stripXml = svg => svg.replace(/^<\?xml[^>]*>\s*/, '');
    function makeFigure(kind) {
      const r = state.result, rows = r.rows.map(x => x.toUpperCase());
      const names = r.names.map(n => n.replace(/\s+/g, '_'));
      if (kind === 'tree') {
        const d = CB.phylo.distances(rows, { model: state.model, molecule: r.molecule });
        const tree = CB.phylo.neighbourJoining(d.matrix, r.names);
        const sc = CB.phylo.treeScene(tree);
        return { scene: sc, svg: stripXml(CB.scene.toSvg(sc)), name: 'tree', newick: CB.phylo.newick(tree) + '\n', note: 'Neighbour-joining (Saitou and Nei 1987) on ' + (state.model === 'jc' ? 'corrected' : 'plain proportion') + ' distances; the tree has no root of its own and is drawn from the middle of its longest path. Columns with a gap in either sequence are skipped for that pair. A tree from a few short sequences is a quick look, not evidence of ancestry.' };
      }
      const sc = CB.logo.logoScene(rows, { molecule: r.molecule });
      return { scene: sc, svg: stripXml(CB.scene.toSvg(sc)), name: 'logo', note: 'Information content in bits per column (Schneider and Stephens 1990), with the correction for few sequences. Gaps lower a column\'s height. With only a few sequences the heights are rough.' };
    }

    // ── events ──
    el.addEventListener('click', e => {
      const t = e.target;
      const top = t.closest('[data-top]');
      if (top) { state.mode = top.dataset.top === 'bam' ? 'bam' : state.seqMode; state.error = ''; drawForm(); drawOut(); return; }
      const mk = t.closest('[data-makeref]');
      if (mk) { state.ref = mk.dataset.makeref; state.picked.add(state.ref); drawForm(); if (state.mode === 'bam') drawOut(); return; }
      const del = t.closest('[data-del]');
      if (del) { state.pasted = state.pasted.filter(p => p.key !== del.dataset.del); state.picked.delete(del.dataset.del); drawForm(); if (state.mode === 'bam') drawOut(); return; }
      const vr = t.closest('.al-var');
      if (vr) { jumpTo(Number(vr.dataset.col)); return; }
      const b = t.closest('[data-act]');
      if (!b) return;
      const a = b.dataset.act;
      if (a === 'run') run();
      else if (a === 'import') importFasta();
      else if (a === 'show-under' && state.result && state.result.reads) options.showOnReference({ tabId: Number(state.result.refKey.slice(1)), reads: state.result.reads });
      else if (a === 'choosebam') chooseBam();
      else if (a === 'tree' || a === 'logo') { state.msg = ''; try { state.figure = makeFigure(a); } catch (err) { state.figure = null; state.msg = err.message; } drawOut(); }
      else if (a === 'fig-svg' && state.figure) options.saveFile(state.figure.name, new TextEncoder().encode(CB.scene.toSvg(state.figure.scene)), 'svg');
      else if (a === 'fig-pdf' && state.figure) options.saveFile(state.figure.name, CB.scene.toPdf(state.figure.scene), 'pdf');
      else if (a === 'fig-newick' && state.figure) options.saveFile('tree', new TextEncoder().encode(state.figure.newick), 'txt');
      else if (a === 'addmore' && state.result) {
        const r = state.result, have = new Set(r.keys), extra = all().filter(x => state.picked.has(x.key) && !have.has(x.key) && x.molecule === r.molecule);
        try {
          const m = A.addToAlignment(r.rows, extra.map(x => x.seq), Object.assign({ molecule: r.molecule }, state.scoring));
          state.result = Object.assign({}, r, { rows: m.rows, names: r.names.concat(extra.map(x => x.name)), keys: r.keys.concat(extra.map(x => x.key)), codon: false });
          state.figure = null; state.cmp = null; state.msg = '';
        } catch (err) { state.msg = err.message; }
        drawOut();
      } else if (a === 'compare' && state.result) {
        const two = all().filter(x => (state.result.keys || []).includes(x.key));
        state.msg = ''; try { state.cmp = CB.compare.compare(two[0].doc, two[1].doc); } catch (err) { state.msg = err.message; }
        drawOut();
      }
      else if (a === 'togglepaste') { state.pasteOpen = !state.pasteOpen; drawForm(); }
      else if (a === 'paste') {
        const p = parsePaste(form.querySelector('[data-paste=name]').value.trim(), form.querySelector('[data-paste=text]').value);
        if (p) { state.pasted.push(p); state.picked.add(p.key); state.pasteOpen = false; drawForm(); }
      } else if (a === 'fasta' && state.result) {
        const r = state.result;
        const text = r.rows.map((row, i) => '>' + r.names[i].replace(/\s+/g, '_') + '\n' + row.replace(/(.{60})/g, '$1\n').replace(/\n$/, '')).join('\n') + '\n';
        options.saveFile('alignment', new TextEncoder().encode(text), 'fa');
      } else if (a === 'copy' && state.result) {
        const r = state.result, w = Math.max(...r.names.map(n => n.length));
        const text = r.rows.map((row, i) => r.names[i].padEnd(w) + '  ' + row).join('\n');
        if (navigator.clipboard) navigator.clipboard.writeText(text).catch(() => {});
      }
    });
    el.addEventListener('keydown', e => { const vr = e.target.closest && e.target.closest('.al-var'); if (vr && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); jumpTo(Number(vr.dataset.col)); } });
    el.addEventListener('change', e => {
      const t = e.target;
      if (t.hasAttribute('data-refsel')) { state.ref = t.value; drawForm(); }
      else if (t.hasAttribute('data-how')) { state.mode = state.seqMode = t.value; state.result = null; state.error = ''; drawForm(); drawOut(); }
      else if (t.dataset.pick) { if (t.checked) state.picked.add(t.dataset.pick); else state.picked.delete(t.dataset.pick); drawForm(); }
      else if (t.dataset.sc) state.scoring[t.dataset.sc] = CloneBio.numfmt.fromInput(t);
      else if (t.hasAttribute('data-codon')) { state.codon = t.checked; drawForm(); }
      else if (t.hasAttribute('data-table')) state.table = CloneBio.numfmt.fromInput(t);
      else if (t.hasAttribute('data-model')) { state.model = t.value; state.figure = null; drawOut(); }
      else if (t.hasAttribute('data-dots')) { state.dots = t.checked; drawOut(); }
      else if (t.hasAttribute('data-colour')) { state.colour = t.checked; drawOut(); }
    });
    el.addEventListener('input', e => { if (e.target.hasAttribute && e.target.hasAttribute('data-size')) { state.size = CloneBio.numfmt.fromInput(e.target) || 13; const sc = out.scrollTop; drawOut(); out.scrollTop = sc; } });

    // scroll the alignment to a column and flash the block it is in
    function jumpTo(col) {
      const block = out.querySelector('[data-block="' + Math.floor(col / state.per) + '"]');
      if (!block) return;
      block.scrollIntoView({ block: 'center', behavior: 'smooth' });
      block.classList.remove('flash'); void block.offsetWidth; block.classList.add('flash');
    }

    // the sequence the person had open becomes the reference, and reads against it is the default way to align
    function useReference(tabId, mode) {
      if (tabId != null) { state.picked.add('t' + tabId); state.ref = 't' + tabId; }
      if (mode && modes().some(m => m[0] === mode)) { state.mode = mode; if (mode !== 'bam') state.seqMode = mode; } else if (tabId != null) state.mode = state.seqMode = 'reads';
      state.result = null; state.error = '';
      drawForm(); drawOut();
      if (state.mode === 'bam' && !state.bam && options.bam) chooseBam();
    }
    async function chooseBam() {
      if (!options.bam) return;
      const f = await options.bam.choose();
      if (!f) return;
      if (f.error) { state.error = f.error; drawOut(); return; }
      state.bam = f; state.error = '';
      drawForm(); drawOut();
    }
    // sequences from files (FASTA, GenBank, ...) go in the list of sequences, ticked
    function addSequenceFiles(files) {
      let added = 0;
      for (const f of files || []) {
        try {
          const r = CB.formats.parse(f.name, f.bytes);
          for (const d of r.docs) if (d.seq) { const key = 'p' + (nextPaste++); state.pasted.push({ key, name: d.name || f.name, seq: d.seq, molecule: d.molecule === 'protein' ? 'protein' : 'DNA', source: 'imported' }); state.picked.add(key); added++; if (state.mode === 'bam' && !state.ref && d.molecule !== 'protein') state.ref = key; }
        } catch (e) { state.error = f.name + ': ' + e.message; }
      }
      if (!added && !state.error) state.error = 'No sequences were found in that file.';
      return added;
    }
    async function importFasta() {
      // a file from the computer opens as a tab in this bench, like any other, and shows up in the list
      if (options.openFile) { await options.openFile(); drawForm(); drawOut(); return; }
      if (!options.importFiles) return;
      addSequenceFiles(await options.importFiles());
      drawForm(); drawOut();
    }

    // ── dropping files on the tab: a .bam shows its reads, anything else is read as sequences ──
    const hasFiles = e => e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files');
    let over = 0;
    const endDrop = () => { over = 0; el.classList.remove('al-dropping'); document.body.classList.remove('dragging'); };
    // these events are kept from the window-wide handler, which would open the files as new tabs
    el.addEventListener('dragenter', e => { if (!hasFiles(e)) return; e.preventDefault(); e.stopPropagation(); over++; el.classList.add('al-dropping'); });
    el.addEventListener('dragover', e => { if (!hasFiles(e)) return; e.preventDefault(); e.stopPropagation(); e.dataTransfer.dropEffect = 'copy'; });
    el.addEventListener('dragleave', e => { if (!hasFiles(e)) return; e.stopPropagation(); over = Math.max(0, over - 1); if (!over) el.classList.remove('al-dropping'); });
    el.addEventListener('drop', async e => {
      if (!hasFiles(e)) return;
      e.preventDefault(); e.stopPropagation(); endDrop();
      const dropped = Array.from(e.dataTransfer.files || []);
      const host_ = root.cloneBioHost, bams = dropped.filter(f => /\.bam$/i.test(f.name)), seqs = dropped.filter(f => !/\.bam$/i.test(f.name));
      state.error = '';
      if (bams.length) {
        if (!options.bam || !host_ || !host_.bamOpen || !host_.pathForFile) state.error = 'BAM files can be shown in the desktop app.';
        else {
          const r = await host_.bamOpen(host_.pathForFile(bams[0]));
          if (!r || r.error) state.error = (r && r.error) || 'That BAM file could not be read.';
          else { state.bam = r; state.mode = 'bam'; if (bams.length > 1) state.error = 'One BAM file is shown at a time: showing ' + r.name + '.'; }
        }
      }
      if (seqs.length) {
        const read = [];
        for (const f of seqs) { try { read.push({ name: f.name, bytes: new Uint8Array(await f.arrayBuffer()) }); } catch (_) { state.error = f.name + ' could not be read.'; } }
        const had = state.error; state.error = '';
        addSequenceFiles(read);
        state.error = state.error || had;
      }
      if (state.mode === 'bam' && !state.ref) { const first = all().find(s => s.molecule !== 'protein'); if (first) state.ref = first.key; }
      drawForm(); drawOut();
    });
    // wrap the alignment to the width of the window
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(() => { if (state.result && state.mode !== 'bam' && out.clientWidth && el.isConnected) { const per = columnsThatFit(Math.min(18, Math.max(6, ...state.result.names.map(n => n.length)))); if (per !== state.per) { const sc = out.scrollTop; drawOut(); out.scrollTop = sc; } } }) : null;
    if (ro) ro.observe(out);
    if (options.startMode) { state.mode = options.startMode; if (options.startMode !== 'bam') state.seqMode = options.startMode; }
    if (options.referenceTab != null || options.startMode) useReference(options.referenceTab, options.startMode); else { drawForm(); drawOut(); }

    return {
      useReference,
      refresh() { if (!state.busy) drawForm(); },
      destroy() { killBamView(); if (ro) ro.disconnect(); host.textContent = ''; }
    };
  }

  V.createAlignmentTab = createAlignmentTab;
})(self);
