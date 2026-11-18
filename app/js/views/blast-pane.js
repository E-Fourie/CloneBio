// The BLAST tab: search NCBI's public database with the whole sequence or the selected part. Desktop app only.
//
//   const b = CloneBio.views.createBlastPane(container, { getQuery() -> { seq, label, protein }, getEmail() });
//   b.show();  b.destroy();
// Pressing "Send to NCBI" is the only thing that sends anything: the sequence text goes to blast.ncbi.nlm.nih.gov and
// nothing else does.
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = n => CloneBio.numfmt.format(n);

  function createBlastPane(container, options) {
    const Host = root.CloneBioHost;
    const D = CB.defaults;
    const state = { running: false, result: null, error: '', progress: '', prog: D.get('blastProgram'), db: '' };
    let stopProgress = () => {}, token = 0;

    container.textContent = '';
    const el = document.createElement('div');
    el.className = 'bl';
    container.appendChild(el);

    function programs(protein) {
      return protein ? [['blastp', 'blastp (protein against protein)']] :
        [['megablast', 'Megablast (very similar sequences)'], ['blastn', 'blastn (somewhat similar sequences)']];
    }
    function databases(protein, prog) {
      return protein ? [['nr', 'nr (all non-redundant proteins)'], ['swissprot', 'Swiss-Prot (curated)']] :
        [['core_nt', 'Core nucleotide (core_nt)'], ['refseq_select', 'RefSeq Select (refseq_select)']];
    }

    function draw() {
      const q = options.getQuery();
      const protein = !!q.protein;
      if (!Host.blast) { el.innerHTML = '<h2>BLAST</h2><p class="cl-help">Searching NCBI is available in the desktop app.</p>'; return; }
      if (!programs(protein).some(p => p[0] === state.prog)) state.prog = programs(protein)[0][0];
      const dbs = databases(protein);
      if (!dbs.some(d => d[0] === state.db)) { const pref = D.get(protein ? 'blastProteinDb' : 'blastNucleotideDb'); state.db = dbs.some(d => d[0] === pref) ? pref : dbs[0][0]; }
      let h = '<h2>BLAST</h2>' +
        '<p class="cl-help">Compare ' + (q.label ? '<b>' + esc(q.label) + '</b>' : 'this sequence') + ' (' + fmt(q.seq.length) + (protein ? ' amino acids' : ' bases') + ') with NCBI\'s public sequence database. <b>This sends the sequence text over the internet to NCBI (blast.ncbi.nlm.nih.gov), and nothing else.</b> Do not use it for sequences that are confidential or must not leave your computer.</p>' +
        '<div class="cl-grid"><label>Program<select class="wb-select" data-f="prog">' + programs(protein).map(p => '<option value="' + p[0] + '"' + (state.prog === p[0] ? ' selected' : '') + '>' + p[1] + '</option>').join('') + '</select></label>' +
        '<label>Database<select class="wb-select" data-f="db">' + dbs.map(d => '<option value="' + d[0] + '"' + (state.db === d[0] ? ' selected' : '') + '>' + d[1] + '</option>').join('') + '</select></label></div>' +
        '<div class="cl-actions">' + (state.running ? '<button type="button" data-bl="cancel">Cancel</button>' : '<button type="button" class="primary" data-bl="run"' + (q.seq.length < 7 ? ' disabled' : '') + '>Send to NCBI and search</button>') + '</div>';
      if (state.running) h += '<p class="bl-progress" aria-live="polite">' + esc(state.progress) + '</p>';
      if (state.error) h += '<p class="bl-error">' + esc(state.error) + '</p>';
      if (state.result) h += resultHtml(state.result);
      el.innerHTML = h;
    }

    function resultHtml(r) {
      if (r.none || !r.hits.length) return '<h3>Results</h3><p class="cl-none">NCBI found no similar sequences. Search ID ' + esc(r.rid) + '.</p>';
      const qlen = r.queryLength || r.query.seq.length;
      let h = '<h3>Results</h3><p class="cl-help">' + r.hits.length + ' sequences. Search ID ' + esc(r.rid) + ' (look it up at ncbi.nlm.nih.gov/blast for NCBI\'s own pages). Check hits yourself before relying on them.</p>' +
        '<table class="wb-table bl-table"><thead><tr><th>Match</th><th>Organism</th><th>Cover</th><th>Identity</th><th>E value</th><th>Score</th><th>Accession</th></tr></thead><tbody>';
      r.hits.forEach((x, i) => {
        const s = x.hsps[0] || {}, cover = s.queryFrom ? Math.round(((s.queryTo - s.queryFrom + 1) / qlen) * 100) : 0, ident = s.length ? Math.round((s.identity / s.length) * 1000) / 10 : 0;
        h += '<tr class="bl-hit" data-hit="' + i + '"><td>' + esc(x.title) + '</td><td>' + esc(x.organism) + '</td><td>' + cover + '%</td><td>' + ident + '%</td><td>' + (s.evalue != null ? CloneBio.numfmt.num(s.evalue).toExponential(1) : '') + '</td><td>' + (s.bits != null ? Math.round(s.bits) : '') + '</td><td class="mono">' + esc(x.accession) + '</td></tr>' +
          '<tr class="bl-aln" data-aln="' + i + '" hidden><td colspan="7">' + x.hsps.slice(0, 3).map(alnHtml).join('') + '</td></tr>';
      });
      return h + '</tbody></table>';
    }
    function alnHtml(s) {
      if (!s.qseq) return '';
      let out = '<div class="bl-alnhead">Query ' + s.queryFrom + '–' + s.queryTo + ' · match ' + s.hitFrom + '–' + s.hitTo + (s.strand === '-' ? ' · opposite strand' : '') + ' · ' + s.identity + '/' + s.length + ' identical' + (s.gaps ? ', ' + s.gaps + ' gaps' : '') + '</div><pre class="bl-pre">';
      for (let i = 0; i < s.qseq.length; i += 60) out += 'Query  ' + esc(s.qseq.slice(i, i + 60)) + '\n       ' + esc(s.midline.slice(i, i + 60)) + '\nMatch  ' + esc(s.hseq.slice(i, i + 60)) + '\n\n';
      return out + '</pre>';
    }

    async function run() {
      const q = options.getQuery(), mine = ++token;
      state.running = true; state.error = ''; state.result = null; state.progress = 'Sending to NCBI…';
      draw();
      let r;
      try { r = await Host.blast.run({ seq: q.seq, program: q.protein ? 'blastp' : state.prog === 'megablast' ? 'blastn' : state.prog, megablast: state.prog === 'megablast', database: state.db, email: options.getEmail ? options.getEmail() : '' }); }
      catch (e) { r = { error: 'The search could not be run: ' + (e && e.message ? e.message : 'unknown error') }; }
      if (mine !== token) return;
      state.running = false;
      if (r.error) state.error = r.error; else { state.result = r; state.result.query = { seq: q.seq }; }
      draw();
    }

    el.addEventListener('click', e => {
      const b = e.target.closest('[data-bl]'), hit = e.target.closest('.bl-hit');
      if (b && b.dataset.bl === 'run') run();
      else if (b && b.dataset.bl === 'cancel') { token++; Host.blast.cancel(); state.running = false; state.error = 'Cancelled.'; draw(); }
      else if (hit) { const row = el.querySelector('[data-aln="' + hit.dataset.hit + '"]'); if (row) row.hidden = !row.hidden; }
    });
    el.addEventListener('change', e => { const f = e.target.dataset.f; if (f) state[f] = e.target.value; });
    if (Host.blast) stopProgress = Host.blast.onProgress(p => {
      if (!state.running) return;
      state.progress = p.stage === 'sending' ? 'Sending to NCBI…' : p.stage === 'reading' ? 'Reading the results…' : 'Searching at NCBI (search ' + esc(p.rid || '') + ', ' + (p.seconds || 0) + ' s). This usually takes from a few seconds to a few minutes.';
      const pr = el.querySelector('.bl-progress'); if (pr) pr.textContent = state.progress;
    });
    draw();

    return { show() { if (!state.running) draw(); }, destroy() { token++; stopProgress(); container.textContent = ''; } };
  }

  V.createBlastPane = createBlastPane;
})(self);
