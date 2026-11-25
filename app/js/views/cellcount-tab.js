// The Cell Counter: count cells, nuclei or protoplasts in pictures. Open or drop one picture or many; pick what is in them; press Count (changing a
// setting never counts by itself, it only marks the count as out of date), and a click on the picture adds a missed cell or removes a wrong one. Draw a
// counting area to count one square of a counting chamber, then turn the count into cells per mL. Several pictures are counted one after another
// (Count all) and the mean of their counts, with its spread, can be the count used for cells per mL; all are exported as one table. Everything runs on this computer.
// The counting itself is core/cellcount.js, run in a worker (core/cellcount-worker.js) so the page stays smooth.
//
//   const t = CloneBio.views.createCellCounter(host, { saveImage(name, bytes) -> Promise, saveCsv(name, bytes) -> Promise });
//   t.loadFiles([File]);  t.hasImage();  t.refresh();  t.destroy();
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = n => CloneBio.numfmt.format(n);

  // What is being counted sets the way the picture is read and the starting values of the sliders.
  const PRESETS = [
    { id: 'round', label: 'Round cells on bright field (counting chamber)', mode: 'round', bg: 0, smooth: 0, minD: 2, maxD: 0, split: 0, size: 0, shape: 'normal', hint: 'Unstained round cells photographed down a microscope. Their centres are found by their round edge, so cells that touch are still counted one by one, and grid lines, uneven light and debris are ignored. The cell size is worked out from the picture unless you set it.' },
    { id: 'nuclei', label: 'Nuclei, fluorescence (DAPI, Hoechst)', family: 'fluor', channel: 'blue', bg: 50, smooth: 1, minD: 6, maxD: 0, split: 8, shape: 'loose', hint: 'Bright nuclei on a dark field. Pick the colour channel they show in.' },
    { id: 'fda', label: 'Live protoplasts or cells, FDA (green on dark)', family: 'fluor', channel: 'green', bg: 80, smooth: 1, minD: 12, maxD: 0, split: 10, shape: 'normal', hint: 'Cells that took up fluorescein diacetate glow green on a dark field. Only live cells are counted.' },
    { id: 'livedead', label: 'Live and dead, FDA + propidium iodide', family: 'livedead', bg: 80, smooth: 1, minD: 12, maxD: 0, split: 10, shape: 'normal', hint: 'Green cells are live and red ones are dead, counted from the green and red parts of one picture. Click adds a live cell, Shift-click a dead one.' },
    { id: 'green', label: 'Green protoplasts on bright field', mode: 'green', bg: 80, smooth: 1, minD: 14, maxD: 0, split: 10, shape: 'normal', hint: 'Green cells on a bright field, like a counting chamber under the microscope. Grey debris and grid lines are ignored.' },
    { id: 'clear', label: 'Clear protoplasts on bright field (by their edge)', mode: 'clear', bg: 40, smooth: 1, minD: 14, maxD: 0, split: 10, shape: 'normal', hint: 'Colourless cells, found by their dark edge and bright halo. Draw a counting area to leave out the grid lines.' },
    { id: 'dark', label: 'Dark or stained cells on bright field (trypan blue, stain)', mode: 'dark', bg: 50, smooth: 1, minD: 8, maxD: 0, split: 8, shape: 'loose', hint: 'Dark cells on a bright field. On a counting chamber, draw a counting area inside a square so the grid lines are not counted.' },
    { id: 'bright', label: 'Bright spots on a dark field (any colour)', family: 'fluor', channel: 'gray', bg: 50, smooth: 1, minD: 6, maxD: 0, split: 8, shape: 'loose', hint: 'Anything bright on a dark field, read from all colours together.' }
  ];
  // Counting chambers: one list, in core/cellstats.js (side, depth and the boundary rule of each)
  const CHAMBERS = CB.cellstats.chambers;


  const TEMPLATE = `
<div class="cc">
  <aside class="cc-side">
    <section class="cc-sec cc-result">
      <h3>Count</h3>
      <div class="cc-big" aria-live="polite">–</div>
      <div class="cc-sub"></div>
      <div class="cc-row"><button type="button" class="primary cc-count" data-a="count" disabled title="Count the cells in this picture with the settings below">Count</button><button type="button" class="cc-countall" data-a="all" hidden title="Count every picture, one after another">Count all</button></div>
      <div class="cc-conc" aria-live="polite"></div>
      <div class="cc-row"><button type="button" data-a="area">Draw counting area</button><button type="button" data-a="clear-area" hidden>Use the whole picture</button></div>
      <div class="cc-row"><button type="button" data-a="undo" disabled>Undo edit</button><button type="button" data-a="reset" disabled>Reset edits</button></div>
    </section>
    <section class="cc-sec cc-summary" hidden>
      <h3>Several pictures</h3>
      <div class="cc-sumbody" aria-live="polite"></div>
      <label class="cc-field">Cells per mL is worked out from<select class="wb-select" data-k="basis" aria-label="Basis of the concentration"><option value="mean">The mean of the counted pictures</option><option value="single">This picture only</option></select></label>
    </section>
    <section class="cc-sec">
      <h3>What are you counting?</h3>
      <select class="wb-select" data-k="preset" aria-label="What are you counting?"></select>
      <label class="cc-field cc-chan" hidden>Colour channel<select class="wb-select" data-k="channel"><option value="blue">Blue</option><option value="green">Green</option><option value="red">Red</option><option value="gray">All colours</option></select></label>
      <p class="cc-hint cc-preset-hint"></p>
      <label class="wb-check cc-own" hidden title="Otherwise this picture follows the settings shared by all pictures"><input type="checkbox" data-own> These settings for this picture only</label>
    </section>
    <section class="cc-sec cc-levels">
      <h3>Brightness <span class="cc-lvbtns"><button type="button" data-a="lv-auto" title="Stretch the picture from its darkest to its brightest parts">Auto</button><button type="button" data-a="lv-reset">Reset</button></span></h3>
      <canvas class="cc-hist" width="300" height="48" aria-label="How many pixels there are at each brightness"></canvas>
      <label class="cc-field"><span>Black point <b data-v="black"></b></span><input type="range" min="0" max="254" step="1" data-l="black" aria-label="Black point"></label>
      <label class="cc-field"><span>White point <b data-v="white"></b></span><input type="range" min="1" max="255" step="1" data-l="white" aria-label="White point"></label>
      <label class="cc-field"><span>Gamma <b data-v="gamma"></b></span><input type="range" min="0.2" max="3" step="0.05" data-l="gamma" aria-label="Gamma"><small>below 1 darkens the middle tones, above 1 lightens them; the count follows what you see</small></label>
    </section>
    <section class="cc-sec">
      <h3>Detection</h3>
      <label class="cc-field"><span>Sensitivity <b data-v="sens"></b></span><input type="range" min="-50" max="50" step="1" data-k="sens" aria-label="Sensitivity"><small>fewer ← → more cells</small></label>
      <label class="cc-field" title="The usual width of a cell in this picture; 0 works it out from the picture itself" data-sizefield><span>Cell size <b data-v="size"></b></span><input type="range" min="0" max="300" step="2" data-k="size" aria-label="Cell size in pixels"><small>0 = work it out</small></label>
      <label class="cc-field"><span>Smallest cell <b data-v="minD"></b></span><input type="range" min="2" max="80" step="1" data-k="minD" aria-label="Smallest cell diameter in pixels"></label>
      <details class="cc-more">
        <summary>More settings</summary>
        <label class="cc-field"><span>Largest cell <b data-v="maxD"></b></span><input type="range" min="0" max="200" step="1" data-k="maxD" aria-label="Largest cell diameter in pixels"></label>
        <label class="cc-field" title="How large a patch of light is taken away"><span>Background <b data-v="bg"></b></span><input type="range" min="0" max="200" step="5" data-k="bg" aria-label="Background size in pixels"></label>
        <label class="cc-field"><span>Smoothing <b data-v="smooth"></b></span><input type="range" min="0" max="4" step="1" data-k="smooth" aria-label="Smoothing"></label>
        <label class="wb-check" title="After counting by colour, also count round, cell-sized, faint dark outlines that have lost their colour (out of focus, or in a tinted part of the field)" data-pale><input type="checkbox" data-k="pale"> Also look for pale cells</label>
        <label class="cc-field" title="The least distance between the centres of two touching cells; 0 leaves them joined"><span>Split touching cells <b data-v="split"></b></span><input type="range" min="0" max="40" step="1" data-k="split" aria-label="Least distance between touching cells"></label>
        <label class="cc-field" title="Cells with a gap in the membrane, bites, notches or a stretched shape, debris and fibres">Broken or odd-shaped cells
          <select class="wb-select" data-k="shape" aria-label="Broken or odd-shaped cells"><option value="off">Count everything</option><option value="loose">Leave out the worst (fibres, fragments)</option><option value="normal">Leave out broken and odd ones</option><option value="strict">Whole, round cells only</option></select></label>
      </details>
    </section>
    <details class="cc-sec cc-concsec" open>
      <summary>Concentration</summary>
      <label class="cc-field">Counting chamber<select class="wb-select" data-c="chamber"></select></label>
      <div class="cc-grid">
        <label class="cc-field">Squares counted<input type="number" class="wb-search" min="1" step="1" data-c="squares" aria-label="Squares counted"></label>
        <label class="cc-field" title="1 if the sample was not diluted; 2 if the cells were mixed 1:1 with trypan blue. Required: it is never assumed.">Dilution factor<input type="number" class="wb-search" min="1" step="any" data-c="dilution" aria-label="Dilution factor" placeholder="required"></label>
        <label class="cc-field">Suspension (mL)<input type="number" class="wb-search" min="0" step="any" data-c="susp" aria-label="Volume of suspension in millilitres" placeholder="optional"></label>
        <label class="cc-field">Depth (mm)<input type="number" class="wb-search" min="0" step="any" data-c="depth" aria-label="Depth of the chamber in millimetres"></label>
        <label class="cc-field cc-ulbox" hidden>Square side (mm)<input type="number" class="wb-search" min="0" step="any" data-c="side" aria-label="Side of the counting square in millimetres"></label>
      </div>
      <p class="cc-hint cc-rule"></p>
    </details>
    <details class="cc-sec cc-plansec">
      <summary>Plan seeding</summary>
      <div class="cc-grid">
        <label class="cc-field">Vessel area (cm²)<input type="number" class="wb-search" min="0" step="any" data-c="area" aria-label="Vessel area in square centimetres"></label>
        <label class="cc-field">Cells per cm²<input type="number" class="wb-search" min="0" step="any" data-c="density" aria-label="Seeding density in cells per square centimetre"></label>
        <label class="cc-field">Final volume (mL)<input type="number" class="wb-search" min="0" step="any" data-c="finalml" aria-label="Final volume of medium in millilitres"></label>
      </div>
      <div class="cc-plan" aria-live="polite"></div>
      <p class="cc-hint">Uses the cells per mL counted above (live cells when live and dead are counted). Enter the vessel area from its maker's sheet.</p>
    <details class="cc-sec cc-moresec">
      <summary>Viability, colonies, coverage and sizes</summary>
      <p class="cc-hint"><b>Scale.</b> Sizes are in pixels until the picture has a scale.</p>
      <div class="cc-grid">
        <label class="cc-field">Micrometres per pixel<input type="number" class="wb-search" min="0" step="any" data-m="um" aria-label="Micrometres per pixel"></label>
        <label class="cc-field">Or a known length (µm)<input type="number" class="wb-search" min="0" step="any" data-m="known" aria-label="A known length in micrometres, to measure on the picture" placeholder="then draw it"></label>
      </div>
      <div class="cc-row"><button type="button" data-m-act="scale-file" title="Read the pixel size the picture file records, if it records one">Read scale from the file</button><button type="button" data-m-act="scale-draw" title="Drag across the known length on the picture; the width of the box is the length">Measure on the picture</button></div>
      <p class="cc-hint cc-m-scale" aria-live="polite"></p>
      <p class="cc-hint"><b>Trypan blue.</b> Type the live (unstained) and dead (blue) counts. The chamber, squares and dilution above give the cells per mL.</p>
      <div class="cc-grid">
        <label class="cc-field">Live<input type="number" class="wb-search" min="0" step="1" data-m="live" aria-label="Live cells counted"></label>
        <label class="cc-field">Dead<input type="number" class="wb-search" min="0" step="1" data-m="dead" aria-label="Dead cells counted"></label>
      </div>
      <div class="cc-m-via" aria-live="polite"></div>
      <p class="cc-hint"><b>Colonies.</b> Colonies on each plate, separated by commas.</p>
      <div class="cc-grid">
        <label class="cc-field">Colonies per plate<input type="text" class="wb-search" data-m="colonies" placeholder="e.g. 42, 38" aria-label="Colonies counted on each plate, separated by commas"></label>
        <label class="cc-field">Volume plated (mL)<input type="number" class="wb-search" min="0" step="any" data-m="vol" aria-label="Volume plated on each plate in millilitres"></label>
        <label class="cc-field" title="How many times the sample was diluted for the plated dilution: 10000 for a 10^-4 dilution. Never assumed.">Dilution factor<input type="number" class="wb-search" min="1" step="any" data-m="cfudil" aria-label="Dilution factor of the plated dilution"></label>
      </div>
      <div class="cc-m-cfu" aria-live="polite"></div>
      <p class="cc-hint"><b>Coverage and sizes</b> of what is counted in this picture.</p>
      <div class="cc-m-cov" aria-live="polite"></div>
      <details class="cc-more"><summary>How these are worked out</summary><div class="cc-hint cc-m-cite"></div></details>
    </details>
  </aside>
  <section class="cc-main">
    <div class="cc-bar">
      <button type="button" class="primary" data-a="open" title="Open one or more pictures">Open…</button>
      <span class="cc-nav"><button type="button" data-a="prev" aria-label="Previous picture" title="Previous picture">◀</button><button type="button" data-a="next" aria-label="Next picture" title="Next picture">▶</button></span>
      <span class="cc-name"></span><span class="tb-spacer"></span>
      <select class="wb-select cc-show" data-k="show" aria-label="What to mark on the picture" title="Left-out cells are drawn in orange; click one to count it after all"><option value="all">Cells and left-out</option><option value="numbers">Cells numbered</option><option value="cells">Cells only</option><option value="none">Picture only</option></select>
      <span class="cc-zoom"><button type="button" data-a="zoom-out" aria-label="Zoom out">−</button><button type="button" data-a="zoom-fit">Fit</button><button type="button" data-a="zoom-in" aria-label="Zoom in">+</button></span>
      <button type="button" data-a="png" title="Save the picture with the cells marked">Save…</button>
    </div>
    <div class="cc-strip" hidden>
      <div class="cc-files" aria-label="Pictures"></div>
      <span class="tb-spacer"></span><span class="cc-hint cc-prog"></span>
      <button type="button" data-a="all">Count all</button><button type="button" data-a="csv">Table (CSV)…</button>
    </div>
    <div class="cc-stage"><canvas class="cc-canvas" tabindex="0" aria-label="The picture, with the cells found marked"></canvas>
      <div class="cc-empty"><b>Open or drop pictures to count the cells in them.</b><span>TIFF, PNG, JPEG, BMP, WebP or GIF. Nothing is uploaded.</span><span>Click a picture to add a cell that was missed, or to remove a wrong one.</span></div>
    </div>
  </section>
</div>`;

  // ── decoding a picture into RGBA bytes ──
  async function decode(file) {
    if (/\.tiff?$/i.test(file.name || '')) {
      if (typeof UTIF === 'undefined') throw new Error('The TIFF reader is not available.');
      const buf = await file.arrayBuffer(), ifds = UTIF.decode(buf);
      if (!ifds.length) throw new Error('This TIFF has no picture in it.');
      UTIF.decodeImage(buf, ifds[0], ifds);
      return { width: ifds[0].width, height: ifds[0].height, data: new Uint8ClampedArray(UTIF.toRGBA8(ifds[0])) };
    }
    const bm = await createImageBitmap(file), c = document.createElement('canvas'); c.width = bm.width; c.height = bm.height;
    const ctx = c.getContext('2d', { willReadFrequently: true }); ctx.drawImage(bm, 0, 0); if (bm.close) bm.close();
    return { width: c.width, height: c.height, data: ctx.getImageData(0, 0, c.width, c.height).data };
  }

  // ── the counter: a worker if one can be made, otherwise the main thread ──
  function makeCounter() {
    let worker = null, img = null, nextId = 1; const waiting = new Map();
    try {
      worker = new Worker('js/core/cellcount-worker.js');
      worker.onmessage = e => { const w = waiting.get(e.data.id); if (w) { waiting.delete(e.data.id); e.data.error ? w.reject(new Error(e.data.error)) : w.resolve(e.data.result); } };
      worker.onerror = () => { worker = null; for (const w of waiting.values()) w.fallback(); waiting.clear(); };
    } catch (_) { worker = null; }
    return {
      load(image) { img = image; if (worker) worker.postMessage({ type: 'load', width: image.width, height: image.height, data: image.data.slice().buffer }); },
      analyse(options) {
        return new Promise((resolve, reject) => {
          const image = img, here = () => { try { resolve(CB.cellcount.analyse(image, options)); } catch (e) { reject(e); } };
          if (!worker) { setTimeout(here, 0); return; }
          const id = nextId++; waiting.set(id, { resolve, reject, fallback: here });
          worker.postMessage({ type: 'run', id, options });
        });
      },
      destroy() { if (worker) worker.terminate(); worker = null; }
    };
  }

  function createCellCounter(host, opts) {
    host.textContent = '';
    const el = document.createElement('div'); el.className = 'cc-root'; el.innerHTML = TEMPLATE; host.appendChild(el);
    const $ = s => el.querySelector(s), $$ = s => [...el.querySelectorAll(s)];
    const canvas = $('.cc-canvas'), stage = $('.cc-stage'), ctx = canvas.getContext('2d');
    const counter = makeCounter();
    let saved = {}; try { saved = (window.CloneBio.libraryStore && window.CloneBio.libraryStore.getCellcount()) || {}; } catch (_) { saved = {}; }
    if (saved.st && saved.st.marks === false) saved.st.show = 'none';
    // Settings kept by a version before the round-edge way of counting existed start on "Green protoplasts", which
    // counts a photograph of a chamber badly (it marks the grid lines and misses the cells). A setting that was never
    // moved off that starting point is moved over once; anything else the person picked is left as it is.
    if (saved.st && saved.v !== undefined && saved.v < 3 && saved.st.preset === 'green') { saved.st.preset = 'round'; for (const k of ['bg', 'smooth', 'split']) saved.st[k] = 0; saved.st.minD = 2; saved.st.size = 0; }
    const st = Object.assign({ preset: 'round', channel: 'blue', sens: 0, minD: 2, maxD: 0, bg: 0, smooth: 0, split: 0, size: 0, shape: 'normal', pale: true, show: 'all' }, saved.st || {});
    const lv = { black: 0, white: 255, gamma: 1 };
    const shows = () => ({ marks: st.show !== 'none', nums: st.show === 'numbers', rej: st.show === 'all' || st.show === 'numbers' });
    const conc = Object.assign({ chamber: 'neubauer', squares: 1, depth: 0.1, side: 1, dilution: '', susp: 5, area: '', density: '', finalml: '' }, saved.v === 2 ? saved.conc || {} : {});
    let lastPerMl = 0, basis = 'mean';
    const files = []; let cur = -1, pic = null, view = { zoom: 1, fit: true }, areaMode = false, drag = null, runId = 0, busy = false, batch = false;
    // The settings shared by every picture; a picture may carry its own (f.own) instead. st and lv always hold those of the picture on show.
    const shared = { st: Object.assign({}, st), lv: Object.assign({}, lv) };
    const cfgOf = f => (f && f.own) || shared;
    const persist = () => { try { window.CloneBio.libraryStore.setCellcount({ v: 3, st, conc }); } catch (_) { /* the settings are only a convenience */ } };

    // ── settings ──
    const presetOf = s => PRESETS.find(p => p.id === s.preset) || PRESETS[0], preset = () => presetOf(st);
    $('[data-k=preset]').innerHTML = PRESETS.map(p => '<option value="' + p.id + '">' + esc(p.label) + '</option>').join('');
    $('[data-c=chamber]').innerHTML = CHAMBERS.map(c => '<option value="' + c.id + '">' + esc(c.label) + '</option>').join('');
    function applyPreset(id, keepSliders) {
      const p = PRESETS.find(x => x.id === id) || PRESETS[0]; st.preset = p.id;
      if (!keepSliders) { for (const k of ['bg', 'smooth', 'minD', 'maxD', 'split', 'size', 'shape']) st[k] = p[k] === undefined ? st[k] : p[k]; st.sens = 0; if (p.channel) st.channel = p.channel; }
      syncControls();
    }
    function syncControls() {
      const p = preset();
      $('[data-k=preset]').value = p.id; $('.cc-preset-hint').textContent = p.hint;
      $('.cc-chan').hidden = p.family !== 'fluor'; $('[data-k=channel]').value = st.channel;
      for (const k of ['sens', 'minD', 'maxD', 'bg', 'smooth', 'split', 'size']) { const i = $('input[data-k=' + k + ']'); i.value = st[k]; $('[data-v=' + k + ']').textContent = valueText(k); }
      $('[data-k=basis]').value = basis; $('[data-k=show]').value = st.show; $('[data-k=pale]').checked = st.pale; $('[data-pale]').hidden = p.mode !== 'green';
      // the round-edge way of counting works out its own background and keeps touching cells apart by itself
      const isRound = p.mode === 'round';
      $('[data-sizefield]').hidden = !isRound;
      for (const k of ['bg', 'smooth', 'split']) $('input[data-k=' + k + ']').closest('label').hidden = isRound; $('[data-k=shape]').value = st.shape; syncLevels();
      $('[data-c=chamber]').value = conc.chamber; $('[data-c=squares]').value = conc.squares; $('[data-c=depth]').value = conc.depth; $('[data-c=side]').value = conc.side; $('[data-c=dilution]').value = conc.dilution; $('[data-c=susp]').value = conc.susp; for (const k of ['area', 'density', 'finalml']) $('[data-c=' + k + ']').value = conc[k];
      const ch = CHAMBERS.find(c => c.id === conc.chamber); $('.cc-rule').textContent = ch ? ch.rule : '';
      $('.cc-ulbox').hidden = conc.chamber !== 'custom';
    }
    function valueText(k) {
      const v = st[k];
      if (k === 'sens') return v > 0 ? '+' + v : String(v);
      if (k === 'maxD') return v ? v + ' px' : 'no limit';
      if (k === 'minD') return v + ' px';
      if (k === 'bg') return v ? v + ' px' : 'off';
      if (k === 'split') return v ? v + ' px' : 'off';
      if (k === 'size') return v ? v + ' px across' : 'worked out from the picture';
      return String(v);
    }
    // the options for the counting engine; the sliders speak of diameters, the engine of areas
    // (for the picture on show the live st and lv; for another picture, the settings it follows or carries)
    function engineOptions(f) {
      const c = f && f !== files[cur] ? cfgOf(f) : { st, lv }, s = c.st, p = presetOf(s), r = d => Math.PI * (d / 2) * (d / 2);
      return { mode: p.family === 'livedead' ? 'livedead' : p.family === 'fluor' ? 'fluor-' + s.channel : p.mode, bg: s.bg, smooth: s.smooth, sens: -s.sens, minArea: s.minD ? r(s.minD) : 0, maxArea: s.maxD ? r(s.maxD) : 0, split: s.split, size: s.size || 0, shape: s.shape, pale: s.pale, levels: c.lv };
    }
    const sigOf = f => JSON.stringify(engineOptions(f));
    const isStale = f => !!(f && f.result && f.sig !== sigOf(f));
    // Any change to a setting lands here: it is kept (for the picture, or for all that follow the shared settings) and the count is only marked out of date.
    function settingsChanged() {
      const f = files[cur];
      if (f && f.own) f.own = { st: Object.assign({}, st), lv: Object.assign({}, lv) };
      else { shared.st = Object.assign({}, st); shared.lv = Object.assign({}, lv); }
      persist(); staleChanged();
    }
    function staleChanged() {
      let ch = false;
      for (const f of files) { const x = isStale(f); if (x !== !!f.stale) { f.stale = x; ch = true; } }
      const f = files[cur], stale = !!(f && f.stale);
      $('.cc-big').classList.toggle('cc-old', stale);
      const sub = $('.cc-sub'); if (stale && !busy && !batch && !sub.dataset.say) sub.textContent = 'Settings changed, press Count.';
      updateButtons(); if (ch) { listFiles(); showSummary(); }
    }
    function updateButtons() {
      const off = busy || batch;
      const b = $('[data-a=count]'); b.disabled = !pic || off; b.textContent = busy ? 'Counting…' : 'Count';
      for (const a of $$('[data-a=all]')) a.disabled = off || !files.length;
      $('.cc-countall').hidden = files.length < 2;
      $('.cc-own').hidden = files.length < 2;
      $('[data-own]').checked = !!(files[cur] && files[cur].own);
    }

    // ── the pictures ──
    const cleanName = n => String(n).replace(/\.[A-Za-z0-9]+$/, '');
    function listFiles() {
      $('.cc-files').innerHTML = files.map((f, i) => '<div class="cc-file' + (i === cur ? ' on' : '') + '" data-i="' + i + '" tabindex="0" role="button"><span class="cc-fname" title="' + esc(f.name) + '">' + esc(f.name) + '</span><b>' + (f.result ? fmt(f.n) + (f.stale ? ' <i class="cc-oldtag" title="Settings changed since this was counted">old</i>' : '') : '–') + '</b><button type="button" data-rm="' + i + '" aria-label="Remove ' + esc(f.name) + '">×</button></div>').join('');
      $('.cc-strip').hidden = files.length < 2;
      $('.cc-name').textContent = cur >= 0 ? files[cur].name + (files.length > 1 ? '  (' + (cur + 1) + ' of ' + files.length + ')' : '') : '';
      $('.cc-empty').hidden = cur >= 0; updateButtons();
    }
    async function loadFiles(list) {
      const add = [...list].filter(f => f && /\.(tiff?|png|jpe?g|bmp|webp|gif)$/i.test(f.name || ''));
      if (!add.length) { say('Choose picture files (TIFF, PNG, JPEG, BMP, WebP or GIF).'); return; }
      for (const f of add) files.push({ name: f.name, file: f, n: null, own: null, edits: { add: [], remove: [], accept: [], undo: [] }, roi: null });
      listFiles(); showCount();
      if (cur < 0) await show(files.length - add.length);
    }
    let showId = 0;
    async function show(i) {
      if (i < 0 || i >= files.length) return;
      cur = i; const my = ++showId;
      { const c = cfgOf(files[i]), keep = st.show; Object.assign(st, c.st, { show: keep }); Object.assign(lv, c.lv); syncControls(); }
      listFiles(); say('Reading ' + files[i].name + '…');
      let got;
      try { pic = null; got = await decode(files[i].file); }
      catch (e) { if (my !== showId) return; pic = null; say('Could not read ' + files[i].name + ': ' + (e && e.message ? e.message : 'unknown error')); draw(); return; }
      if (my !== showId) return;                  // another picture was chosen while this one was being read
      pic = got;
      pic.canvas = document.createElement('canvas'); pic.canvas.width = pic.width; pic.canvas.height = pic.height;
      pic.hist = histogram(pic); paintPicture(); drawHist(); counter.load(pic); view.fit = true; areaMode = false; say('');
      fitView(); say(''); draw(); staleChanged(); showCount();      // nothing is counted until Count is pressed
    }
    function say(t) { const e = $('.cc-sub'); e.dataset.say = t; if (t) e.textContent = t; }

    // ── brightness: black point, white point and gamma, shown on the picture and followed by the count ──
    const identity = () => lv.black === 0 && lv.white === 255 && lv.gamma === 1;
    function paintPicture() {
      if (!pic) return;
      const lut = CB.cellcount.levelsLut(lv), data = lut ? CB.cellcount.applyLut(pic.data, lut) : pic.data;
      pic.canvas.getContext('2d').putImageData(new ImageData(data, pic.width, pic.height), 0, 0);
    }
    function histogram(img) {      // 64 bins of brightness, sampled so that a big picture costs little
      const bins = new Array(64).fill(0), step = Math.max(1, Math.floor(img.width * img.height / 200000)) * 4, d = img.data;
      for (let i = 0; i < d.length; i += step) bins[(Math.max(d[i], d[i + 1], d[i + 2]) >> 2)]++;
      return bins;
    }
    function drawHist() {
      const c = $('.cc-hist'), x = c.getContext('2d'), w = c.width, h = c.height, css = getComputedStyle(el);
      x.clearRect(0, 0, w, h);
      if (pic && pic.hist) {
        const top = Math.max(1, ...pic.hist.map(Math.sqrt)), bw = w / pic.hist.length;
        x.fillStyle = css.getPropertyValue('--muted').trim() || '#888'; x.globalAlpha = 0.55;
        pic.hist.forEach((n, i) => { const bh = Math.sqrt(n) / top * (h - 2); x.fillRect(i * bw, h - bh, Math.ceil(bw), bh); });
        x.globalAlpha = 1;
      }
      x.strokeStyle = css.getPropertyValue('--accent').trim() || '#38f'; x.lineWidth = 1.5;
      for (const v of [lv.black, lv.white]) { const px = Math.round(v / 255 * (w - 1)) + 0.5; x.beginPath(); x.moveTo(px, 0); x.lineTo(px, h); x.stroke(); }
    }
    function syncLevels() {
      for (const k of ['black', 'white', 'gamma']) { $('input[data-l=' + k + ']').value = lv[k]; $('[data-v=' + k + ']').textContent = k === 'gamma' ? lv[k].toFixed(2) : String(lv[k]); }
      $('[data-a=lv-reset]').disabled = identity(); drawHist();
    }
    let paintTimer = 0;
    function levelsChanged() { cancelAnimationFrame(paintTimer); paintTimer = requestAnimationFrame(() => { paintPicture(); draw(); }); settingsChanged(); }
    function autoLevels() {        // black and white points where the darkest and brightest 0.5% of the pixels begin
      if (!pic || !pic.hist) return;
      const total = pic.hist.reduce((a, b) => a + b, 0), cut = total * 0.005; let acc = 0, lo = 0, hi = 63;
      for (let i = 0; i < 64; i++) { acc += pic.hist[i]; if (acc > cut) { lo = i; break; } }
      acc = 0; for (let i = 63; i >= 0; i--) { acc += pic.hist[i]; if (acc > cut) { hi = i; break; } }
      lv.black = Math.min(253, lo * 4); lv.white = Math.max(lv.black + 2, Math.min(255, hi * 4 + 3)); lv.gamma = 1; syncLevels(); levelsChanged();
    }

    // ── counting ──
    // Counting happens only when asked for (the Count button, or Count all); it runs in the worker, so the page stays free while it works.
    async function run() {
      if (!pic) { draw(); showCount(); return; }
      if (busy) return;
      const f = files[cur], opts2 = engineOptions(f), sig = JSON.stringify(opts2); busy = true; updateButtons(); showCount();
      try {
        const res = await counter.analyse(opts2);
        f.result = res; f.sig = sig; f.family = presetOf(cfgOf(f).st).family; f.n = finalCells(f).length;
      } catch (e) { say('The count failed: ' + (e && e.message ? e.message : 'unknown error')); }
      busy = false; staleChanged(); listFiles(); if (f === files[cur]) { draw(); showCount(); } else showSummary();
    }
    // the cells that count: those found, less the ones taken away, plus the ones added, inside the counting area
    function finalCells(f) {
      if (!f.result) return [];
      const gone = f.edits.remove, back = (f.result.rejected || []).filter(c => f.edits.accept.some(g => Math.hypot(c.x - g.x, c.y - g.y) <= g.r)).map(c => Object.assign({}, c, { accepted: true }));
      const out = f.result.cells.concat(back).filter(c => !gone.some(g => Math.hypot(c.x - g.x, c.y - g.y) <= g.r)).concat(f.edits.add.map(a => ({ x: a.x, y: a.y, d: a.d || 2 * st.minD, area: 0, kind: a.kind, manual: true })));
      return f.roi ? out.filter(c => c.x >= f.roi.x0 && c.x <= f.roi.x1 && c.y >= f.roi.y0 && c.y <= f.roi.y1) : out;
    }
    // what was left out (and not brought back), inside the counting area
    function leftOut(f) {
      if (!f || !f.result) return [];
      const inBox = c => !f.roi || (c.x >= f.roi.x0 && c.x <= f.roi.x1 && c.y >= f.roi.y0 && c.y <= f.roi.y1);
      return (f.result.rejected || []).filter(c => inBox(c) && !f.edits.accept.some(g => Math.hypot(c.x - g.x, c.y - g.y) <= g.r));
    }
    const REASONS = { small: 'fragments', faint: 'faint', elongated: 'fibres', irregular: 'odd shapes', broken: 'broken', debris: 'debris', large: 'clumps' };
    function totals(f) {
      const cells = finalCells(f);
      if ((f.family || preset().family) === 'livedead') { const live = cells.filter(c => c.kind === 'live').length, dead = cells.filter(c => c.kind === 'dead').length; return { n: live + dead, live, dead }; }
      return { n: cells.length };
    }
    function showCount() {
      const f = files[cur], t = f && f.result ? totals(f) : null;
      $('.cc-big').textContent = t ? fmt(t.n) : '–';
      const sub = $('.cc-sub');
      if (busy) sub.textContent = 'Counting…';
      else if (!sub.dataset.say) sub.textContent = !f ? 'Open a picture to count.' : !t ? 'Press Count to count the cells in this picture.' : f.stale ? 'Settings changed, press Count.' : t.live != null
        ? fmt(t.live) + ' live, ' + fmt(t.dead) + ' dead' + (t.n ? ' · ' + (100 * t.live / t.n).toFixed(1) + '% viable' : '') + (f.roi ? ' · inside the counting area' : '')
        : (f.roi ? 'cells inside the counting area' : 'cells in the picture');
      const lo = leftOut(f);
      if (t && !busy && !f.stale && !sub.dataset.say && lo.length) { const by = {}; for (const c of lo) by[c.reason] = (by[c.reason] || 0) + 1; sub.textContent += ' · ' + fmt(lo.length) + ' left out (' + Object.entries(by).map(([r, n]) => n + ' ' + (REASONS[r] || r)).join(', ') + ')'; }
      else if (t) sub.dataset.say = '';
      $('.cc-big').classList.toggle('cc-old', !!(f && f.stale));
      $('[data-a=undo]').disabled = !f || !f.edits.undo.length; $('[data-a=reset]').disabled = !f || !(f.edits.add.length || f.edits.remove.length || f.edits.accept.length);
      $('[data-a=clear-area]').hidden = !(f && f.roi); $('[data-a=area]').textContent = areaMode ? 'Drag on the picture…' : f && f.roi ? 'Redraw counting area' : 'Draw counting area';
      showConc(t); showSummary(); showMore(); updateButtons();
    }
    // The pictures side by side, and the mean of their counts (shown with two or more pictures)
    function showSummary() {
      const box = $('.cc-summary'); box.hidden = files.length < 2; if (files.length < 2) return;
      const agg = aggregate(), rows = files.map((f, i) => '<tr' + (i === cur ? ' class="on"' : '') + '><td title="' + esc(f.name) + '">' + esc(f.name) + '</td><td>' + (f.result ? fmt(headline(f)) + (f.stale ? ' (old)' : '') : 'not counted') + '</td></tr>').join('');
      const r2 = v => fmt(Math.round(v * 100) / 100);
      let h = '<table class="wb-table cc-sumtab"><thead><tr><th>Picture</th><th>Count</th></tr></thead><tbody>' + rows + '</tbody></table>';
      h += agg.n ? '<div class="cc-mean"><b>Mean ' + r2(agg.mean) + '</b> per picture</div><div class="cc-hint">' + (agg.sd === null ? 'n = 1 (no spread with one picture)' : 'SD ' + r2(agg.sd) + ', SEM ' + r2(agg.sem) + ', n = ' + agg.n) + '</div>' : '<div class="cc-hint">No picture counted yet, so there is no mean.</div>';
      if (agg.excluded.length) h += '<div class="cc-hint">Not counted yet, so left out of the mean: ' + agg.excluded.map(esc).join(', ') + '. Press Count all.</div>';
      if (agg.stale.length) h += '<div class="cc-hint">Counted with other settings than now (press Count all to refresh): ' + agg.stale.map(esc).join(', ') + '.</div>';
      $('.cc-sumbody').innerHTML = h;
    }
    // ── viability, colonies, coverage and sizes (Wave 2 slice C, B13 and B15): typed counts and the cells in the picture; nothing here changes the count ──
    const more = { um: '', known: '', live: '', dead: '', colonies: '', vol: '', cfudil: '', measuring: false };
    const mv = k => $('[data-m=' + k + ']');
    function showMore() {
      const CS = CB.cellstats, g = n => $(n), num = (v, d) => (Number.isFinite(v) ? Number(v.toPrecision(d || 3)).toString() : '–'), pc = v => (100 * v).toFixed(1) + '%';
      // trypan blue
      const via = g('.cc-m-via');
      if (more.live === '' && more.dead === '') via.textContent = '';
      else {
        const v = CS.viability({ live: CloneBio.numfmt.num(more.live || 0), dead: CloneBio.numfmt.num(more.dead || 0), chamber: conc.chamber, squares: conc.squares, dilution: conc.dilution, depthMm: conc.depth, sideMm: conc.chamber === 'custom' ? conc.side : undefined });
        via.innerHTML = v.error ? '<div class="cc-hint">' + esc(v.error) + '</div>' : '<div><b>' + pc(v.viability) + '</b> viable</div><div class="cc-hint">' + Math.round(v.level * 100) + '% interval ' + pc(v.lo) + ' to ' + pc(v.hi) + ' (' + v.live + ' of ' + v.total + ')</div>' + (v.liveConc ? '<div><b>' + fmt(Math.round(v.liveConc.perMl)) + '</b> live cells per mL, ' + fmt(Math.round(v.totalConc.perMl)) + ' in all</div>' : '<div class="cc-hint">' + (v.concentrationError ? 'Cells per mL: ' + esc(v.concentrationError.error) : 'Fill in the chamber, squares and dilution above for cells per mL.') + '</div>') + v.notes.map(n => '<div class="cc-hint">' + esc(n) + '</div>').join('');
      }
      // colonies
      const cf = g('.cc-m-cfu');
      if (more.colonies === '' && more.vol === '' && more.cfudil === '') cf.textContent = '';
      else {
        const r = CS.cfu({ colonies: String(more.colonies).split(/[,;\s]+/).filter(Boolean).map(CloneBio.numfmt.num), volumePlatedMl: CloneBio.numfmt.num(more.vol), dilutionFactor: more.cfudil === '' ? NaN : CloneBio.numfmt.num(more.cfudil) });
        cf.innerHTML = r.error ? '<div class="cc-hint">' + esc(r.error) + '</div>' : '<div><b>' + (r.upperLimitOnly ? 'below ' + num(r.hiPerMl) : num(r.cfuPerMl)) + '</b> CFU per mL</div><div class="cc-hint">' + Math.round(r.level * 100) + '% interval ' + num(r.loPerMl) + ' to ' + num(r.hiPerMl) + ' (' + r.total + ' colonies on ' + r.plates + ' plate' + (r.plates === 1 ? '' : 's') + ')</div>' + r.notes.map(n => '<div class="cc-hint">' + esc(n) + '</div>').join('');
      }
      // coverage and sizes of the cells counted in this picture
      const cov = g('.cc-m-cov'), f = files[cur], um = CloneBio.numfmt.num(more.um) > 0 ? CloneBio.numfmt.num(more.um) : 0;
      if (!f || !f.result) cov.textContent = '';
      else {
        const cells = finalCells(f).filter(c => c.d > 0), box = f.roi ? (f.roi.x1 - f.roi.x0) * (f.roi.y1 - f.roi.y0) : pic ? pic.width * pic.height : 0;
        const area = cells.reduce((t, c) => t + (c.area || Math.PI * c.d * c.d / 4), 0), cv = CS.confluence({ coveredPixels: Math.min(area, box), totalPixels: box });
        const sd = CS.sizeDistribution(cells.map(c => c.d), { umPerPixel: um || undefined });
        cov.innerHTML = (cv.error ? '' : '<div><b>' + cv.percent.toFixed(1) + '%</b> of ' + (f.roi ? 'the counting area' : 'the picture') + ' is covered by the objects counted</div><div class="cc-hint">' + esc(cv.description) + '</div>') +
          (sd.error ? '' : '<div>Diameter: mean <b>' + num(sd.mean) + '</b> ' + sd.unit + ', median ' + num(sd.median) + ', SD ' + num(sd.sd) + ' (n = ' + sd.n + ', ' + num(sd.min) + ' to ' + num(sd.max) + ')</div>' + (sd.calibrated ? '' : '<div class="cc-hint">Sizes are in pixels: give the scale above for micrometres.</div>') + '<table class="wb-table"><thead><tr><th>From</th><th>To</th><th>Count</th></tr></thead><tbody>' + sd.bins.filter(b => b.count).map(b => '<tr><td>' + num(b.from) + '</td><td>' + num(b.to) + '</td><td>' + b.count + '</td></tr>').join('') + '</tbody></table>');
      }
      g('.cc-m-cite').innerHTML = [CS.METHODS.wilson, CS.METHODS.garwood, CS.METHODS.trypan, CS.METHODS.cfu, CS.METHODS.confluence, 'Scale: PNG pHYs, TIFF resolution tags or JFIF density, as the file records them (core/imagecal.js); otherwise typed or measured from a known length.'].map(esc).join('<br>');
    }
    // the volume counted, in microlitres, from the chamber's side and depth as entered (0 when something is missing)
    function volUl() { const n = CloneBio.numfmt.num(conc.squares || 0), side = conc.chamber === 'custom' ? CloneBio.numfmt.num(conc.side) : ((CHAMBERS.find(c => c.id === conc.chamber) || {}).sideMm), d = CloneBio.numfmt.num(conc.depth); return n > 0 && side > 0 && d > 0 ? n * CB.cellstats.squareVolumeUl(side, d) : 0; }
    const concArgs = () => ({ squares: conc.squares, dilution: conc.dilution, chamber: conc.chamber, depthMm: conc.depth, sideMm: conc.chamber === 'custom' ? conc.side : undefined });
    function concOf(n) { return CB.cellstats.concentration(Object.assign({ count: n }, concArgs())); }
    // the headline count of a picture: live cells when live and dead are counted, otherwise all
    const headline = f => { const x = totals(f); return x.live != null ? x.live : x.n; };
    // the mean of the counts of the pictures counted so far (the ones not counted are left out and named)
    const aggregate = () => CB.cellstats.aggregate(files.map(f => ({ name: f.name, count: f.result ? headline(f) : null, stale: isStale(f) })));
    function showConc(t) {
      const out = $('.cc-conc'), plan = $('.cc-plan'); plan.textContent = ''; lastPerMl = 0;
      const agg = aggregate(), useMean = basis === 'mean' && agg.n >= 2;
      if (!t && !useMean) { out.textContent = ''; return; }
      const num = v => fmt(Math.round(v)), liveMode = useMean ? files.some(f => f.result && totals(f).live != null) : t.live != null, what = liveMode ? 'live cells' : 'cells';
      const r = useMean ? CB.cellstats.concentrationOfMean(agg, concArgs()) : concOf(liveMode ? t.live : t.n);
      if (r.error) { out.innerHTML = '<div class="cc-hint cc-basis">' + (useMean ? 'Mean of ' + agg.n + ' pictures. ' : '') + esc(r.error) + '</div>'; return; }
      lastPerMl = r.perMl;
      let h = '<div class="cc-hint cc-basis">' + (useMean ? 'Based on the mean count of ' + agg.n + ' pictures (' + fmt(Math.round(agg.mean * 100) / 100) + ' per picture), not on this picture alone' : files.length > 1 ? 'Based on this picture alone' : '') + '</div>';
      h += '<div><b>' + num(r.perMl) + '</b> ' + what + ' per mL</div><div class="cc-hint">' + Math.round(r.level * 100) + '% interval ' + num(r.loPerMl) + ' to ' + num(r.hiPerMl) + ' per mL</div>';
      const s = CloneBio.numfmt.num(conc.susp); if (s > 0) h += '<div><b>' + num(r.perMl * s) + '</b> ' + what + ' in ' + s + ' mL</div>';
      if (!useMean && t.live != null) h += '<div class="cc-hint">' + num(concOf(t.n).perMl) + ' cells per mL in all</div>';
      if (useMean && agg.excluded.length) h += '<div class="cc-hint">' + agg.excluded.length + ' picture' + (agg.excluded.length === 1 ? ' is' : 's are') + ' not counted yet and left out of the mean.</div>';
      for (const note of r.notes) h += '<div class="cc-hint">' + esc(note) + '</div>';
      if (agg.counts.length >= 2) { const d = CB.cellstats.dispersion(agg.counts); if (d.note) h += '<div class="cc-hint">' + esc(d.note) + '</div>'; }
      out.innerHTML = h;
      if (CloneBio.numfmt.num(conc.area) > 0 && CloneBio.numfmt.num(conc.density) > 0 && CloneBio.numfmt.num(conc.finalml) > 0) {
        try { const p = CB.calc.seeding({ areaCm2: CloneBio.numfmt.num(conc.area), densityPerCm2: CloneBio.numfmt.num(conc.density), stock: r.perMl, finalVolumeMl: CloneBio.numfmt.num(conc.finalml) }); plan.innerHTML = '<div><b>' + num(p.cells) + '</b> cells: <b>' + Number(p.stockMl.toPrecision(3)) + ' mL</b> of suspension and <b>' + Number(p.mediumMl.toPrecision(3)) + ' mL</b> of medium</div>' + p.warnings.map(w => '<div class="cc-hint">' + esc(w) + '</div>').join(''); }
        catch (err) { plan.innerHTML = '<div class="cc-hint">' + esc(err.message) + '</div>'; }
      }
    }

    // ── drawing ──
    function fitView() { if (!pic) return; const w = stage.clientWidth - 2, h = stage.clientHeight - 2; view.zoom = Math.max(0.02, Math.min(4, Math.min(w / pic.width, h / pic.height))); view.fit = true; }
    function draw() {
      if (!pic) { canvas.width = canvas.height = 0; canvas.style.display = 'none'; return; }
      canvas.style.display = '';
      const z = view.zoom; canvas.width = Math.max(1, Math.round(pic.width * z)); canvas.height = Math.max(1, Math.round(pic.height * z));
      ctx.imageSmoothingEnabled = z < 1; ctx.drawImage(pic.canvas, 0, 0, canvas.width, canvas.height);
      paintMarks(ctx, z, false);
    }
    function paintMarks(c, z, full) {
      const f = files[cur]; if (!f) return;
      if (f.roi) {
        c.save(); c.fillStyle = 'rgba(0,0,0,.35)'; c.beginPath(); c.rect(0, 0, pic.width * z, pic.height * z); c.rect(f.roi.x0 * z, f.roi.y0 * z, (f.roi.x1 - f.roi.x0) * z, (f.roi.y1 - f.roi.y0) * z); c.fill('evenodd');
        c.setLineDash([6, 4]); c.strokeStyle = '#ffd34d'; c.lineWidth = Math.max(1.5, 1.5 * (full ? z : 1)); c.strokeRect(f.roi.x0 * z, f.roi.y0 * z, (f.roi.x1 - f.roi.x0) * z, (f.roi.y1 - f.roi.y0) * z); c.restore();
      }
      if (drag) { c.save(); c.setLineDash([6, 4]); c.strokeStyle = '#ffd34d'; c.lineWidth = 1.5; c.strokeRect(Math.min(drag.x0, drag.x1) * z, Math.min(drag.y0, drag.y1) * z, Math.abs(drag.x1 - drag.x0) * z, Math.abs(drag.y1 - drag.y0) * z); c.restore(); }
      const sh = shows(); if (!sh.marks) return;
      if (sh.rej) {
        c.save(); c.setLineDash([4, 3]); c.strokeStyle = 'rgba(255,196,77,.95)'; c.lineWidth = Math.max(1.2, Math.min(2.4, 1.2 * Math.sqrt(z) + 0.3));
        for (const cell of leftOut(f)) { c.beginPath(); c.arc(cell.x * z, cell.y * z, Math.max(3, cell.d / 2 * z + 1.5), 0, Math.PI * 2); c.stroke(); }
        c.restore();
      }
      const cells = finalCells(f); c.save(); c.lineWidth = Math.max(1.4, Math.min(3, 1.4 * Math.sqrt(z) + 0.4)); c.font = Math.max(10, Math.min(16, 11 * z + 4)) + 'px system-ui, sans-serif'; c.textAlign = 'center'; c.textBaseline = 'middle';
      cells.forEach((cell, i) => {
        const r = Math.max(3, cell.d / 2 * z + 1.5);
        c.strokeStyle = cell.kind === 'dead' ? '#ff5a4d' : cell.kind === 'live' ? '#37e07a' : cell.kind === 'pale' ? '#e056ff' : cell.manual || cell.accepted ? '#4dd0ff' : '#ff4d4d';
        c.beginPath(); c.arc(cell.x * z, cell.y * z, r, 0, Math.PI * 2); c.stroke();
        if (sh.nums) { c.fillStyle = '#ffe066'; c.fillText(String(i + 1), cell.x * z, cell.y * z); }
      });
      c.restore();
    }

    // ── clicks on the picture ──
    const at = e => { const r = canvas.getBoundingClientRect(); return { x: (e.clientX - r.left) / view.zoom, y: (e.clientY - r.top) / view.zoom }; };
    function pushEdit(f, kind, data) { f.edits.undo.push({ kind, data }); }
    canvas.addEventListener('pointerdown', e => {
      if (!pic || e.button !== 0) return;
      const p = at(e);
      if (areaMode || more.measuring) { drag = { x0: p.x, y0: p.y, x1: p.x, y1: p.y }; canvas.setPointerCapture(e.pointerId); return; }
      const f = files[cur]; if (!f || !f.result) return;
      let rej = null;
      const near = finalCells(f).map(c => ({ c, d: Math.hypot(c.x - p.x, c.y - p.y) })).filter(o => o.d <= Math.max(o.c.d / 2, 6 / view.zoom)).sort((a, b) => a.d - b.d)[0];
      if (near) {                                               // a click on a cell takes it away
        const c = near.c;
        if (c.manual) { const k = f.edits.add.findIndex(a => a.x === c.x && a.y === c.y); if (k >= 0) { const [gone] = f.edits.add.splice(k, 1); pushEdit(f, 'unadd', { a: gone }); } }
        else { const g = { x: c.x, y: c.y, r: c.d / 2 + 2 }; f.edits.remove.push(g); pushEdit(f, 'remove', g); }
      } else if (shows().rej && (rej = leftOut(f).map(c => ({ c, d: Math.hypot(c.x - p.x, c.y - p.y) })).filter(o => o.d <= Math.max(o.c.d / 2, 6 / view.zoom)).sort((a, b) => a.d - b.d)[0])) {
        const g = { x: rej.c.x, y: rej.c.y, r: 1 }; f.edits.accept.push(g); pushEdit(f, 'accept', g);       // a click on a cell that was left out counts it after all
      } else {                                                  // a click on nothing adds one (Shift-click: a dead one, when live and dead are counted)
        const a = { x: p.x, y: p.y, d: typical(f), kind: preset().family === 'livedead' ? (e.shiftKey ? 'dead' : 'live') : undefined };
        f.edits.add.push(a); pushEdit(f, 'add', a);
      }
      f.n = finalCells(f).length; listFiles(); draw(); showCount();
    });
    canvas.addEventListener('pointermove', e => { if (!drag) return; const p = at(e); drag.x1 = p.x; drag.y1 = p.y; draw(); });
    canvas.addEventListener('pointercancel', () => { if (drag) { drag = null; draw(); } });
    canvas.addEventListener('pointerup', () => {
      if (!drag) return;
      const f = files[cur], w = Math.abs(drag.x1 - drag.x0), h = Math.abs(drag.y1 - drag.y0);
      if (more.measuring) {                                       // the width of the dragged box, over the known length, is the scale
        more.measuring = false; drag = null;
        const r = CB.imagecal.fromKnownLength(w, CloneBio.numfmt.num(more.known), 'um');
        if (r.error) $('.cc-m-scale').textContent = r.error; else { more.um = String(Number(r.umPerPixel.toPrecision(5))); mv('um').value = more.um; $('.cc-m-scale').textContent = 'Measured: ' + more.um + ' µm per pixel (' + Math.round(w) + ' pixels over ' + more.known + ' µm).'; }
        draw(); showMore(); return;
      }
      if (f && w > 8 && h > 8) f.roi = { x0: Math.max(0, Math.min(drag.x0, drag.x1)), y0: Math.max(0, Math.min(drag.y0, drag.y1)), x1: Math.min(pic.width, Math.max(drag.x0, drag.x1)), y1: Math.min(pic.height, Math.max(drag.y0, drag.y1)) };
      drag = null; areaMode = false; if (f) f.n = finalCells(f).length; listFiles(); draw(); showCount();
    });
    // the size of a cell that is clicked in: the middle of the ones found, or the smallest-cell setting
    function typical(f) { const ds = (f.result ? f.result.cells : []).map(c => c.d).sort((a, b) => a - b); return ds.length ? ds[Math.floor(ds.length / 2)] : 2 * st.minD; }
    function undoEdit() {
      const f = files[cur]; if (!f || !f.edits.undo.length) return;
      const u = f.edits.undo.pop();
      if (u.kind === 'accept') f.edits.accept = f.edits.accept.filter(g => g !== u.data);
      else if (u.kind === 'add') f.edits.add = f.edits.add.filter(a => a !== u.data); else if (u.kind === 'remove') f.edits.remove = f.edits.remove.filter(g => g !== u.data); else if (u.kind === 'unadd') f.edits.add.push(u.data.a);
      f.n = finalCells(f).length; listFiles(); draw(); showCount();
    }

    // ── everything in the side panel and the bar ──
    el.addEventListener('input', e => {
      const t = e.target;
      if (t.dataset.l) { lv[t.dataset.l] = CloneBio.numfmt.fromInput(t); if (lv.white <= lv.black) { if (t.dataset.l === 'black') lv.black = lv.white - 1; else lv.white = lv.black + 1; } syncLevels(); levelsChanged(); }
      else if (t.dataset.k && t.type === 'range') { st[t.dataset.k] = CloneBio.numfmt.fromInput(t); $('[data-v=' + t.dataset.k + ']').textContent = valueText(t.dataset.k); settingsChanged(); }
      else if (t.dataset.c && t.tagName === 'INPUT') { conc[t.dataset.c] = t.value === '' ? '' : CloneBio.numfmt.fromInput(t); persist(); showCount(); }
      else if (t.dataset.m) { more[t.dataset.m] = t.value; showMore(); }
    });
    el.addEventListener('click', async e => {
      const b = e.target.closest('[data-m-act]'); if (!b) return;
      const f = files[cur], say2 = s => { $('.cc-m-scale').textContent = s; };
      if (b.dataset.mAct === 'scale-file') {
        if (!f || !f.file) { say2('Open a picture first.'); return; }
        try { const r = CB.imagecal.readCalibration(new Uint8Array(await f.file.arrayBuffer())); if (r.umPerPixel) { more.um = String(Number(r.umPerPixel.toPrecision(5))); mv('um').value = more.um; say2('Read from the file (' + r.source.toUpperCase() + '): ' + more.um + ' µm per pixel. Check it against a stage micrometre before relying on it.'); } else say2(r.reason + ' Type the scale or measure a known length.'); } catch (_) { say2('The file could not be read for its scale.'); }
        showMore();
      } else if (b.dataset.mAct === 'scale-draw') {
        if (!f || !pic) { say2('Open a picture first.'); return; }
        if (!(CloneBio.numfmt.num(more.known) > 0)) { say2('Type the known length in micrometres first, then drag a line over it on the picture.'); return; }
        more.measuring = true; say2('Drag across the known length on the picture, left to right; the width of the box is used.');
      }
    });
    el.addEventListener('change', e => {
      const t = e.target;
      if (t.dataset.k === 'preset') { applyPreset(t.value); settingsChanged(); }
      else if (t.dataset.k === 'channel') { st.channel = t.value; settingsChanged(); }
      else if (t.dataset.k === 'shape') { st.shape = t.value; settingsChanged(); }
      else if (t.dataset.k === 'pale') { st.pale = t.checked; settingsChanged(); }
      else if (t.dataset.k === 'basis') { basis = t.value; showCount(); }
      else if (t.dataset.own !== undefined) {              // this picture carries its own settings, or goes back to the shared ones
        const f = files[cur]; if (!f) return;
        if (t.checked) f.own = { st: Object.assign({}, st), lv: Object.assign({}, lv) };
        else { f.own = null; Object.assign(st, shared.st, { show: st.show }); Object.assign(lv, shared.lv); syncControls(); }
        staleChanged(); showCount();
      }
      else if (t.dataset.k === 'show') { st.show = t.value; persist(); draw(); }
      else if (t.dataset.c === 'chamber') { conc.chamber = t.value; const c = CHAMBERS.find(x => x.id === t.value); conc.depth = c && c.depthMm ? c.depthMm : ''; if (c && c.sideMm) conc.side = c.sideMm; syncControls(); persist(); showCount(); }
    });
    el.addEventListener('click', async e => {
      const rm = e.target.closest('[data-rm]'), file = e.target.closest('.cc-file'), b = e.target.closest('[data-a]');
      if (rm) { e.stopPropagation(); removeFile(Number(rm.dataset.rm)); return; }
      if (file && !b) { if (Number(file.dataset.i) !== cur) await show(Number(file.dataset.i)); return; }
      if (!b) return;
      const a = b.dataset.a;
      if (a === 'open') pick();
      else if (a === 'prev') await show((cur - 1 + files.length) % files.length);
      else if (a === 'next') await show((cur + 1) % files.length);
      else if (a === 'zoom-fit') { fitView(); draw(); }
      else if (a === 'zoom-in' || a === 'zoom-out') { view.fit = false; view.zoom = Math.max(0.02, Math.min(8, view.zoom * (a === 'zoom-in' ? 1.4 : 1 / 1.4))); draw(); }
      else if (a === 'count') await run();
      else if (a === 'area') { areaMode = !areaMode; showCount(); }
      else if (a === 'clear-area') { const f = files[cur]; if (f) { f.roi = null; f.n = finalCells(f).length; listFiles(); draw(); showCount(); } }
      else if (a === 'lv-auto') autoLevels();
      else if (a === 'lv-reset') { lv.black = 0; lv.white = 255; lv.gamma = 1; syncLevels(); levelsChanged(); }
      else if (a === 'undo') undoEdit();
      else if (a === 'reset') { const f = files[cur]; if (f) { f.edits = { add: [], remove: [], accept: [], undo: [] }; f.n = finalCells(f).length; listFiles(); draw(); showCount(); } }
      else if (a === 'all') await countAll();
      else if (a === 'csv') await exportCsv();
      else if (a === 'png') await savePng();
    });
    el.addEventListener('keydown', e => { if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'z' && e.target.tagName !== 'INPUT') { e.preventDefault(); undoEdit(); } });
    stage.addEventListener('wheel', e => { if (!(e.ctrlKey || e.metaKey) || !pic) return; e.preventDefault(); view.fit = false; view.zoom = Math.max(0.02, Math.min(8, view.zoom * (e.deltaY < 0 ? 1.15 : 1 / 1.15))); draw(); }, { passive: false });
    function removeFile(i) {
      files.splice(i, 1);
      if (!files.length) { cur = -1; pic = null; draw(); listFiles(); showCount(); return; }
      if (i < cur) cur--; else if (i === cur) { cur = Math.min(cur, files.length - 1); show(cur); return; }
      listFiles(); showCount();
    }
    // choosing files
    const input = document.createElement('input'); input.type = 'file'; input.multiple = true; input.accept = 'image/*,.tif,.tiff'; input.hidden = true; el.appendChild(input);
    function pick() { input.value = ''; input.click(); }
    input.addEventListener('change', () => loadFiles(input.files));
    // dropping files on the tab opens them here, not as gel pictures
    el.addEventListener('dragover', e => { if (e.dataTransfer && [...(e.dataTransfer.types || [])].includes('Files')) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } });
    el.addEventListener('drop', e => { if (!(e.dataTransfer && e.dataTransfer.files.length)) return; e.preventDefault(); e.cloneBioHandled = true; loadFiles(e.dataTransfer.files); });
    stage.addEventListener('click', e => { if (e.target.closest('.cc-empty')) pick(); });

    // ── a whole set of pictures, and what leaves ──
    // Counts every picture, one after another, so the page is never held up for long; the picture on show is counted by the same path as the Count button.
    async function countAll() {
      if (busy || batch || !files.length) return;
      batch = true; updateButtons(); const prog = $('.cc-prog'); let failed = 0;
      for (let i = 0; i < files.length; i++) {
        const f = files[i]; prog.textContent = 'Counting ' + (i + 1) + ' of ' + files.length + '…';
        if (f === files[cur] && pic) { await run(); if (!f.result || f.stale) failed++; }
        else {
          let img; try { img = await decode(f.file); } catch (_) { failed++; continue; }
          const tmp = makeCounter(); tmp.load(img);
          try { const o = engineOptions(f), sig = JSON.stringify(o); f.result = await tmp.analyse(o); f.sig = sig; f.family = presetOf(cfgOf(f).st).family; f.n = finalCells(f).length; } catch (_) { failed++; }
          tmp.destroy();
        }
        staleChanged(); listFiles(); showCount(); await new Promise(r => setTimeout(r, 0));
      }
      batch = false; updateButtons();
      prog.textContent = failed ? 'Done; ' + failed + ' could not be counted.' : 'Done.'; setTimeout(() => { prog.textContent = ''; }, 4000);
    }
    // The table: one row for each picture (with whether it was counted), then the mean, SD and n of the counted ones and the cells per mL from that mean.
    // Nothing is counted for the export; a picture not counted yet is a row that says so.
    async function exportCsv() {
      const ul = volUl(), q = s2 => '"' + String(s2).replace(/"/g, '""') + '"', agg = aggregate();
      const rows = [['picture', 'status', 'count', 'left_out', 'live', 'dead', 'viable_percent', 'dilution', 'squares', 'volume_ul', 'cells_per_ml'].join(',')];
      for (const f of files) {
        if (!f.result) { rows.push([q(f.name), 'not counted', '', '', '', '', '', conc.dilution, conc.squares, ul > 0 ? ul : '', ''].join(',')); continue; }
        const t = totals(f), live = t.live != null ? t.live : '', dead = t.dead != null ? t.dead : '';
        const cr = concOf(t.live != null ? t.live : t.n), cm = cr.error ? '' : Math.round(cr.perMl);
        rows.push([q(f.name), f.stale ? 'counted with other settings' : 'counted', t.n, leftOut(f).length, live, dead, t.live != null && t.n ? (100 * t.live / t.n).toFixed(1) : '', conc.dilution, conc.squares, ul > 0 ? ul : '', cm].join(','));
      }
      if (agg.n) {
        const mr = CB.cellstats.concentrationOfMean(agg, concArgs()), r2 = v => Math.round(v * 100) / 100, mc = mr.error ? '' : Math.round(mr.perMl);
        rows.push([q('mean of ' + agg.n + ' counted pictures'), 'mean', r2(agg.mean), '', '', '', '', conc.dilution, conc.squares, ul > 0 ? ul : '', mc].join(','));
        rows.push([q('standard deviation'), 'sd', agg.sd === null ? '' : r2(agg.sd), '', '', '', '', '', '', '', ''].join(','));
        rows.push([q('pictures counted'), 'n', agg.n, '', '', '', '', '', '', '', ''].join(','));
        if (agg.excluded.length) rows.push([q('not counted: ' + agg.excluded.join('; ')), 'excluded', agg.excluded.length, '', '', '', '', '', '', '', ''].join(','));
      }
      const bytes = new TextEncoder().encode(rows.join('\n') + '\n');
      if (opts && opts.saveCsv) { const r = await opts.saveCsv('cell-counts', bytes); if (r) say('Saved ' + (r.name || 'the table') + '.'); }
    }
    async function savePng() {
      const f = files[cur]; if (!pic || !f) return;
      const c = document.createElement('canvas'); c.width = pic.width; c.height = pic.height; const x = c.getContext('2d');
      x.drawImage(pic.canvas, 0, 0); paintMarks(x, 1, true);
      const blob = await new Promise(res => c.toBlob(res, 'image/png')); if (!blob) return;
      const bytes = new Uint8Array(await blob.arrayBuffer());
      if (opts && opts.saveImage) { const r = await opts.saveImage(cleanName(f.name) + '-counted', bytes); if (r) say('Saved ' + (r.name || 'the picture') + '.'); }
    }

    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(() => { if (el.isConnected && el.offsetParent && pic && view.fit) { fitView(); draw(); } }) : null;
    if (ro) ro.observe(stage);
    applyPreset(st.preset, true); listFiles(); showCount(); draw();
    return { loadFiles, hasImage: () => !!pic, refresh() { if (pic && view.fit) { fitView(); draw(); } }, destroy() { counter.destroy(); if (ro) ro.disconnect(); host.textContent = ''; } };
  }

  V.createCellCounter = createCellCounter;
})(self);
