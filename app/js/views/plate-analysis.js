// Analysis sections of the Plate tool (Wave 3 slice D): qPCR analysis (efficiency, reference genes, relative expression, melt peaks), fits (growth, enzyme
// kinetics, dose-response) and charts that show every point. All maths is in core/qpcr.js, core/modelfits.js and core/charts.js; this file only reads the
// fields, calls them and writes the results as text, a table and a figure that can be saved as SVG or PDF.
//
//   const a = CloneBio.views.createPlateAnalysis({ state: () => S, redraw(), saveText(name, text, ext), saveBytes(name, bytes, ext), replicateGroups() -> [{ name, values }], standards() -> [{ x, y }] });
//   a.qpcrHtml()   a.fitsHtml()   a.chartButtonsHtml()   a.click(act, button) -> true when handled   a.input(event) -> true when handled
// Numbers typed here are read with CloneBio.numfmt, so a decimal comma works; nothing is stored.
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const N = CB.numfmt;
  const sig = (v, d) => (v === null || v === undefined || !Number.isFinite(v) ? '–' : N.format(Number(v.toPrecision(d || 4)), { maximumFractionDigits: 8 }));
  const csvq = v => '"' + String(v === null || v === undefined ? '' : v).replace(/"/g, '""').replace(/^([=+\-@])/, "'$1") + '"';
  const enc = t => new TextEncoder().encode(t);
  const FITS = [['growth-logistic', 'Growth curve: logistic'], ['growth-gompertz', 'Growth curve: Gompertz'], ['mm', 'Enzyme kinetics: Michaelis-Menten'], ['ec50', 'Dose-response: four-parameter, EC50'], ['ic50', 'Dose-response: four-parameter, IC50']];
  const COLS = { 'growth-logistic': ['time', 'OD'], 'growth-gompertz': ['time', 'OD'], mm: ['substrate', 'rate'], ec50: ['dose', 'response'], ic50: ['dose', 'response'] };

  function createPlateAnalysis(ctx) {
    const qa = { refs: {}, cal: '', eff: {}, slopeText: '', curveText: '', curveTarget: '', curveResult: null, stability: null, result: null, melt: null, meltError: '', expectedTm: '', error: '' };
    const fit = { kind: 'growth-logistic', text: '', enzyme: '', window: '5', result: null, error: '' };
    let dot = null;

    const targetsOf = () => { const S = ctx.state(); return S.qpcr ? [...new Set(S.qpcr.rows.map(r => r.target).filter(Boolean))] : []; };
    const samplesOf = () => { const S = ctx.state(); return S.qpcr ? [...new Set(S.qpcr.rows.map(r => r.sample))] : []; };
    const effOf = () => { const o = {}; for (const t of targetsOf()) { const v = N.num(qa.eff[t]); if (Number.isFinite(v)) o[t] = v; } return o; };
    const figure = (scene, label) => '<div class="pl-fig" role="img" aria-label="' + esc(label || scene.description) + '">' + CB.scene.toSvg(scene).replace(/^<\?xml[^>]*>\s*/, '') + '</div>';
    const saveFig = (scene, name, ext) => ctx.saveBytes(name, ext === 'svg' ? enc(CB.scene.toSvg(scene)) : CB.scene.toPdf([scene]), ext);

    /* ---------------- qPCR ---------------- */
    function qpcrHtml() {
      const S = ctx.state(), targets = targetsOf(), samples = samplesOf();
      if (!S.qpcr) return '';
      let h = '<h3>qPCR analysis</h3>';
      if (!targets.length) return h + '<p class="cl-note">This file has no target names, so genes cannot be told apart and no analysis is offered.</p>';
      h += '<p class="cl-help">Relative expression uses the efficiency of each gene: ratio = E<sup>(Cq of the calibrator − Cq of the sample)</sup> for the target over the same for the reference gene or genes (Pfaffl 2001; with E = 2 this is 2<sup>−ΔΔCq</sup>). A gene without an efficiency is taken as 2 and the result says so. Wells with no Cq are never given a number.</p>';
      h += '<table class="wb-table" aria-label="Genes, efficiencies and references"><thead><tr><th scope="col">Gene</th><th scope="col">Efficiency (2 is a doubling per cycle)</th><th scope="col">Reference gene</th></tr></thead><tbody>' + targets.map(t =>
        '<tr><th scope="row">' + esc(t) + '</th><td><input class="wb-search" inputmode="decimal" data-q="eff" data-g="' + esc(t) + '" value="' + esc(qa.eff[t] || '') + '" placeholder="2 (assumed)" aria-label="Efficiency of ' + esc(t) + '"></td><td><label class="wb-check"><input type="checkbox" data-q="ref" data-g="' + esc(t) + '"' + (qa.refs[t] ? ' checked' : '') + '> use as reference</label></td></tr>').join('') + '</tbody></table>';
      h += '<div class="cl-grid"><label>Calibrator sample<select class="wb-select" data-q="cal" aria-label="Calibrator sample"><option value="">choose…</option>' + samples.map(s => '<option value="' + esc(s) + '"' + (qa.cal === s ? ' selected' : '') + '>' + esc(s || '(no name)') + '</option>').join('') + '</select></label></div>';
      h += '<div class="cl-actions"><button type="button" class="primary" data-qa="run">Calculate relative expression</button><button type="button" data-qa="stability">Rank the reference genes by stability</button><button type="button" data-qa="csv"' + (qa.result && qa.result.rows ? '' : ' disabled') + '>Save the ratios as CSV</button></div>';
      if (qa.error) h += '<p class="bl-error" role="alert">' + esc(qa.error) + '</p>';
      if (qa.result && qa.result.rows) h += '<table class="wb-table" aria-label="Relative expression"><thead><tr><th scope="col">Sample</th><th scope="col">Target</th><th scope="col">Ratio</th><th scope="col">log2</th><th scope="col">± 1 SD (log space)</th><th scope="col">Note</th></tr></thead><tbody>' + qa.result.rows.map(r => '<tr><td>' + esc(r.sample) + '</td><td>' + esc(r.target) + '</td><td>' + sig(r.ratio) + '</td><td>' + sig(r.log2Ratio) + '</td><td>' + (r.range ? sig(r.range.lo) + ' to ' + sig(r.range.hi) : '–') + '</td><td>' + esc(r.reason || '') + '</td></tr>').join('') + '</tbody></table><p class="cl-note">' + qa.result.notes.map(esc).join(' ') + '</p>';
      if (qa.stability) h += qa.stability.error ? '<p class="bl-error" role="alert">' + esc(qa.stability.error) + '</p>' : '<table class="wb-table" aria-label="Reference gene stability"><thead><tr><th scope="col">Rank</th><th scope="col">Gene</th><th scope="col">M (smaller is more stable)</th></tr></thead><tbody>' + qa.stability.ranking.map((r, i) => '<tr><td>' + (i + 1) + '</td><td>' + esc(r.gene) + '</td><td>' + sig(r.m) + (r.note ? ' <small>(' + esc(r.note) + ')</small>' : '') + '</td></tr>').join('') + '</tbody></table><p class="cl-note">' + qa.stability.notes.map(esc).join(' ') + (qa.stability.dropped.length ? ' Left out for a missing Cq: ' + esc(qa.stability.dropped.map(d => d.sample).join(', ')) + '.' : '') + '</p>';
      // efficiency from a standard curve
      h += '<h4>Efficiency from a dilution series</h4><p class="cl-help">One pair per line: the quantity (or dilution factor as a quantity) and its Cq. The slope of Cq against log10(quantity) gives E = 10<sup>−1/slope</sup>. Leave the Cq empty for an undetermined well.</p>' +
        '<div class="cl-grid"><label>Quantity and Cq<textarea class="wb-search" rows="5" data-q="curve" aria-label="Quantity and Cq, one pair per line" placeholder="1000000 15.1&#10;100000 18.4&#10;10000 21.8">' + esc(qa.curveText) + '</textarea></label>' +
        '<label>For gene<select class="wb-select" data-q="curveTarget" aria-label="Gene the efficiency belongs to"><option value="">choose…</option>' + targets.map(t => '<option value="' + esc(t) + '"' + (qa.curveTarget === t ? ' selected' : '') + '>' + esc(t) + '</option>').join('') + '</select></label></div>' +
        '<div class="cl-actions"><button type="button" data-qa="curve">Fit the dilution series</button><button type="button" data-qa="use-eff"' + (qa.curveResult && qa.curveResult.efficiency ? '' : ' disabled') + '>Use this efficiency for the gene</button></div>';
      if (qa.curveResult) { const c = qa.curveResult; h += c.error ? '<p class="bl-error" role="alert">' + esc(c.error) + '</p>' : '<p class="cl-note" role="status">Slope ' + sig(c.slope) + ', R² ' + sig(c.r2, 5) + ' from ' + c.n + ' points. Efficiency <b>' + sig(c.efficiency, 4) + '</b> (' + sig(c.percent, 4) + ' percent)' + (c.interval ? ', interval ' + sig(c.interval.lo) + ' to ' + sig(c.interval.hi) + ' (' + Math.round(c.interval.level * 100) + '%)' : '') + '. ' + esc(c.warnings.join(' ')) + (c.leftOut.length ? ' ' + c.leftOut.length + ' line(s) left out.' : '') + '</p>'; }
      // melt
      h += '<h4>Melt curve</h4><p class="cl-help">Open the text export of a melt run (a well, a temperature and a signal column). Peaks are found in −dF/dT; the settings (smoothing, the smallest peak that counts, the width of the expected-Tm window) are <b>UNVERIFIED</b> choices and are shown with the result.</p>' +
        '<div class="cl-actions"><button type="button" data-qa="melt-open">Open a melt file…</button><input type="file" data-q="meltfile" accept=".csv,.txt,.tsv,.text" hidden aria-label="Melt data file"><label>Expected Tm (°C), optional<input class="wb-search" inputmode="decimal" data-q="expectedTm" value="' + esc(qa.expectedTm) + '" aria-label="Expected melting temperature"></label></div>';
      if (qa.meltError) h += '<p class="bl-error" role="alert">' + esc(qa.meltError) + '</p>';
      if (qa.melt) h += meltTable();
      return h;
    }
    function meltTable() {
      const exp = N.num(qa.expectedTm), rows = Object.keys(qa.melt.wells).map(w => ({ w, r: Q().callPeaks(qa.melt.wells[w], { kind: qa.melt.kind, expectedTm: Number.isFinite(exp) ? exp : undefined }) }));
      return '<table class="wb-table" aria-label="Melt peaks by well"><thead><tr><th scope="col">Well</th><th scope="col">Call</th><th scope="col">Melting peaks (°C, relative height)</th><th scope="col">Expected melting temperature</th></tr></thead><tbody>' + rows.map(x => '<tr><td>' + esc(x.w) + '</td><td>' + esc(x.r.error ? x.r.error : x.r.call) + '</td><td>' + (x.r.peaks || []).map(p => sig(p.tm, 4) + ' (' + sig(p.relHeight, 2) + ')').join(', ') + '</td><td>' + (x.r.matchesExpected === null || x.r.matchesExpected === undefined ? '–' : x.r.matchesExpected ? 'match' : 'no match') + '</td></tr>').join('') + '</tbody></table><p class="cl-note">The signal in this file is ' + esc(qa.melt.kind) + ' (column "' + esc(qa.melt.columns.signal) + '"). Settings: smoothing ' + Q().DEFAULTS.smoothingPoints.value + ' points, smallest peak ' + (100 * Q().DEFAULTS.minRelHeight.value) + ' percent of the tallest, Tm window ±' + Q().DEFAULTS.tmTolerance.value + ' °C, all UNVERIFIED. One peak does not prove the product is the right one.</p>';
    }
    const Q = () => CB.qpcr;

    function qaRun() {
      const S = ctx.state(); qa.error = ''; qa.result = null;
      const targets = targetsOf(), refs = targets.filter(t => qa.refs[t]);
      const r = Q().relativeQuant(CB.plate.qpcrGroups(S.qpcr.rows), { targets: targets.filter(t => !qa.refs[t]), references: refs, calibrator: qa.cal === '' && !samplesOf().includes('') ? undefined : qa.cal, efficiencies: effOf() });
      if (r.error) qa.error = r.error; else qa.result = r;
    }
    function parsePairs(text, allowEmptySecond) {
      const out = [], bad = [];
      String(text).split(/\r?\n/).forEach((line, i) => {
        const t = line.trim(); if (!t || t.startsWith('#')) return;
        const parts = t.indexOf('\t') >= 0 ? t.split('\t') : t.indexOf(';') >= 0 ? t.split(';') : /\s/.test(t) ? t.split(/\s+/) : t.split(',');
        const a = N.num(parts[0]), bRaw = (parts[1] || '').trim(), b = bRaw === '' && allowEmptySecond ? null : N.num(bRaw);
        if (!Number.isFinite(a) || (b !== null && !Number.isFinite(b))) { if (out.length === 0 && bad.length === 0 && i === 0) return; bad.push(i + 1); } else out.push([a, b]);
      });
      return { pairs: out, bad };
    }
    function curveRun() {
      const p = parsePairs(qa.curveText, true);
      if (p.bad.length) { qa.curveResult = { error: 'Line ' + p.bad.slice(0, 5).join(', ') + ' is not two numbers. Nothing was guessed.' }; return; }
      qa.curveResult = Q().standardCurve(p.pairs.map(x => ({ quantity: x[0], cq: x[1] })));
    }

    /* ---------------- fits ---------------- */
    function fitsHtml() {
      const cols = COLS[fit.kind];
      let h = '<h3>Fits and charts</h3><p class="cl-help">Growth curves, enzyme kinetics and dose-response curves, fitted by least squares with approximate intervals. Paste two columns (' + esc(cols[0]) + ' and ' + esc(cols[1]) + '; a header line is skipped), or use the standards of the plate map for a dose-response. Every point is drawn in the figure.</p>';
      h += '<div class="cl-grid"><label>Analysis<select class="wb-select" data-fit="kind" aria-label="Kind of fit">' + FITS.map(f => '<option value="' + f[0] + '"' + (fit.kind === f[0] ? ' selected' : '') + '>' + f[1] + '</option>').join('') + '</select></label>' +
        '<label>Two columns<textarea class="wb-search" rows="6" data-fit="text" aria-label="Two columns of numbers for the fit">' + esc(fit.text) + '</textarea></label>' +
        (fit.kind === 'mm' ? '<label>Enzyme concentration (same unit as the rate), optional<input class="wb-search" inputmode="decimal" data-fit="enzyme" value="' + esc(fit.enzyme) + '" aria-label="Enzyme concentration"></label>' : '') +
        (fit.kind.startsWith('growth') ? '<label>Window for the model-free rate (points)<input class="wb-search" inputmode="numeric" data-fit="window" value="' + esc(fit.window) + '" aria-label="Window in points for the model-free growth rate"></label>' : '') + '</div>';
      h += '<div class="cl-actions"><button type="button" class="primary" data-fa="run">Fit</button>' + (fit.kind === 'ec50' || fit.kind === 'ic50' ? '<button type="button" data-fa="use-standards">Use the standards of the plate map</button>' : '') +
        '<button type="button" data-fa="svg"' + (fit.result && fit.result.scene ? '' : ' disabled') + '>Save figure (.svg)</button><button type="button" data-fa="pdf"' + (fit.result && fit.result.scene ? '' : ' disabled') + '>Save figure (.pdf)</button><button type="button" data-fa="csv"' + (fit.result && fit.result.csv ? '' : ' disabled') + '>Save results as CSV</button></div>';
      if (fit.error) h += '<p class="bl-error" role="alert">' + esc(fit.error) + '</p>';
      if (fit.result) h += '<div class="cl-product" role="status"><div class="cl-ptitle"><b>' + esc(fit.result.title) + '</b></div>' + fit.result.lines.map(l => '<p class="cl-note">' + esc(l) + '</p>').join('') + '</div>' + (fit.result.scene ? figure(fit.result.scene) : '');
      return h;
    }
    function fitRun() {
      fit.error = ''; fit.result = null;
      const p = parsePairs(fit.text, false), MF = CB.modelfits, CH = CB.figures;
      if (p.bad.length) { fit.error = 'Line ' + p.bad.slice(0, 5).join(', ') + ' is not two numbers. Nothing was guessed.'; return; }
      const pts = p.pairs.map(x => ({ x: x[0], y: x[1] })), k = fit.kind;
      let r, lines = [], title, scene = null, csv = null;
      if (k.startsWith('growth')) {
        const model = k === 'growth-logistic' ? 'logistic' : 'gompertz';
        r = MF.fitGrowth(pts.map(q => ({ t: q.x, od: q.y })), { model });
        const ms = MF.maxSlope(pts.map(q => ({ t: q.x, od: q.y })), { window: N.int(fit.window) || 5 });
        if (r.error) { fit.error = r.error; return; }
        const iv = r.intervals, di = r.doublingInterval;
        title = 'Growth curve, ' + model + ' form: ' + r.form;
        lines = ['Maximum specific growth rate mu = ' + sig(r.params.mu) + ' per time unit' + (iv ? ' (95% interval ' + sig(iv.mu.lo) + ' to ' + sig(iv.mu.hi) + ')' : '') + '.', 'Doubling time = ln 2 / mu = ' + sig(r.doublingTime) + (di ? ' (95% interval ' + sig(di.lo) + ' to ' + sig(di.hi) + ')' : '') + ' time units.', 'Lag = ' + sig(r.params.lambda) + (iv ? ' (' + sig(iv.lambda.lo) + ' to ' + sig(iv.lambda.hi) + ')' : '') + '; plateau OD = ' + sig(r.plateauOd) + '; R² of ln(OD) = ' + sig(r.r2, 5) + ' from ' + r.n + ' points.']
          .concat(ms.error ? [] : ['Model-free: the steepest ' + ms.window + '-point stretch of ln(OD) gives mu = ' + sig(ms.mu) + ' and a doubling time of ' + sig(ms.doublingTime) + ' (from ' + sig(ms.from) + ' to ' + sig(ms.to) + ').']).concat(r.notes, r.leftOut.length ? [r.leftOut.length + ' reading(s) left out: ' + r.leftOut.map(l => l.why).join('; ') + '.'] : []);
        scene = CH.curveScene({ title: 'Growth curve', xLabel: 'Time', yLabel: 'OD', points: pts, curve: t => MF.growthCurve(r, t), notes: ['mu = ' + sig(r.params.mu) + ', doubling time = ' + sig(r.doublingTime) + ' (logistic/Gompertz form of Zwietering et al. 1990)'] });
        csv = [['parameter', 'value', 'lo95', 'hi95']].concat([['mu', r.params.mu, iv && iv.mu.lo, iv && iv.mu.hi], ['lag', r.params.lambda, iv && iv.lambda.lo, iv && iv.lambda.hi], ['A', r.params.A, iv && iv.A.lo, iv && iv.A.hi], ['doubling_time', r.doublingTime, di && di.lo, di && di.hi]]);
      } else if (k === 'mm') {
        const enz = N.num(fit.enzyme);
        r = MF.fitMichaelisMenten(pts.map(q => ({ s: q.x, v: q.y })), { enzymeConc: Number.isFinite(enz) ? enz : undefined });
        if (r.error) { fit.error = r.error; return; }
        const iv = r.intervals;
        title = 'Michaelis-Menten: ' + r.form;
        lines = ['Vmax = ' + sig(r.params.Vmax) + (iv ? ' (95% interval ' + sig(iv.Vmax.lo) + ' to ' + sig(iv.Vmax.hi) + ')' : '') + '.', 'Km = ' + sig(r.params.Km) + (iv ? ' (95% interval ' + sig(iv.Km.lo) + ' to ' + sig(iv.Km.hi) + ')' : '') + '.'].concat(r.kcat !== null ? ['kcat = Vmax / enzyme = ' + sig(r.kcat) + '; kcat / Km = ' + sig(r.kcatOverKm) + '.'] : [], r.warnings);
        scene = CH.curveScene({ title: 'Enzyme kinetics', xLabel: 'Substrate', yLabel: 'Rate', points: pts, curve: s => MF.michaelisMenten(r, s), notes: ['Vmax = ' + sig(r.params.Vmax) + ', Km = ' + sig(r.params.Km)] });
        csv = [['parameter', 'value', 'lo95', 'hi95'], ['Vmax', r.params.Vmax, iv && iv.Vmax.lo, iv && iv.Vmax.hi], ['Km', r.params.Km, iv && iv.Km.lo, iv && iv.Km.hi]];
      } else {
        const kind = k === 'ic50' ? 'IC50' : 'EC50';
        r = MF.fitDoseResponse(pts.map(q => ({ dose: q.x, response: q.y })), { kind });
        if (r.error) { fit.error = r.error; return; }
        title = 'Dose-response, four-parameter form: ' + r.fit.form;
        lines = [kind + ' = ' + sig(r.ec50) + (r.interval ? ' (95% interval ' + sig(r.interval.lo) + ' to ' + sig(r.interval.hi) + ')' : '') + '. ' + r.definition, 'Slope (Hill) = ' + sig(r.hill) + '; response at zero dose ' + sig(r.atZero) + ', at infinite dose ' + sig(r.atInfinity) + '; R² = ' + sig(r.r2, 5) + ' from ' + r.n + ' points (the curve is ' + r.direction + ').'].concat(r.warnings, r.leftOut && r.leftOut.length ? [r.leftOut.length + ' point(s) left out: ' + r.leftOut.map(l => l.why).join('; ') + '.'] : []);
        scene = CH.curveScene({ title: 'Dose-response', xLabel: 'Dose', yLabel: 'Response', points: pts, curve: x => CB.curves.predict(r.fit, x), logX: true, notes: [kind + ' = ' + sig(r.ec50) + (r.interval ? ' (95% interval ' + sig(r.interval.lo) + ' to ' + sig(r.interval.hi) + ')' : '')] });
        csv = [['quantity', 'value', 'lo95', 'hi95'], [kind, r.ec50, r.interval && r.interval.lo, r.interval && r.interval.hi], ['hill_slope', r.hill], ['response_at_zero', r.atZero], ['response_at_infinity', r.atInfinity]];
      }
      fit.result = { title, lines, scene, csv: csv.map(row => row.map(csvq).join(',')).join('\n') + '\n' };
    }

    /* ---------------- charts of replicate groups ---------------- */
    function chartButtonsHtml() {
      const gs = ctx.replicateGroups();
      if (!gs.length) return '';
      let h = '<div class="cl-actions"><button type="button" data-da="show">Dot plot of these groups</button>' + (dot ? '<button type="button" data-da="svg">Save dot plot (.svg)</button><button type="button" data-da="pdf">Save dot plot (.pdf)</button>' : '') + '</div>';
      if (dot) h += figure(dot) + '<p class="cl-note">Every well is a dot. ' + (ctx.interval() === 'ci' ? 'The bar is the 95% confidence interval of the mean (Student t); a group of one has none.' : 'No interval is drawn for technical replicates: they describe the measurement, not the experiment.') + '</p>';
      return h;
    }
    function dotMake() { dot = CB.figures.dotPlotScene({ title: 'Replicate groups', yLabel: 'Signal', groups: ctx.replicateGroups(), interval: ctx.interval(), level: 0.95 }); }

    function click(act, b) {
      const S = ctx.state();
      if (b.dataset.qa) {
        const a = b.dataset.qa;
        if (a === 'run') qaRun();
        else if (a === 'stability') { qa.stability = Q().geNorm(CB.plate.qpcrGroups(S.qpcr.rows), { genes: targetsOf(), efficiencies: effOf() }); }
        else if (a === 'csv' && qa.result && qa.result.rows) ctx.saveText('qpcr-relative-expression', [['sample', 'target', 'ratio', 'log2_ratio', 'low_1sd', 'high_1sd', 'note'].map(csvq).join(',')].concat(qa.result.rows.map(r => [r.sample, r.target, r.ratio, r.log2Ratio, r.range && r.range.lo, r.range && r.range.hi, r.reason].map(csvq).join(','))).join('\n') + '\n', 'csv');
        else if (a === 'curve') curveRun();
        else if (a === 'use-eff' && qa.curveResult && qa.curveResult.efficiency && qa.curveTarget) qa.eff[qa.curveTarget] = String(Math.round(qa.curveResult.efficiency * 1e5) / 1e5);
        else if (a === 'melt-open') { const f = document.querySelector('[data-q=meltfile]'); if (f) f.click(); return true; }
        ctx.redraw(); return true;
      }
      if (b.dataset.fa) {
        const a = b.dataset.fa;
        if (a === 'run') fitRun();
        else if (a === 'use-standards') { fit.text = ctx.standards().map(p => p.x + '\t' + p.y).join('\n'); fit.error = fit.text ? '' : 'Set standard wells with a concentration in the plate map first.'; }
        else if (a === 'svg' && fit.result && fit.result.scene) { saveFig(fit.result.scene, 'fit-figure', 'svg'); return true; }
        else if (a === 'pdf' && fit.result && fit.result.scene) { saveFig(fit.result.scene, 'fit-figure', 'pdf'); return true; }
        else if (a === 'csv' && fit.result && fit.result.csv) { ctx.saveText('fit-results', fit.result.csv, 'csv'); return true; }
        ctx.redraw(); return true;
      }
      if (b.dataset.da) {
        const a = b.dataset.da;
        if (a === 'show') { dotMake(); ctx.redraw(); } else if (dot) saveFig(dot, 'replicate-dot-plot', a);
        return true;
      }
      return false;
    }
    function input(e) {
      const t = e.target;
      if (t.dataset.q) {
        const k = t.dataset.q;
        if (k === 'eff') qa.eff[t.dataset.g] = t.value; else if (k === 'ref') { qa.refs[t.dataset.g] = t.checked; qa.result = null; } else if (k === 'cal') qa.cal = t.value; else if (k === 'curve') qa.curveText = t.value; else if (k === 'curveTarget') qa.curveTarget = t.value; else if (k === 'expectedTm') { qa.expectedTm = t.value; if (e.type === 'change') ctx.redraw(); }
        else if (k === 'meltfile') {
          const file = t.files && t.files[0]; if (!file) return true;
          const rd = new FileReader();
          rd.onload = () => { qa.meltError = ''; qa.melt = null; try { qa.melt = Q().parseMeltText(String(rd.result)); } catch (er) { qa.meltError = file.name + ': ' + er.message; } ctx.redraw(); };
          rd.onerror = () => { qa.meltError = file.name + ' could not be read.'; ctx.redraw(); };
          rd.readAsText(file); t.value = '';
        }
        return true;
      }
      if (t.dataset.fit) {
        const k = t.dataset.fit;
        if (k === 'kind') { fit.kind = t.value; fit.result = null; fit.error = ''; ctx.redraw(); } else fit[k] = t.value;
        return true;
      }
      return false;
    }
    return { qpcrHtml, fitsHtml, chartButtonsHtml, click, input };
  }
  V.createPlateAnalysis = createPlateAnalysis;
})(self);
