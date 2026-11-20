// Gel Image Editor: view and edit a gel photograph (TIFF 8/16-bit, PNG, JPEG ...): levels, orientation, crop, lane and band finding with
// intensities, labels and annotations. Each image is a file tab like a sequence: opened from File > Open or a drop, saved with Save / Save As. Written for CloneBio by its author, built on
// two MIT-licensed libraries (UTIF.js for TIFF reading, pako for its zlib inflate): see app/js/vendor/LICENSES.txt and NOTICE.md.
//
//   const t = CloneBio.views.createGelImageTab(host, {
//     chooseImage(name, format) -> Promise<{ path, format } | null>   the Save As window (TIFF, PNG or JPEG)
//     writeImage(path, bytes) -> Promise<{ name, path }>               writes to a path chosen with chooseImage
//     saveBinary(name, bytes, ext) -> Promise                          the band table (CSV)
//     settings() -> { ...Settings > Gel images }     onChange({ dirty, meta, name })     openImage({ name, bytes })  (a pasted picture)
//     chooseFiles()  the empty page was clicked: open the app's file chooser (the picture opens in this tab)
//   });
//   t.loadFile({ name, bytes });  t.save({ askWhere, path }) -> { name, path } | null;  t.isDirty();  t.hasImage();  t.refresh();  t.destroy();
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});

  const TEMPLATE = `


<div class="gi-app">


  <aside class="side">
    <div class="tabs" id="gi-tabs">
      <button class="tab active" data-tab="image"><i data-ic="sliders"></i>Image</button>
      <button class="tab" data-tab="lanes"><i data-ic="lanes"></i>Lanes &amp; bands</button>
      <button class="tab" data-tab="markup"><i data-ic="text"></i>Markup</button>
    </div>
    <div class="panels">

      <!-- IMAGE -->
      <div class="panel active" id="gi-p-image">
        <div class="card">
          <h4>Levels <button class="btn sm" id="gi-auto-levels" title="Set black and white points from the picture"><i data-ic="wand"></i> Auto</button></h4>
          <canvas id="gi-hist" aria-label="Histogram of the picture brightness, with the black and white points" width="300" height="72" title="Drag the two ends to set the black and white points"></canvas>
          <div><div class="row"><label>Black point</label><span class="val" id="gi-v-black">0</span></div><input type="range" id="gi-s-black" aria-label="Black point" min="0" max="1000" value="0"></div>
          <div><div class="row"><label>White point</label><span class="val" id="gi-v-white">100</span></div><input type="range" id="gi-s-white" aria-label="White point" min="0" max="1000" value="1000"></div>
          <div><div class="row"><label>Gamma</label><span class="val" id="gi-v-gamma">1.00</span></div><input type="range" id="gi-s-gamma" aria-label="Gamma" min="20" max="300" value="100"></div>
          <div class="grid c2"><button class="btn" id="gi-b-invert"><i data-ic="invert"></i> Invert</button><button class="btn" id="gi-b-reset-levels"><i data-ic="undo"></i> Reset levels</button></div>
        </div>
        <div class="card">
          <h4>Orientation</h4>
          <div class="grid c2"><button class="btn" id="gi-b-rotl"><i data-ic="rotl"></i> Rotate 90° left</button><button class="btn" id="gi-b-rotr"><i data-ic="rotr"></i> Rotate 90° right</button></div>
          <div><div class="row"><label>Straighten</label><span class="val" id="gi-v-angle">0.0°</span></div><input type="range" id="gi-s-angle" aria-label="Straighten angle" min="-100" max="100" value="0"></div>
          <div class="grid c2"><button class="btn" id="gi-b-level" title="Drag along something that should be horizontal, such as a row of wells or the dye front"><i data-ic="level"></i> Level by line</button><button class="btn primary" id="gi-b-angle-apply" disabled title="Apply the straightening (Enter)">Apply</button></div>
          <p class="note">Level by line, then press Enter to apply. Straighten before detecting lanes.</p>
        </div>
        <div class="card">
          <h4>Crop &amp; original</h4>
          <div class="grid c2"><button class="btn" id="gi-b-crop"><i data-ic="crop"></i> Crop…</button><button class="btn danger" id="gi-b-revert"><i data-ic="undo"></i> Revert image</button></div>
          <p class="note" id="gi-orig-note"></p>
          <details class="more"><summary>Edit log</summary><div class="note" id="gi-editlog"></div></details>
        </div>
        <details class="card adv">
          <summary>Advanced settings</summary>
          <p class="note">How a picture is written when you use Save As.</p>
          <div class="grid c2">
            <div><div class="lbl">Save as</div><select id="gi-x-fmt"><option value="tiff">TIFF</option><option value="png">PNG</option><option value="jpeg">JPEG</option></select></div>
            <div id="gi-x-dpibox"><div class="lbl">Resolution (DPI)</div><input type="number" id="gi-x-dpi" aria-label="Resolution in dots per inch" value="300" min="36" max="2400"></div>
          </div>
          <div id="gi-x-tiffbox"><div class="lbl">TIFF type</div>
            <select id="gi-x-tmode">
              <option value="rgb8">8-bit RGB, as shown</option>
              <option value="g16v">16-bit grey, as shown (no markup)</option>
              <option value="g16r">16-bit grey, the raw data</option>
            </select></div>
          <div class="grid c2" id="gi-x-scalebox">
            <div><div class="lbl">Scale</div><select id="gi-x-scale"><option value="1">1× (native)</option><option value="2">2×</option><option value="3">3×</option><option value="4">4×</option></select></div>
            <div id="gi-x-qbox"><div class="lbl">JPEG quality</div><input type="range" id="gi-x-q" min="50" max="100" value="95"></div>
          </div>
          <div id="gi-x-markbox" class="gi-stack">
            <label class="check"><input type="checkbox" id="gi-x-ann" checked> Include annotations and lane labels</label>
            <label class="check"><input type="checkbox" id="gi-x-lanes"> Include lane outlines and band boxes</label>
            <div class="grid c2"><div><div class="lbl">Extra margin (px)</div><input type="number" id="gi-x-margin" aria-label="Extra margin in pixels" value="0" min="0"></div>
              <div><div class="lbl">Margin colour</div><select id="gi-x-bg"><option value="auto">Match gel</option><option value="#ffffff">White</option><option value="#000000">Black</option><option value="none">Transparent</option></select></div></div>
          </div>
          <p class="note" id="gi-x-info"></p>
        </details>
      </div>

      <!-- LANES -->
      <div class="panel" id="gi-p-lanes">
        <div class="card">
          <div><div class="lbl" style="margin-bottom:3px">Lane count <span class="gi-tip" title="Typing the real number of wells gives the most reliable fit. Leave empty to count them automatically.">?</span></div><input type="number" id="gi-n-lanes" min="0" max="60" placeholder="Auto" style="width:100%;box-sizing:border-box"></div>
          <button class="btn primary" id="gi-b-detect" title="Find the lanes (Auto polarity is read from the picture)"><i data-ic="wand"></i> Detect lanes</button>
          <button class="btn dark" id="gi-b-bands" title="Find the bands in every lane"><i data-ic="band"></i> Detect bands</button>
          <p class="note">Drag a lane to move it, its edges to resize it. Double-click empty gel to add a lane.</p>
        </div>
        <div class="card">
          <h4>Lanes <span id="gi-lane-count" class="val">0</span><span class="sp"></span><button class="btn sm" id="gi-b-addlane" title="Add a lane"><i data-ic="plus"></i> Add</button><button class="btn sm danger" id="gi-b-clearlanes" title="Remove every lane and band (Undo brings them back)"><i data-ic="trash"></i> Clear</button></h4>
          <div class="lanelist" id="gi-lanelist"></div>
          <details class="more">
            <summary>More lane options</summary>
            <div class="grid c2">
              <label class="check"><input type="checkbox" id="gi-c-showlanes" checked> Show lanes</label>
              <label class="check"><input type="checkbox" id="gi-c-showlabels" checked> Show labels</label>
              <label class="check" title="Resizing one lane resizes them all"><input type="checkbox" id="gi-c-linkw" checked> Link widths</label>
              <label class="check" title="Dragging one lane moves them all (or hold Shift)"><input type="checkbox" id="gi-c-group"> Move as group</label>
            </div>
            <div class="grid c2"><button class="btn sm" id="gi-b-even"><i data-ic="even"></i> Even spacing</button><button class="btn sm" id="gi-b-eqw"><i data-ic="eqw"></i> Equal width</button></div>
            <div class="grid c2"><button class="btn sm" id="gi-b-nudge-l"><i data-ic="chevl"></i> Shift all left</button><button class="btn sm" id="gi-b-nudge-r">Shift all right <i data-ic="chevr"></i></button></div>
            <div id="gi-lane-sel-card" class="hidden">
              <div class="lbl" style="margin:2px 0 5px">Selected lane (px)</div>
              <div class="grid c4">
                <div><div class="note">Left</div><input type="number" id="gi-ln-x"></div><div><div class="note">Width</div><input type="number" id="gi-ln-w"></div>
                <div><div class="note">Top</div><input type="number" id="gi-ln-y0"></div><div><div class="note">Bottom</div><input type="number" id="gi-ln-y1"></div>
              </div>
            </div>
          </details>
        </div>
        <div class="card">
          <h4>Lane labels</h4>
          <div class="gi-join"><input type="text" id="gi-t-quick" placeholder="M, WT, 1, 2, 3, …" title="Type labels separated by commas and press Enter"><button class="btn sm" id="gi-b-quick" title="Give the labels to the lanes in order">Apply</button></div>
          <details class="more">
            <summary>Label style</summary>
            <div class="grid c3">
              <div><div class="note">Angle</div><select id="gi-sel-lrot"><option value="0">0°</option><option value="45" selected>45°</option><option value="90">90°</option></select></div>
              <div><div class="note">Size</div><input type="number" id="gi-n-lsize" min="4" max="400"></div>
              <div><div class="note">Colour</div><div class="row"><input type="color" id="gi-c-lcol" value="#000000"><button class="btn sm" id="gi-b-lauto" title="Match background">Auto</button></div></div>
            </div>
          </details>
        </div>
        <div class="card">
          <h4>Bands <button class="btn sm" id="gi-b-profile" title="Show the intensity along a lane"><i data-ic="chart"></i> Profile</button></h4>
          <label class="check"><input type="checkbox" id="gi-c-showbands" checked> Show band boxes</label>
          <label class="check" style="display:none"><input type="checkbox" id="gi-c-base" checked> Subtract background (rolling-ball)</label>
          <details class="more">
            <summary>More band options</summary>
            <div><div class="row"><label title="Higher finds fainter bands">Sensitivity</label><span class="val" id="gi-v-sens">50</span></div><input type="range" id="gi-s-sens" min="0" max="100" value="50"></div>
            <div><div class="row"><label title="How wide a stretch of the lane counts as background. 0 turns background subtraction off.">Background window</label><span class="val" id="gi-v-base">8%</span></div><input type="range" id="gi-s-base" min="0" max="40" value="8"></div>
            <div><div class="note">Background method</div><select id="gi-sel-bg" style="width:100%"><option value="rolling">Rolling baseline (as before)</option><option value="none">None</option><option value="constant">A fixed value</option><option value="ring-median">Median of a frame round the band</option><option value="lane-percentile">Low percentile of the lane outside the bands</option><option value="edge-line">Line between the strips above and below</option></select></div>
            <div id="gi-bg-const" class="hidden"><div class="note">Background value (stored pixel units)</div><input type="number" id="gi-n-bgval" min="0" max="65535" value="0" style="width:100%;box-sizing:border-box"></div>
            <div><div class="note">Camera bit depth (for the saturation check)</div><select id="gi-sel-bits"><option value="0">Stored values (16-bit)</option><option value="14">14-bit</option><option value="12">12-bit</option><option value="10">10-bit</option></select></div>
            <button class="btn sm" id="gi-b-sens" title="Show how much the first band's number moves with the background method">Sensitivity table</button>
            <div id="gi-sens" class="tscroll hidden"></div>
            <p class="note">Drag a band box to move it, its top or bottom edge to resize it, Delete removes it. The Add band tool (B) clicks one in.</p>
          </details>
        </div>
        <div class="card">
          <h4>Size standard <span class="gi-tip" title="Pick the lane that holds the marker and the marker itself. Every band then gets a size, worked out from where it ran between the marker bands.">?</span></h4>
          <div class="grid c2">
            <div><div class="note">Sample</div><select id="gi-sel-skind"><option value="dna">DNA (bp)</option><option value="protein">Protein / Western (kDa)</option></select></div>
            <div><div class="note">Marker lane</div><select id="gi-sel-mlane"></select></div>
          </div>
          <div><div class="note">Marker</div><select id="gi-sel-ladder" style="width:100%"></select></div>
          <div><div class="note">Model</div><select id="gi-sel-model" style="width:100%"><option value="piecewise">Piecewise log-linear (as before)</option><option value="loglinear">One log-linear line</option><option value="poly2">Polynomial, degree 2</option><option value="poly3">Polynomial, degree 3</option></select></div>
          <div id="gi-cal-custom" class="hidden"><div class="note">Sizes, largest first (comma separated)</div><input type="text" id="gi-t-msizes" placeholder="250, 150, 100, 75, 50" style="width:100%;box-sizing:border-box"></div>
          <p class="note" id="gi-cal-note">Detect bands, then choose the marker lane.</p>
        </div>
        <details class="card adv">
          <summary>Normalise and compare</summary>
          <div><div class="note">Normalise to</div><select id="gi-sel-nmode" style="width:100%"><option value="off">Nothing</option><option value="control">A loading control band</option><option value="total">Whole-lane signal (total protein)</option><option value="total-pic">Total protein from a second picture</option></select></div>
          <div id="gi-tp-box" class="hidden">
            <div class="grid c2"><button class="btn sm" id="gi-b-tp" title="Open the picture of the total-protein stain of the same membrane. Its lanes are matched, lane for lane, to the lanes found here.">Open stain picture…</button><button class="btn sm" id="gi-b-tpx" disabled>Remove</button></div>
            <input type="file" id="gi-f-tp" accept="image/*,.tif,.tiff" style="display:none">
            <p class="note" id="gi-tp-note">No second picture. Open the picture of the total-protein stain; it is read for numbers only and never changed.</p>
            <div class="grid c3">
              <div><div class="note">Stain shows as</div><select id="gi-sel-tppol"><option value="auto">Auto</option><option value="dark">Dark on light</option><option value="bright">Light on dark</option></select></div>
              <div><div class="note">Shift across (px)</div><input type="number" id="gi-n-tpdx" step="1" value="0"></div>
              <div><div class="note">Shift down (px)</div><input type="number" id="gi-n-tpdy" step="1" value="0"></div>
            </div>
          </div>
          <div class="grid c2">
            <div><div class="note">Target band #</div><input type="number" id="gi-n-ntarget" min="1" value="1"></div>
            <div id="gi-nctl-box"><div class="note">Control band #</div><input type="number" id="gi-n-nctl" min="1" value="2"></div>
          </div>
          <div><div class="note">Reference lane (the calibrator)</div><select id="gi-sel-nref" style="width:100%"></select></div>
          <div><div class="note">Its value on the first blot (optional, to compare blots)</div><input type="number" id="gi-n-ncal" step="any" style="width:100%;box-sizing:border-box"></div>
          <div><div class="note">Loads for the linear range</div><select id="gi-sel-lmode" style="width:100%"><option value="typed">Typed list, in lane order</option><option value="series">A dilution series across the lanes</option></select></div>
          <div id="gi-load-typed"><div class="note">Load in each lane, in lane order (optional, checks the linear range)</div><input type="text" id="gi-t-nloads" placeholder="1, 2, 4, 8, 16" style="width:100%;box-sizing:border-box"></div>
          <div id="gi-load-series" class="hidden grid c2">
            <div><div class="note">Load in the first lane</div><input type="number" id="gi-n-lfirst" step="any" value="1"></div>
            <div><div class="note">Each lane is this many times the one before (2 = two-fold, 0.5 = halving)</div><input type="number" id="gi-n-lstep" step="any" value="2"></div>
          </div>
          <div><div class="note">Signal of the series</div><select id="gi-sel-lsig" style="width:100%"><option value="band">The target band</option><option value="lane">The whole lane, from the stain picture</option></select></div>
          <p class="note">Whole-lane signal is only as good as the stain. A saturated or uneven control is flagged below the table. With a series, the straight part is picked for you: the widest run of lanes that stays within 15% of a straight line (a convention of this program), leaving out lanes on saturated pixels.</p>
        </details>
        <div class="card">
          <h4>Results</h4>
          <div class="tscroll"><table class="bt"><thead><tr><th>Lane</th><th>#</th><th>Rf</th><th id="gi-th-size">Size</th><th>% lane</th><th>Int. density</th><th id="gi-th-rel" class="hidden">Rel.</th></tr></thead><tbody id="gi-btbody"></tbody></table></div>
          <p class="note">Measured on the stored pixel values. Black point, white point, gamma and invert change only the screen. S marks a band on saturated pixels, L one outside the linear range.</p>
          <p class="note" id="gi-bt-note">Showing the selected lane (or all lanes if none selected).</p>
        </div>
      </div>

      <!-- MARKUP -->
      <div class="panel" id="gi-p-markup">
        <div class="card">
          <h4>Tools</h4>
          <div class="grid c4">
            <button class="btn" data-tool="select" title="Select (V)"><i data-ic="select"></i></button>
            <button class="btn" data-tool="text" title="Text (T)"><i data-ic="text"></i></button>
            <button class="btn" data-tool="arrow" title="Arrow (A)"><i data-ic="arrow"></i></button>
            <button class="btn" data-tool="line" title="Line (L)"><i data-ic="line"></i></button>
            <button class="btn" data-tool="rect" title="Box (R)"><i data-ic="rect"></i></button>
            <button class="btn" data-tool="ellipse" title="Ellipse (O)"><i data-ic="ellipse"></i></button>
            <button class="btn" id="gi-b-ladder" title="Add size marker labels"><i data-ic="ladder"></i></button>
            <button class="btn" id="gi-b-dup" title="Duplicate (Ctrl+D)"><i data-ic="copy"></i></button>
          </div>
          <p class="note" id="gi-mk-hint">Pick a tool, then click or drag on the image. Double-click text to edit it.</p>
        </div>
        <div class="card" id="gi-pr-none"><p class="note">Select an object to edit its style. New objects use the last style you set.</p></div>
        <div class="card" id="gi-pr-color">
          <h4>Colour</h4>
          <div class="swatches" id="gi-swatches"></div>
        </div>
        <div class="card" id="gi-pr-stroke">
          <h4>Stroke</h4>
          <div><div class="row"><label>Width</label><span class="val" id="gi-v-sw">3</span></div><input type="range" id="gi-s-sw" min="1" max="40" value="3"></div>
          <label class="check"><input type="checkbox" id="gi-c-dash"> Dashed</label>
          <div id="gi-pr-head"><div class="lbl" style="margin-bottom:4px">Arrowheads</div><div class="seg" id="gi-seg-head"><button data-v="end">End</button><button data-v="start">Start</button><button data-v="both">Both</button><button data-v="none">None</button></div></div>
        </div>
        <div class="card" id="gi-pr-fill">
          <h4>Fill</h4>
          <div class="row"><label class="check"><input type="checkbox" id="gi-c-fill"> Fill shape</label><input type="color" id="gi-c-fillcol" value="#ffffff"></div>
          <div><div class="row"><label>Opacity</label><span class="val" id="gi-v-fa">30%</span></div><input type="range" id="gi-s-fa" min="5" max="100" value="30"></div>
        </div>
        <div class="card" id="gi-pr-text">
          <h4>Text</h4>
          <div class="grid c2"><div><div class="note">Font</div><select id="gi-sel-font"><option value="sans">Sans</option><option value="serif">Serif</option><option value="mono">Mono</option></select></div>
          <div><div class="note">Size (px)</div><input type="number" id="gi-n-size" min="4" max="600"></div></div>
          <div class="grid c2"><div class="seg" id="gi-seg-style"><button data-k="bold"><b>B</b></button><button data-k="italic"><i>I</i></button></div>
          <div class="seg" id="gi-seg-align"><button data-v="left">L</button><button data-v="center">C</button><button data-v="right">R</button></div></div>
          <div><div class="row"><label>Rotation</label><span class="val" id="gi-v-rot">0°</span></div><input type="range" id="gi-s-rot" min="-180" max="180" value="0">
            <div class="grid c4" style="margin-top:5px"><button class="btn sm" data-rot="0">0°</button><button class="btn sm" data-rot="-45">45°</button><button class="btn sm" data-rot="-90">90°</button><button class="btn sm" data-rot="90">−90°</button></div></div>
          <div><div class="note">Background</div><div class="seg" id="gi-seg-tbg"><button data-v="none">None</button><button data-v="halo">Outline</button><button data-v="box">Box</button></div></div>
        </div>
        <div class="card" id="gi-pr-actions">
          <div class="grid c4"><button class="btn sm" id="gi-b-front" title="Bring to front">Front</button><button class="btn sm" id="gi-b-back" title="Send to back">Back</button><button class="btn sm" id="gi-b-dup2"><i data-ic="copy"></i></button><button class="btn sm danger" id="gi-b-del"><i data-ic="trash"></i></button></div>
        </div>
      </div>
    </div>
  </aside>

  <div class="stage">
    <div class="gi-bar">
      <div class="gi-grp"><button type="button" class="gi-ib" id="gi-btn-undo" title="Undo"><i data-ic="undo"></i></button><button type="button" class="gi-ib" id="gi-btn-redo" title="Redo"><i data-ic="redo"></i></button></div>
      <div class="gi-grp gi-tools" id="gi-rail"><button type="button" class="tool active" data-tool="select" title="Select / move  (V)"><i data-ic="select"></i></button><button type="button" class="tool" data-tool="pan" title="Pan  (H or hold Space)"><i data-ic="pan"></i></button><span class="gi-sep"></span><button type="button" class="tool" data-tool="text" title="Text  (T)"><i data-ic="text"></i></button><button type="button" class="tool" data-tool="arrow" title="Arrow  (A)"><i data-ic="arrow"></i></button><button type="button" class="tool" data-tool="line" title="Line  (L)"><i data-ic="line"></i></button><button type="button" class="tool" data-tool="rect" title="Box  (R)"><i data-ic="rect"></i></button><button type="button" class="tool" data-tool="ellipse" title="Ellipse  (O)"><i data-ic="ellipse"></i></button><span class="gi-sep"></span><button type="button" class="tool" data-tool="band" title="Add band  (B)"><i data-ic="band"></i></button><button type="button" class="tool" data-tool="crop" title="Crop  (C)"><i data-ic="crop"></i></button><button type="button" class="tool" data-tool="level" title="Level: draw along a straight feature"><i data-ic="level"></i></button></div>
      <div class="gi-grp gi-polgrp" title="Whether the bands are darker or lighter than the gel behind them"><span class="gi-lab">Bands</span><select class="gi-sel" id="gi-sel-pol"><option value="auto">Auto</option><option value="bright">Light on dark</option><option value="dark">Dark on light</option></select></div>
      <span class="gi-pill gi-pol" id="gi-pol-note"></span>
      <span class="gi-grow"></span>
      <div class="gi-grp"><button type="button" class="gi-act" id="gi-b-copy" title="Copy the picture as shown, with its markup"><i data-ic="copy"></i> Copy image</button><button type="button" class="gi-act" id="gi-b-csv" title="Save the band table as a CSV file"><i data-ic="chart"></i> Band table</button><button type="button" class="gi-act" id="gi-b-report" title="A report of this measurement: the original file, the settings, everything done to the picture and the bands"><i data-ic="chart"></i> Report</button></div>
    </div>
    <div id="gi-viewport">
      <canvas id="gi-cv" aria-label="The picture being measured, with its lanes and bands marked"></canvas>
      <textarea id="gi-editor" spellcheck="false"></textarea>
      <div class="floatbar hidden" id="gi-cropbar"><span id="gi-crop-info">Crop</span><button class="btn primary sm" id="gi-crop-apply">Apply (Enter)</button><button class="btn sm" id="gi-crop-cancel">Cancel (Esc)</button></div>
      <div class="hint hidden" id="gi-hint"></div>
      <div class="viewctl">
        <button class="btn icon sm" id="gi-z-out" title="Zoom out (-)"><i data-ic="zout"></i></button>
        <span class="z" id="gi-z-lbl">100%</span>
        <button class="btn icon sm" id="gi-z-in" title="Zoom in (+)"><i data-ic="zin"></i></button>
        <button class="btn sm" id="gi-z-fit" title="Fit (0)"><i data-ic="fit"></i> Fit</button>
        <button class="btn sm" id="gi-z-100" title="100% (1)">1:1</button>
      </div>
      <div class="drop" id="gi-drop"><div class="drop-card">
        <i data-ic="upload" style="width:34px;height:34px;color:var(--accent-dark)"></i>
        <div><h3>Drop a gel image here</h3><p>TIFF (8 or 16 bit), PNG, JPEG, WebP or BMP &nbsp;·&nbsp; or open one from File &gt; Open, or paste with Ctrl+V</p></div>
      </div></div>
    </div>
    <div class="profile" id="gi-profile">
      <div class="profile-head"><i data-ic="chart"></i><span id="gi-plbl">Lane profile</span><span class="sp"></span>
        <button class="btn sm icon" id="gi-p-prev" aria-label="Previous lane" title="Previous lane"><i data-ic="chevl"></i></button><button class="btn sm icon" id="gi-p-next" aria-label="Next lane" title="Next lane"><i data-ic="chevr"></i></button>
        <button class="btn sm icon" id="gi-p-close" aria-label="Close the lane profile" title="Close the lane profile"><i data-ic="x"></i></button></div>
      <canvas id="gi-pcv"></canvas>
    </div>
    <footer><span id="gi-st-dim">–</span><span id="gi-st-xy">x: –, y: –</span><span id="gi-st-val"></span><span class="sp"></span><span id="gi-st-lane"></span></footer>
  </div>


</div>



<div id="gi-toast"></div>
`;

  function createGelImageTab(host, options) {
    const A = CB.gelimage, clampN = (v, a, b) => (v < a ? a : v > b ? b : v);
    host.textContent = '';
    const ui = document.createElement('div');
    ui.className = 'gi';
    ui.innerHTML = TEMPLATE;
    host.appendChild(ui);
    const offs = [];
    // keys and paste are heard on the page, but this tab only acts while it is the one showing
    const live = () => ui.isConnected && ui.offsetParent !== null;
    const onDoc = (type, fn) => { document.addEventListener(type, fn); offs.push(() => document.removeEventListener(type, fn)); };
    // a small in-tab question (Electron has no window.prompt)
    function askText(message, value) {
      return new Promise(resolve => {
        const m = document.createElement('div');
        m.className = 'modal open';
        m.innerHTML = '<div class="mcard"><div class="mhead"><span></span></div><input type="text"><div style="display:flex;gap:8px;justify-content:flex-end"><button class="btn">Cancel</button><button class="btn primary">OK</button></div></div>';
        m.querySelector('.mhead span').textContent = message;
        const input = m.querySelector('input'), [no, ok] = m.querySelectorAll('button');
        input.value = value || '';
        const done = v => { m.remove(); resolve(v); };
        no.onclick = () => done(null); ok.onclick = () => done(input.value);
        input.onkeydown = e => { e.stopPropagation(); if (e.key === 'Enter') done(input.value); else if (e.key === 'Escape') done(null); };
        ui.appendChild(m); input.focus(); input.select();
      });
    }
    // saving goes through CloneBio's own save dialog (images, CSV)
    async function saveBlob(blob, name) {
      const bytes = new Uint8Array(await blob.arrayBuffer()), ext = (name.split('.').pop() || 'png').toLowerCase();
      if (!options || !options.saveBinary) throw new Error('Saving is not available here.');
      return options.saveBinary(name, bytes, ext);
    }

const $ = id => ui.querySelector('#gi-' + id);
const clamp = clampN;
const PI = Math.PI;
let _uid = 1; const nid = () => _uid++;
const FONTS = { sans: '-apple-system,"Segoe UI",Roboto,Helvetica,Arial,sans-serif', serif: 'Georgia,"Times New Roman",serif', mono: 'ui-monospace,Menlo,Consolas,monospace' };
const ACCENT = '#98c6c3', ACCENT_D = '#4f8582';
const SWATCHES = ['#ffffff', '#000000', '#ef4444', '#f59e0b', '#22c55e', '#00d5ff', '#3b82f6', '#d946ef', '#98c6c3'];

/* ---------- icons ---------- */
const ICONS = {
  logo: '<path d="M7 3c0 6 10 6 10 12s-10 6-10 6M17 3c0 6-10 6-10 12s10 6 10 6M8.5 7h7M8.5 17h7M10 12h4"/>',
  undo: '<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>',
  redo: '<path d="M15 14l5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>',
  flask: '<path d="M9 3h6M10 3v6L4 20h16L14 9V3"/>',
  open: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  download: '<path d="M12 3v12m0 0l-4-4m4 4l4-4M4 21h16"/>',
  upload: '<path d="M12 15V3m0 0L8 7m4-4l4 4M4 21h16"/>',
  select: '<path d="M5 3l14 8-6.5 1.5L10 19z"/>',
  pan: '<path d="M12 2v20M2 12h20M12 2l-3 3M12 2l3 3M12 22l-3-3M12 22l3-3M2 12l3-3M2 12l3 3M22 12l-3-3M22 12l-3 3"/>',
  text: '<path d="M5 7V5h14v2M12 5v14M9 19h6"/>',
  arrow: '<path d="M5 19L19 5M9 5h10v10"/>',
  line: '<path d="M5 19L19 5"/>',
  rect: '<rect x="4" y="5" width="16" height="14" rx="1"/>',
  ellipse: '<ellipse cx="12" cy="12" rx="9" ry="7"/>',
  band: '<rect x="3" y="9" width="18" height="6" rx="1"/><path d="M12 3v3M12 18v3"/>',
  crop: '<path d="M6 2v14a2 2 0 0 0 2 2h14M18 22V8a2 2 0 0 0-2-2H2"/>',
  level: '<rect x="2" y="9" width="20" height="6" rx="1"/><path d="M7 9v3M12 9v4M17 9v3"/>',
  sliders: '<path d="M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0"/><circle cx="16" cy="6" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="18" cy="18" r="2"/>',
  lanes: '<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M9 3v18M15 3v18"/>',
  zin: '<circle cx="11" cy="11" r="7"/><path d="M21 21l-5-5M11 8v6M8 11h6"/>',
  zout: '<circle cx="11" cy="11" r="7"/><path d="M21 21l-5-5M8 11h6"/>',
  fit: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>',
  x: '<path d="M6 6l12 12M18 6L6 18"/>',
  chart: '<path d="M3 20h18M5 16l4-6 4 3 5-8"/>',
  chevl: '<path d="M15 5l-7 7 7 7"/>', chevr: '<path d="M9 5l7 7-7 7"/>',
  wand: '<path d="M12 3l1.8 4.7L18.5 9.5 13.8 11.3 12 16l-1.8-4.7L5.5 9.5l4.7-1.8zM19 16l.7 1.8 1.8.7-1.8.7L19 21l-.7-1.8-1.8-.7 1.8-.7z"/>',
  invert: '<circle cx="12" cy="12" r="9"/><path d="M12 3v18a9 9 0 0 0 0-18z" fill="currentColor"/>',
  warn: '<path d="M12 3l10 18H2z"/><path d="M12 10v5M12 18h0"/>',
  rotl: '<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/>',
  rotr: '<path d="M21 12a9 9 0 1 1-3-6.7L21 8"/><path d="M21 3v5h-5"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  even: '<path d="M4 4v16M12 4v16M20 4v16"/>',
  eqw: '<path d="M5 8h14M5 16h14M8 5l-3 3 3 3M16 13l3 3-3 3"/>',
  trash: '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>',
  copy: '<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/>',
  ladder: '<path d="M4 6h8M4 11h6M4 16h8M4 21h5M16 4v17"/>',
  eye: '<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>'
};
function ic(n) { return '<svg class="ic" viewBox="0 0 24 24">' + (ICONS[n] || '') + '</svg>'; }
function hydrateIcons(scope) { scope.querySelectorAll('i[data-ic]').forEach(el => { const t = document.createElement('span'); t.style.display = 'inline-flex'; t.innerHTML = ic(el.dataset.ic); const s = t.firstChild; if (el.getAttribute('style')) s.setAttribute('style', el.getAttribute('style')); el.replaceWith(s); }); }
hydrateIcons(ui);

/* ---------- state ---------- */
const S = {
  img: null, orig: null, name: '', autoPol: 'bright',
  invert: false, black: 0, white: 1, gamma: 1, showSat: false,
  zoom: 1, panX: 0, panY: 0, tool: 'select',
  lanes: [], bands: [], annos: [],
  cal: { kind: 'dna', ladder: null, lane: null, custom: '', model: 'piecewise' },
  laneSel: null, bandSel: null, sel: null,
  showLanes: true, showBands: true, showLabels: true, group: false, linkW: true,
  pol: 'auto', sens: 50, basePct: 0.08, doBase: true,
  laneStyle: { rot: 45, size: 0, color: null },
  style: { color: null, width: 0, fill: null, fillAlpha: 0.3, dash: false, head: 'end', size: 0, bold: true, italic: false, font: 'sans', align: 'left', rot: 0, tbg: 'none' },
  angle: 0, crop: null, levelLine: null,
  unit: 1, profLane: null,
  prov: null, log: null, bgMethod: 'rolling', bgValue: 0, camBits: 0, norm: { mode: 'off', target: 1, control: 2, ref: null, calib: '', loads: '', lmode: 'typed', lfirst: '1', lstep: '2', lsig: 'band' }, tp: null
};
let pendingBytes = null, pendingBits = 8;
let undoStack = [], redoStack = [];
let disp = null, dispCtx = null, dispImg = null, dispDirty = true, edgeColor = '#000000', edgeLum = 0;
let profCache = new Map();
let raf = 0;
const mcv = document.createElement('canvas'), mctx = mcv.getContext('2d');

/* ---------- helpers ---------- */
function toast(msg, ms) { const t = $('toast'); t.textContent = msg; t.classList.add('show'); clearTimeout(toast._t); toast._t = setTimeout(() => t.classList.remove('show'), ms || 2600); }
function hexToRgb(h) { h = h.replace('#', ''); if (h.length === 3) h = h.split('').map(c => c + c).join(''); const n = parseInt(h, 16); /* num-ok: a hexadecimal colour code, not typed text */ return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; }
function rgbToHex(r, g, b) { return '#' + [r, g, b].map(v => clamp(Math.round(v), 0, 255).toString(16).padStart(2, '0')).join(''); }
function lum(hex) { const [r, g, b] = hexToRgb(hex); return (0.299 * r + 0.587 * g + 0.114 * b) / 255; }
function contrastOf(hex) { return lum(hex) > 0.55 ? '#000000' : '#ffffff'; }
function inkAuto() { return edgeLum < 0.5 ? '#ffffff' : '#000000'; }
function dist(a, b, c, d) { return Math.hypot(c - a, d - b); }
function cloneJ(o) { return JSON.parse(JSON.stringify(o)); }
function gray() {
  const im = S.img; if (im.gray) return im.gray;
  if (im.nc === 1) return (im.gray = im.data);
  const n = im.w * im.h, g = new Uint16Array(n), d = im.data;
  for (let i = 0; i < n; i++) g[i] = (d[3 * i] * 0.299 + d[3 * i + 1] * 0.587 + d[3 * i + 2] * 0.114);
  return (im.gray = g);
}
function curPol() { return S.pol === 'auto' ? S.autoPol : S.pol; }
function defaults() {
  const u = S.unit;
  return { size: Math.round(16 * u), width: Math.max(2, Math.round(2.5 * u)) };
}

/* ---------- the file tab: unsaved marker, details for the top bar, polarity note ---------- */
function notify() {
  if (!options || !options.onChange) return;
  options.onChange({ dirty: !!S.dirty, meta: S.img ? S.img.w + ' × ' + S.img.h + ' px' + (S.img.nc === 3 ? ' · RGB' : ' · grey') : '' });
}
function markDirty() { if (!S.img || S.loading) return; if (!S.dirty) { S.dirty = true; notify(); } }
function polNote() {
  const n = $('pol-note'); if (!n) return;
  if (!S.img || S.pol !== 'auto') { n.textContent = ''; n.classList.remove('warn'); return; }
  const w = S.autoPol === 'dark' ? 'dark bands on light' : 'light bands on dark', sure = !S.autoInfo || S.autoInfo.conf >= 0.4;
  n.textContent = 'Auto: ' + w + (sure ? '' : ' (not sure: check)'); n.classList.toggle('warn', !sure);
  n.title = 'The bands look like ' + w + (S.autoInfo ? ' (confidence ' + Math.round(S.autoInfo.conf * 100) + '%)' : '') + '. Choose it yourself in the list if that is wrong.';
}
// the starting choices from Settings > Gel images
function applySettings() {
  const st = (options && options.settings && options.settings()) || {};
  if (st.pol) { S.pol = st.pol; $('sel-pol').value = st.pol; }
  if (st.sens != null) { S.sens = +st.sens; $('s-sens').value = S.sens; $('v-sens').textContent = S.sens; }
  if (st.basePct != null) { S.basePct = +st.basePct / 100; $('s-base').value = +st.basePct; $('v-base').textContent = st.basePct + '%'; }
  S.doBase = !(S.basePct <= 0); $('c-base').checked = S.doBase;        // background subtraction is always on; slide the window to 0 to switch it off
  if (st.labelAngle != null) S.laneStyle.rot = +st.labelAngle;
  if (st.saveAs) $('x-fmt').value = st.saveAs;
  if (st.tiff) $('x-tmode').value = st.tiff;
  if (st.dpi) $('x-dpi').value = st.dpi;
  if (st.markup != null) $('x-ann').checked = !!st.markup;
  if (st.outlines != null) $('x-lanes').checked = !!st.outlines;
  polNote(); updateExportUI();
}
function setAutoPol() { S.autoInfo = A.polarityEvidence(gray(), S.img.w, S.img.h); S.autoPol = S.autoInfo.pol; polNote(); }

/* ---------- undo ---------- */
function snap() { return { img: S.img, lanes: cloneJ(S.lanes), bands: cloneJ(S.bands), annos: cloneJ(S.annos), laneSel: S.laneSel, sel: S.sel }; }
function pushUndo() { undoStack.push(snap()); if (undoStack.length > 60) undoStack.shift(); redoStack = []; updateUndoBtns(); markDirty(); }
function restore(s) {
  const changedImg = s.img !== S.img;
  S.img = s.img; S.lanes = cloneJ(s.lanes); S.bands = cloneJ(s.bands); S.annos = cloneJ(s.annos); S.laneSel = s.laneSel; S.sel = s.sel; S.bandSel = null;
  if (changedImg) { dispDirty = true; S.unit = Math.max(1, Math.max(S.img.w, S.img.h) / 800); computeHist(); }
  invalidateProfiles(); fullRefresh();
}
function undo() { if (!undoStack.length) return; redoStack.push(snap()); restore(undoStack.pop()); updateUndoBtns(); markDirty(); }
function redo() { if (!redoStack.length) return; undoStack.push(snap()); restore(redoStack.pop()); updateUndoBtns(); markDirty(); }
function updateUndoBtns() { $('btn-undo').disabled = !undoStack.length; $('btn-redo').disabled = !redoStack.length; }

/* ---------- image loading ---------- */
let capture = null;      // when set, the next decoded picture is handed to this function instead of becoming the blot (the total-protein picture)
function setImage(w, h, nc, data, name, keepOrig) {
  if (capture) { const cb = capture; capture = null; cb(w, h, nc, data, name); return; }
  S.img = { w, h, nc, data, gray: null };
  if (!keepOrig) S.orig = S.img;
  if (!keepOrig) { S.tp = null; if ($('tp-note')) renderTp(); S.prov = null; S.log = CB.blot ? CB.blot.createEditLog() : null; if (pendingBytes && CB.blot) S.prov = CB.blot.provenance(pendingBytes, { name: name, width: w, height: h, bitDepth: pendingBits, channels: nc }); pendingBytes = null; renderOrig(); }
  S.name = name || 'gel';
  S.lanes = []; S.bands = []; S.annos = []; S.laneSel = null; S.bandSel = null; S.sel = null; S.angle = 0; S.crop = null;
  undoStack = []; redoStack = []; updateUndoBtns();
  S.unit = Math.max(1, Math.max(w, h) / 800);
  S.laneStyle.size = 0; S.style.size = 0; S.style.width = 0; S.style.color = null; S.laneStyle.color = null;
  invalidateProfiles(); dispDirty = true;
  S.loading = true; setAutoPol();
  computeHist(); autoLevels(true);
  $('drop').classList.add('hidden');
  $('st-dim').textContent = w + ' × ' + h + ' px';
  $('s-angle').value = 0; updateAngleUI();
  applySettings(); syncLaneStyleUI(); fullRefresh(); fitView(); S.fitted = true;
  S.loading = false; S.dirty = false; notify();
}
function fromCanvas(c, name) {
  const w = c.width, h = c.height, id = c.getContext('2d').getImageData(0, 0, w, h).data, n = w * h;
  let isGrey = true; const step = Math.max(1, Math.floor(n / 20000));
  for (let i = 0; i < n; i += step) { const o = i * 4; if (Math.abs(id[o] - id[o + 1]) > 2 || Math.abs(id[o] - id[o + 2]) > 2) { isGrey = false; break; } }
  let out;
  if (isGrey) { out = new Uint16Array(n); for (let i = 0; i < n; i++) out[i] = id[i * 4] * 257; setImage(w, h, 1, out, name); }
  else { out = new Uint16Array(n * 3); for (let i = 0; i < n; i++) { out[3 * i] = id[4 * i] * 257; out[3 * i + 1] = id[4 * i + 1] * 257; out[3 * i + 2] = id[4 * i + 2] * 257; } setImage(w, h, 3, out, name); }
}
function loadBlobImage(blob, name) {
  // createImageBitmap rather than an <img> on a blob: address, which the page's security policy does not allow
  createImageBitmap(blob).then(bm => { const c = document.createElement('canvas'); c.width = bm.width; c.height = bm.height; c.getContext('2d').drawImage(bm, 0, 0); if (bm.close) bm.close(); fromCanvas(c, name); })
    .catch(() => { capture = null; toast('Could not read that image'); });
}
function decodeTiff(buf, name) {
  const ifds = UTIF.decode(buf); if (!ifds.length) throw new Error('no pages');
  const ifd = ifds[0]; UTIF.decodeImage(buf, ifd, ifds);
  const w = ifd.width, h = ifd.height, n = w * h;
  pendingBits = (ifd.t258 || [8])[0];
  const bps = (ifd.t258 || [8])[0], spp = (ifd.t277 || [1])[0], ph = (ifd.t262 || [1])[0], fmt = (ifd.t339 || [1])[0], d = ifd.data;
  const okLayout = d && (ph === 0 || ph === 1 || ph === 2) && (bps === 8 || bps === 16 || bps === 32) && (spp === 1 || spp === 2 || spp >= 3) && d.length >= n * spp * bps / 8;
  if (!okLayout) { // fallback: 8-bit RGBA conversion
    const rgba = UTIF.toRGBA8(ifd), c = document.createElement('canvas'); c.width = w; c.height = h;
    const cx = c.getContext('2d'), idt = cx.createImageData(w, h); idt.data.set(rgba); cx.putImageData(idt, 0, 0); fromCanvas(c, name); return;
  }
  const nc = spp >= 3 ? 3 : 1, out = new Uint16Array(n * nc), dv = new DataView(d.buffer, d.byteOffset, d.byteLength);
  let mn = Infinity, mx = -Infinity;
  const rd = bps === 8 ? i => d[i] * 257 : bps === 16 ? i => dv.getUint16(i * 2, true) : (fmt === 3 ? i => dv.getFloat32(i * 4, true) : i => dv.getUint32(i * 4, true) / 65537);
  for (let i = 0; i < n; i++) for (let c = 0; c < nc; c++) { const v = rd(i * spp + c); out[i * nc + c] = v; if (fmt === 3 && bps === 32) { if (v < mn) mn = v; if (v > mx) mx = v; } }
  if (fmt === 3 && bps === 32) { const sc = mx > mn ? 65535 / (mx - mn) : 1; for (let i = 0; i < out.length; i++) out[i] = (rd(Math.floor(i / nc) * spp + (i % nc)) - mn) * sc; }
  if (ph === 0) for (let i = 0; i < out.length; i++) out[i] = 65535 - out[i];
  setImage(w, h, nc, out, name);
}
function handleFile(file) {
  if (!file) return;
  const nm = file.name.replace(/\.[^.]+$/, '');
  const r = new FileReader();
  r.onload = e => {
    pendingBytes = new Uint8Array(e.target.result); pendingBits = 8;                 // the original file, hashed when the picture is set
    if (/\.tiff?$/i.test(file.name) || file.type === 'image/tiff') {
      if (typeof UTIF === 'undefined') { toast('TIFF decoder unavailable'); return; }
      try { decodeTiff(e.target.result, nm); } catch (err) { console.error(err); toast('Could not decode this TIFF'); }
    } else loadBlobImage(file, nm);
  };
  r.readAsArrayBuffer(file);
}
/* ---------- original, edit log (spec W1-06, B1) ---------- */
function esc(t) { return String(t).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c])); }
function logOp(op, params) { if (!S.log) return; try { S.log.append(op, params || {}, new Date().toISOString()); } catch (err) { console.error(err); } renderOrig(); }
function renderOrig() {
  if (!$('orig-note')) return;
  const p = S.prov;
  $('orig-note').textContent = p ? 'Original kept: ' + CloneBio.numfmt.format(p.bytes) + ' bytes, SHA-256 ' + p.sha256.slice(0, 12) + '…' : (S.img ? 'The original file was not recorded for this picture.' : '');
  $('orig-note').title = p ? 'SHA-256 ' + p.sha256 : '';
  const es = S.log ? S.log.entries() : [];
  const info = es.length ? CB.blot.integrity(es, { black: S.black, white: S.white, gamma: S.gamma, invert: S.invert }) : null;
  $('editlog').innerHTML = es.length ? es.map(e => esc(e.n + '. ' + e.op + ' (' + e.cls + ')' + (e.at ? ' ' + e.at.slice(0, 19).replace('T', ' ') : ''))).join('<br>') + '<br>' + info.notes.map(esc).join('<br>') + '<br>' + esc(info.figureNote) : 'No steps yet.';
}
/* ---------- levels / display ---------- */
function levelFn(v) {
  let t = (v / 65535 - S.black) / Math.max(1e-4, S.white - S.black);
  t = t < 0 ? 0 : t > 1 ? 1 : t;
  if (S.gamma !== 1) t = Math.pow(t, 1 / S.gamma);
  return S.invert ? 1 - t : t;
}
function computeHist() {
  const st = A.histStats(gray(), S.img.w, S.img.h), gg = gray(); let mx = 0; for (let i = 0; i < gg.length; i++) if (gg[i] > mx) mx = gg[i]; st.max = mx; S.hist = st; drawHist();
}
function autoLevels(silent) {
  const st = S.hist || A.histStats(gray(), S.img.w, S.img.h), n = st.n; let c = 0, lo = 0, hi = 65535;
  const t1 = n * 0.0035, t2 = n * (1 - 0.0035);
  for (let i = 0; i < 4096; i++) { c += st.hist[i]; if (c >= t1) { lo = i * 16; break; } }
  c = 0; for (let i = 0; i < 4096; i++) { c += st.hist[i]; if (c >= t2) { hi = i * 16 + 16; break; } }
  if (hi - lo < 256) hi = lo + 256;
  // keep a little headroom so bands are not clipped
  S.black = clamp(lo / 65535, 0, 1); S.white = clamp(hi / 65535, 0, 1); S.gamma = 1;
  // for bright-on-dark gels, stretch slightly less aggressively on the top
  syncLevelUI(); dispDirty = true; if (!silent) schedule();
}
function ensureDisplay() {
  const im = S.img;
  if (!disp || disp.width !== im.w || disp.height !== im.h) { disp = document.createElement('canvas'); disp.width = im.w; disp.height = im.h; dispCtx = disp.getContext('2d'); dispImg = dispCtx.createImageData(im.w, im.h); dispDirty = true; }
  if (!dispDirty) return;
  const lut = new Uint8Array(65536); for (let v = 0; v < 65536; v++) lut[v] = Math.round(levelFn(v) * 255);
  const d = dispImg.data, s = im.data, n = im.w * im.h, nc = im.nc, sat = [65535, 16383, 4095].includes(S.hist ? S.hist.max : 0) ? S.hist.max : 65535, hs = S.showSat;
  if (nc === 1) for (let i = 0, o = 0; i < n; i++, o += 4) { const v = s[i]; if (hs && v >= sat) { d[o] = 255; d[o + 1] = 40; d[o + 2] = 90; } else { const g = lut[v]; d[o] = g; d[o + 1] = g; d[o + 2] = g; } d[o + 3] = 255; }
  else for (let i = 0, o = 0; i < n; i++, o += 4) { const r = s[3 * i], g = s[3 * i + 1], b = s[3 * i + 2]; if (hs && (r >= sat || g >= sat || b >= sat)) { d[o] = 255; d[o + 1] = 40; d[o + 2] = 90; } else { d[o] = lut[r]; d[o + 1] = lut[g]; d[o + 2] = lut[b]; } d[o + 3] = 255; }
  dispCtx.putImageData(dispImg, 0, 0); dispDirty = false;
  // edge colour (for margins and automatic label ink)
  let r = 0, g = 0, b = 0, c = 0; const w = im.w, h = im.h, k = Math.max(1, Math.floor((w + h) / 120));
  for (let x = 0; x < w; x += k) for (const y of [0, h - 1]) { const o = (y * w + x) * 4; r += d[o]; g += d[o + 1]; b += d[o + 2]; c++; }
  for (let y = 0; y < h; y += k) for (const x of [0, w - 1]) { const o = (y * w + x) * 4; r += d[o]; g += d[o + 1]; b += d[o + 2]; c++; }
  edgeColor = rgbToHex(r / c, g / c, b / c); edgeLum = lum(edgeColor);
  drawHist(); if (!S.laneStyle.color) $('c-lcol').value = inkAuto();
}
function drawHist() {
  const cv = $('hist'), c = cv.getContext('2d'), W = cv.width, H = cv.height; c.clearRect(0, 0, W, H);
  if (!S.hist) return;
  const hist = S.hist.hist, bars = 150, per = 4096 / bars, vals = [];
  let mx = 0; for (let b = 0; b < bars; b++) { let s = 0; for (let i = Math.floor(b * per); i < Math.floor((b + 1) * per); i++) s += hist[i]; const v = Math.log(1 + s); vals.push(v); if (v > mx) mx = v; }
  c.fillStyle = '#9fb8b6'; vals.forEach((v, b) => { const hh = mx ? v / mx * (H - 6) : 0; c.fillRect(b * W / bars, H - hh, Math.ceil(W / bars), hh); });
  const css = getComputedStyle(cv), ink = css.getPropertyValue('--ink').trim() || '#1e293b', acc = css.getPropertyValue('--accent').trim() || '#98c6c3', pan = css.getPropertyValue('--panel').trim() || '#fff';
  c.fillStyle = 'rgba(128,128,128,.3)'; c.fillRect(0, 0, S.black * W, H); c.fillRect(S.white * W, 0, W - S.white * W, H);
  c.strokeStyle = ink; c.lineWidth = 2; c.beginPath(); c.moveTo(S.black * W, 0); c.lineTo(S.black * W, H); c.moveTo(S.white * W, 0); c.lineTo(S.white * W, H); c.stroke();
  // a handle on each end: grab it and drag
  for (const x of [S.black * W, S.white * W]) {
    c.fillStyle = pan; c.strokeStyle = ink; c.lineWidth = 2; c.beginPath(); c.arc(x, H - 9, 6, 0, Math.PI * 2); c.fill(); c.stroke();
    c.fillStyle = acc; c.beginPath(); c.arc(x, H - 9, 2.6, 0, Math.PI * 2); c.fill();
  }
}
{ // dragging the black and white points on the histogram (the sliders move with them)
  const cv = $('hist'); let grab = null;
  const at = e => { const r = cv.getBoundingClientRect(); return clamp((e.clientX - r.left) / r.width, 0, 1); };
  cv.style.cursor = 'ew-resize'; cv.style.touchAction = 'none';
  cv.addEventListener('pointerdown', e => {
    if (!S.img) return; const x = at(e), nb = Math.abs(x - S.black), nw = Math.abs(x - S.white);
    grab = nb <= nw ? 'black' : 'white'; if (S.black === S.white) grab = x < S.black ? 'black' : 'white';
    cv.setPointerCapture(e.pointerId); e.preventDefault(); move(e);
  });
  function move(e) {
    if (!grab) return; const x = at(e);
    if (grab === 'black') S.black = Math.min(x, S.white - 0.005); else S.white = Math.max(x, S.black + 0.005);
    levelsChanged();
  }
  cv.addEventListener('pointermove', e => { if (grab) move(e); });
  const end = e => { grab = null; try { cv.releasePointerCapture(e.pointerId); } catch (_) { /* not captured */ } };
  cv.addEventListener('pointerup', end); cv.addEventListener('pointercancel', end);
}
function syncLevelUI() {
  $('s-black').value = Math.round(S.black * 1000); $('s-white').value = Math.round(S.white * 1000); $('s-gamma').value = Math.round(S.gamma * 100);
  $('v-black').textContent = Math.round(S.black * 100); $('v-white').textContent = Math.round(S.white * 100); $('v-gamma').textContent = S.gamma.toFixed(2);
  $('b-invert').classList.toggle('on', S.invert);
}

/* ---------- view ---------- */
const vp = $('viewport'), cv = $('cv'), ctx = cv.getContext('2d');
function schedule() { if (!raf) raf = requestAnimationFrame(draw); }
function fitView() {
  if (!S.img) return;
  const W = vp.clientWidth, H = vp.clientHeight, m = 70;
  S.zoom = clamp(Math.min((W - m) / S.img.w, (H - m - 20) / S.img.h), 0.02, 8);
  S.panX = (W - S.img.w * S.zoom) / 2; S.panY = (H - S.img.h * S.zoom) / 2 + 12; S.fitted = true; zoomLabel(); schedule();
}
function zoomLabel() { $('z-lbl').textContent = Math.round(S.zoom * 100) + '%'; }
function zoomAt(f, sx, sy) {
  const nz = clamp(S.zoom * f, 0.02, 40); if (sx === undefined) { sx = vp.clientWidth / 2; sy = vp.clientHeight / 2; }
  S.panX = sx - (sx - S.panX) * (nz / S.zoom); S.panY = sy - (sy - S.panY) * (nz / S.zoom); S.zoom = nz; S.fitted = false; zoomLabel(); schedule(); positionEditor();
}
function toImg(e) { const r = cv.getBoundingClientRect(); return { x: (e.clientX - r.left - S.panX) / S.zoom, y: (e.clientY - r.top - S.panY) / S.zoom, sx: e.clientX - r.left, sy: e.clientY - r.top }; }

/* ---------- annotations: geometry ---------- */
function fontStr(a) { return (a.italic ? 'italic ' : '') + (a.bold ? '700 ' : '400 ') + a.size + 'px ' + FONTS[a.font || 'sans']; }
function textBox(a) {
  mctx.font = fontStr(a); const lines = String(a.text || '').split('\n'); let w = 0;
  for (const l of lines) w = Math.max(w, mctx.measureText(l).width);
  return { w: Math.max(w, a.size * 0.6), h: lines.length * a.size * 1.2, lines };
}
function textGeom(a) { const b = textBox(a); return { ...b, cx: a.x + b.w / 2, cy: a.y + b.h / 2 }; }
function rot(px, py, cx, cy, ang) { const c = Math.cos(ang), s = Math.sin(ang), dx = px - cx, dy = py - cy; return [cx + dx * c - dy * s, cy + dx * s + dy * c]; }
function textCorners(a) { const g = textGeom(a), r = (a.rot || 0) * PI / 180, p = a.size * 0.15; return [[a.x - p, a.y - p], [a.x + g.w + p, a.y - p], [a.x + g.w + p, a.y + g.h + p], [a.x - p, a.y + g.h + p]].map(q => rot(q[0], q[1], g.cx, g.cy, r)); }
function annBounds(a) {
  if (a.type === 'text') { const c = textCorners(a), xs = c.map(p => p[0]), ys = c.map(p => p[1]); return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)]; }
  const hw = (a.width || 2) / 2 + (a.type === 'arrow' ? Math.max(8, a.width * 4.5) : 0);
  if (a.type === 'line' || a.type === 'arrow') return [Math.min(a.x1, a.x2) - hw, Math.min(a.y1, a.y2) - hw, Math.max(a.x1, a.x2) + hw, Math.max(a.y1, a.y2) + hw];
  return [a.x - hw, a.y - hw, a.x + a.w + hw, a.y + a.h + hw];
}
function distSeg(px, py, x1, y1, x2, y2) { const dx = x2 - x1, dy = y2 - y1, l2 = dx * dx + dy * dy; let t = l2 ? ((px - x1) * dx + (py - y1) * dy) / l2 : 0; t = clamp(t, 0, 1); return Math.hypot(px - (x1 + t * dx), py - (y1 + t * dy)); }
function hitAnno(a, x, y) {
  const tol = 6 / S.zoom;
  if (a.type === 'text') { const g = textGeom(a), r = rot(x, y, g.cx, g.cy, -(a.rot || 0) * PI / 180), p = a.size * 0.15 + 2 / S.zoom; return r[0] >= a.x - p && r[0] <= a.x + g.w + p && r[1] >= a.y - p && r[1] <= a.y + g.h + p; }
  if (a.type === 'line' || a.type === 'arrow') return distSeg(x, y, a.x1, a.y1, a.x2, a.y2) <= Math.max(tol, a.width / 2 + 3 / S.zoom);
  if (a.type === 'rect') {
    const inx = x >= a.x && x <= a.x + a.w && y >= a.y && y <= a.y + a.h; if (a.fill && inx) return true;
    const t = Math.max(tol, a.width / 2 + 2 / S.zoom); const nearEdge = inx ? (x - a.x < t || a.x + a.w - x < t || y - a.y < t || a.y + a.h - y < t) : (x >= a.x - t && x <= a.x + a.w + t && y >= a.y - t && y <= a.y + a.h + t);
    return nearEdge;
  }
  if (a.type === 'ellipse') {
    const rx = a.w / 2, ry = a.h / 2, cx = a.x + rx, cy = a.y + ry; if (rx < 1 || ry < 1) return false;
    const d = Math.hypot((x - cx) / rx, (y - cy) / ry); if (a.fill && d <= 1) return true;
    const t = Math.max(tol, a.width / 2 + 2 / S.zoom) / Math.min(rx, ry); return Math.abs(d - 1) <= t;
  }
  return false;
}
function handlesOf(a) {
  if (a.type === 'line' || a.type === 'arrow') return [{ id: 'p1', x: a.x1, y: a.y1 }, { id: 'p2', x: a.x2, y: a.y2 }];
  if (a.type === 'rect' || a.type === 'ellipse') { const x = a.x, y = a.y, w = a.w, h = a.h; return [['nw', x, y], ['n', x + w / 2, y], ['ne', x + w, y], ['e', x + w, y + h / 2], ['se', x + w, y + h], ['s', x + w / 2, y + h], ['sw', x, y + h], ['w', x, y + h / 2]].map(q => ({ id: q[0], x: q[1], y: q[2] })); }
  if (a.type === 'text') {
    const c = textCorners(a), g = textGeom(a), r = (a.rot || 0) * PI / 180, top = [(c[0][0] + c[1][0]) / 2, (c[0][1] + c[1][1]) / 2];
    const off = 26 / S.zoom, rp = rot(g.cx, g.cy - g.h / 2 - a.size * 0.15 - off, g.cx, g.cy, r);
    return [{ id: 'nw', x: c[0][0], y: c[0][1] }, { id: 'ne', x: c[1][0], y: c[1][1] }, { id: 'se', x: c[2][0], y: c[2][1] }, { id: 'sw', x: c[3][0], y: c[3][1] }, { id: 'rot', x: rp[0], y: rp[1], top }];
  }
  return [];
}
function normRect(a) { if (a.w < 0) { a.x += a.w; a.w = -a.w; } if (a.h < 0) { a.y += a.h; a.h = -a.h; } }
function getAnno(id) { return S.annos.find(a => a.id === id); }
function newAnno(type, o) {
  const d = defaults(), st = S.style, col = st.color || inkAuto();
  const a = Object.assign({ id: nid(), type, color: col, width: st.width || d.width, dash: st.dash, opacity: 1 }, o);
  if (type === 'arrow') a.head = st.head || 'end';
  if (type === 'rect' || type === 'ellipse') { a.fill = st.fill; a.fillAlpha = st.fillAlpha; }
  if (type === 'text') Object.assign(a, { text: '', size: st.size || d.size, bold: st.bold, italic: st.italic, font: st.font, align: st.align, rot: st.rot || 0, tbg: st.tbg });
  return a;
}

/* ---------- drawing markup (shared by view + export) ---------- */
function drawArrowHead(c, x, y, ang, len, wd) {
  c.beginPath(); c.moveTo(x, y); c.lineTo(x - len * Math.cos(ang) + wd * Math.sin(ang), y - len * Math.sin(ang) - wd * Math.cos(ang));
  c.lineTo(x - len * Math.cos(ang) - wd * Math.sin(ang), y - len * Math.sin(ang) + wd * Math.cos(ang)); c.closePath(); c.fill();
}
function drawTextBlock(c, o) { // o: {text,size,font,bold,italic,color,align,tbg,rot,x,y} ; x,y top-left of unrotated box
  const a = o, g = textGeom(a); if (!g.lines.length) return;
  c.save(); c.translate(g.cx, g.cy); c.rotate((a.rot || 0) * PI / 180);
  c.font = fontStr(a); c.textBaseline = 'middle'; c.lineJoin = 'round';
  const lh = a.size * 1.2, ink = a.color, opp = contrastOf(ink);
  if (a.tbg === 'box') { c.fillStyle = opp; c.globalAlpha = 0.72; const p = a.size * 0.18; c.beginPath(); c.roundRect ? c.roundRect(-g.w / 2 - p, -g.h / 2 - p * 0.4, g.w + 2 * p, g.h + p * 0.8, a.size * 0.18) : c.rect(-g.w / 2 - p, -g.h / 2 - p * 0.4, g.w + 2 * p, g.h + p * 0.8); c.fill(); c.globalAlpha = a.opacity == null ? 1 : a.opacity; }
  g.lines.forEach((ln, i) => {
    const w = c.measureText(ln).width; let x = -g.w / 2; if (a.align === 'center') x = -w / 2; else if (a.align === 'right') x = g.w / 2 - w;
    const y = -g.h / 2 + lh * i + lh / 2;
    if (a.tbg === 'halo') { c.strokeStyle = opp; c.lineWidth = Math.max(2, a.size * 0.22); c.strokeText(ln, x, y); }
    c.fillStyle = ink; c.fillText(ln, x, y);
  });
  c.restore();
}
function drawAnno(c, a) {
  c.save(); c.globalAlpha = a.opacity == null ? 1 : a.opacity;
  if (a.type === 'text') drawTextBlock(c, a);
  else {
    c.strokeStyle = a.color; c.fillStyle = a.color; c.lineWidth = a.width; c.lineCap = 'round'; c.lineJoin = 'round';
    if (a.dash) c.setLineDash([a.width * 3, a.width * 2.2]);
    if (a.type === 'line' || a.type === 'arrow') {
      let x1 = a.x1, y1 = a.y1, x2 = a.x2, y2 = a.y2; const ang = Math.atan2(y2 - y1, x2 - x1), hl = Math.max(8, a.width * 4.5), hw = hl * 0.42;
      const len = Math.hypot(x2 - x1, y2 - y1), h = a.head;
      if (a.type === 'arrow' && len > hl * 0.8) { if (h === 'end' || h === 'both') { x2 -= Math.cos(ang) * hl * 0.85; y2 -= Math.sin(ang) * hl * 0.85; } if (h === 'start' || h === 'both') { x1 += Math.cos(ang) * hl * 0.85; y1 += Math.sin(ang) * hl * 0.85; } }
      c.beginPath(); c.moveTo(x1, y1); c.lineTo(x2, y2); c.stroke(); c.setLineDash([]);
      if (a.type === 'arrow' && len > hl * 0.8) { if (h === 'end' || h === 'both') drawArrowHead(c, a.x2, a.y2, ang, hl, hw); if (h === 'start' || h === 'both') drawArrowHead(c, a.x1, a.y1, ang + PI, hl, hw); }
    } else {
      c.beginPath(); if (a.type === 'rect') c.rect(a.x, a.y, a.w, a.h); else c.ellipse(a.x + a.w / 2, a.y + a.h / 2, Math.abs(a.w / 2), Math.abs(a.h / 2), 0, 0, PI * 2);
      if (a.fill) { c.save(); c.globalAlpha *= a.fillAlpha == null ? 0.3 : a.fillAlpha; c.fillStyle = a.fill; c.fill(); c.restore(); }
      c.stroke();
    }
  }
  c.restore();
}
function laneLabelStyle() {
  const d = defaults(), ls = S.laneStyle;
  return { size: ls.size || d.size, rot: ls.rot, color: ls.color || inkAuto() };
}
function laneLabelItems() {
  if (!S.lanes.length) return [];
  const ls = laneLabelStyle(), top = Math.min(...S.lanes.map(l => l.y0)), gap = ls.size * 0.45, out = [];
  for (const l of S.lanes) {
    if (!l.label) continue;
    const a = { text: l.label, size: ls.size, bold: true, italic: false, font: 'sans', color: ls.color, align: 'left', tbg: 'none', rot: 0, x: 0, y: 0, opacity: 1 };
    const g = textBox(a); out.push({ lane: l, a, g, cx: l.x + l.w / 2, y: top - gap, rot: ls.rot });
  }
  return out;
}
function drawLaneLabels(c, skipId) {
  for (const it of laneLabelItems()) {
    if (it.lane.id === skipId) continue;
    const { a, g, cx, y, rot: r } = it; c.save(); c.translate(cx, y); c.rotate(-r * PI / 180); c.font = fontStr(a); c.fillStyle = a.color; c.textBaseline = 'middle';
    if (r === 0) { c.textAlign = 'center'; c.fillText(a.text, 0, -a.size * 0.6); } else { c.textAlign = 'left'; c.fillText(a.text, 0, 0); }
    c.restore();
  }
}
function laneLabelBounds() {
  const out = [];
  for (const it of laneLabelItems()) { const r = it.rot * PI / 180, w = it.g.w, h = it.a.size * 1.2; const pts = it.rot === 0 ? [[-w / 2, -h - it.a.size * 0.1], [w / 2, -it.a.size * 0.1]] : [[0, -h / 2], [w, h / 2]]; const cs = [[pts[0][0], pts[0][1]], [pts[1][0], pts[0][1]], [pts[1][0], pts[1][1]], [pts[0][0], pts[1][1]]].map(p => [it.cx + p[0] * Math.cos(r) + p[1] * Math.sin(r), it.y - p[0] * Math.sin(r) + p[1] * Math.cos(r)]); out.push([Math.min(...cs.map(p => p[0])), Math.min(...cs.map(p => p[1])), Math.max(...cs.map(p => p[0])), Math.max(...cs.map(p => p[1]))]); }
  return out;
}
function drawMarkup(c, opts) {
  opts = opts || {};
  if (S.showLabels) drawLaneLabels(c, opts.skipLane);
  for (const a of S.annos) { if (a.id === opts.skipAnno) continue; drawAnno(c, a); }
}

/* ---------- drawing UI overlays ---------- */
function rrect(c, x, y, w, h, r) { c.beginPath(); c.moveTo(x + r, y); c.arcTo(x + w, y, x + w, y + h, r); c.arcTo(x + w, y + h, x, y + h, r); c.arcTo(x, y + h, x, y, r); c.arcTo(x, y, x + w, y, r); c.closePath(); }
function laneOrder() { return S.lanes.slice().sort((a, b) => a.x - b.x); }
function laneIndex(l) { return laneOrder().indexOf(l) + 1; }
function drawLaneUI(c, forExport) {
  const u = 1 / S.zoom, order = laneOrder();
  order.forEach((l, i) => {
    const sel = l.id === S.laneSel;
    c.fillStyle = sel ? 'rgba(152,198,195,.30)' : 'rgba(152,198,195,.14)'; c.fillRect(l.x, l.y0, l.w, l.y1 - l.y0);
    c.strokeStyle = sel ? '#2f6f6b' : 'rgba(79,133,130,.95)'; c.lineWidth = (sel ? 2 : 1.2) * (forExport ? S.unit : u); c.setLineDash(sel ? [] : [5 * (forExport ? S.unit : u), 4 * (forExport ? S.unit : u)]); c.strokeRect(l.x, l.y0, l.w, l.y1 - l.y0); c.setLineDash([]);
    if (forExport) return;
    const ph = 19 * u, pw = Math.max(26 * u, Math.min(l.w, 90 * u));
    c.fillStyle = sel ? '#2f6f6b' : 'rgba(79,133,130,.92)'; rrect(c, l.x + l.w / 2 - pw / 2, l.y0 + 3 * u, pw, ph, 5 * u); c.fill();
    c.fillStyle = '#fff'; c.font = '700 ' + 11 * u + 'px ' + FONTS.sans; c.textAlign = 'center'; c.textBaseline = 'middle';
    let t = String(i + 1); c.fillText(t, l.x + l.w / 2, l.y0 + 3 * u + ph / 2 + 0.5 * u);
    if (sel) {
      c.fillStyle = '#fff'; c.strokeStyle = '#2f6f6b'; c.lineWidth = 1.5 * u; const hs = 4.5 * u;
      for (const p of [[l.x, (l.y0 + l.y1) / 2], [l.x + l.w, (l.y0 + l.y1) / 2], [l.x + l.w / 2, l.y1], [l.x + l.w / 2, l.y0 + 3 * u + ph + 8 * u]]) { c.beginPath(); c.rect(p[0] - hs, p[1] - hs, hs * 2, hs * 2); c.fill(); c.stroke(); }
    }
  });
}
function drawBandUI(c, forExport) {
  const u = forExport ? S.unit : 1 / S.zoom;
  for (const b of S.bands) {
    const l = S.lanes.find(q => q.id === b.laneId); if (!l) continue; const sel = b.id === S.bandSel;
    c.fillStyle = sel ? 'rgba(232,89,12,.28)' : 'rgba(232,89,12,.12)'; c.fillRect(l.x, b.y0, l.w, b.y1 - b.y0);
    c.strokeStyle = sel ? '#c2410c' : '#e8590c'; c.lineWidth = (sel ? 2 : 1.2) * u; c.strokeRect(l.x, b.y0, l.w, b.y1 - b.y0);
    c.beginPath(); c.moveTo(l.x - 4 * u, b.yc); c.lineTo(l.x, b.yc); c.moveTo(l.x + l.w, b.yc); c.lineTo(l.x + l.w + 4 * u, b.yc); c.stroke();
  }
}
function drawSelection(c) {
  const a = getAnno(S.sel); if (!a) return; const u = 1 / S.zoom;
  c.save(); c.strokeStyle = '#2f6f6b'; c.fillStyle = '#fff'; c.lineWidth = 1.5 * u;
  if (a.type === 'text') { const cs = textCorners(a); c.setLineDash([4 * u, 3 * u]); c.beginPath(); cs.forEach((p, i) => i ? c.lineTo(p[0], p[1]) : c.moveTo(p[0], p[1])); c.closePath(); c.stroke(); c.setLineDash([]); const hs = handlesOf(a), rp = hs.find(h => h.id === 'rot'); c.beginPath(); c.moveTo(rp.top[0], rp.top[1]); c.lineTo(rp.x, rp.y); c.stroke(); }
  else if (a.type === 'rect' || a.type === 'ellipse') { c.setLineDash([4 * u, 3 * u]); c.strokeRect(a.x, a.y, a.w, a.h); c.setLineDash([]); }
  else { c.setLineDash([4 * u, 3 * u]); c.beginPath(); c.moveTo(a.x1, a.y1); c.lineTo(a.x2, a.y2); c.stroke(); c.setLineDash([]); }
  const hr = 5 * u;
  for (const h of handlesOf(a)) { c.beginPath(); if (h.id === 'rot' || h.id === 'p1' || h.id === 'p2') c.arc(h.x, h.y, hr, 0, PI * 2); else c.rect(h.x - hr * 0.85, h.y - hr * 0.85, hr * 1.7, hr * 1.7); c.fill(); c.stroke(); }
  c.restore();
}
function drawCropUI(c) {
  const r = S.crop, u = 1 / S.zoom; if (!r || !S.img) return; const W = S.img.w, H = S.img.h;
  c.save(); c.fillStyle = 'rgba(15,23,42,.55)'; c.beginPath(); c.rect(0, 0, W, H); c.rect(r.x, r.y, r.w, r.h); c.fill('evenodd');
  c.strokeStyle = '#fff'; c.lineWidth = 1.5 * u; c.strokeRect(r.x, r.y, r.w, r.h);
  c.strokeStyle = 'rgba(255,255,255,.5)'; c.lineWidth = u; c.beginPath(); for (let i = 1; i < 3; i++) { c.moveTo(r.x + r.w * i / 3, r.y); c.lineTo(r.x + r.w * i / 3, r.y + r.h); c.moveTo(r.x, r.y + r.h * i / 3); c.lineTo(r.x + r.w, r.y + r.h * i / 3); } c.stroke();
  c.fillStyle = '#fff'; c.strokeStyle = '#2f6f6b'; const hs = 5 * u; for (const h of cropHandles()) { c.beginPath(); c.rect(h.x - hs, h.y - hs, hs * 2, hs * 2); c.fill(); c.stroke(); }
  c.restore();
}
function cropHandles() { const r = S.crop; if (!r) return []; const x = r.x, y = r.y, w = r.w, h = r.h; return [['nw', x, y], ['n', x + w / 2, y], ['ne', x + w, y], ['e', x + w, y + h / 2], ['se', x + w, y + h], ['s', x + w / 2, y + h], ['sw', x, y + h], ['w', x, y + h / 2]].map(q => ({ id: q[0], x: q[1], y: q[2] })); }

function draw() {
  raf = 0; const dpr = window.devicePixelRatio || 1, W = vp.clientWidth, H = vp.clientHeight;
  if (cv.width !== Math.round(W * dpr) || cv.height !== Math.round(H * dpr)) { cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr); }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0); ctx.clearRect(0, 0, W, H);
  if (!S.img) return; ensureDisplay();
  const w = S.img.w, h = S.img.h;
  ctx.save(); ctx.translate(S.panX, S.panY); ctx.scale(S.zoom, S.zoom);
  ctx.shadowColor = 'rgba(15,23,42,.3)'; ctx.shadowBlur = 20; ctx.fillStyle = edgeColor; ctx.fillRect(0, 0, w, h); ctx.shadowColor = 'transparent'; ctx.shadowBlur = 0;
  ctx.imageSmoothingEnabled = S.zoom < 3; ctx.imageSmoothingQuality = 'high';
  if (S.angle) { ctx.save(); ctx.beginPath(); ctx.rect(0, 0, w, h); ctx.clip(); ctx.translate(w / 2, h / 2); ctx.rotate(S.angle * PI / 180); ctx.drawImage(disp, -w / 2, -h / 2); ctx.restore(); }
  else ctx.drawImage(disp, 0, 0);
  if (S.showLanes && S.lanes.length) drawLaneUI(ctx);
  if (S.showBands && S.bands.length) drawBandUI(ctx);
  drawMarkup(ctx, { skipAnno: editing && editing.kind === 'anno' ? editing.id : null, skipLane: editing && editing.kind === 'lane' ? editing.id : null });
  drawSelection(ctx);
  if (S.crop) drawCropUI(ctx);
  if (S.levelLine) { const l = S.levelLine; ctx.strokeStyle = '#ff3b6b'; ctx.lineWidth = 2 / S.zoom; ctx.beginPath(); ctx.moveTo(l.x1, l.y1); ctx.lineTo(l.x2, l.y2); ctx.stroke(); }
  if (drag && drag.type === 'draw' && drag.anno) { /* live preview already in annos */ }
  ctx.restore();
  if (drag && drag.marquee) { }
}

/* ---------- lanes & bands ---------- */
function invalidateProfiles() { profCache.clear(); }
function getProf(l) {
  const sig = [l.x, l.w, l.y0, l.y1, S.basePct, S.doBase, curPol()].join('|'), c = profCache.get(l.id);
  if (c && c.sig === sig) return c.p;
  const p = A.prepProfile(A.laneProfile(gray(), S.img.w, S.img.h, curPol(), l), S.basePct, S.doBase);
  profCache.set(l.id, { sig, p }); return p;
}
function defaultLaneY() { if (S.lanes.length) return [S.lanes[0].y0, S.lanes[0].y1]; return [Math.round(S.img.h * 0.08), Math.round(S.img.h * 0.94)]; }
function medianLaneW() { return S.lanes.length ? Math.round(A.median(S.lanes.map(l => l.w))) : Math.round(S.img.w / 14); }
function detectLanesAction() {
  if (!S.img) return;
  const N = CloneBio.numfmt.intFromInput($('n-lanes')) || 0; S.pol = $('sel-pol').value;
  pushUndo(); logOp('detect-lanes', { count: N });
  let res; try { res = A.detectLanesRobust(gray(), S.img.w, S.img.h, S.pol, N); } catch (err) { console.error(err); undoStack.pop(); updateUndoBtns(); toast('Lane detection failed: ' + err.message, 6000); return; }
  if (!res.lanes.length) { undoStack.pop(); updateUndoBtns(); toast('No lanes found — add them manually with double-click, or set the lane count'); return; }
  const old = laneOrder();
  S.lanes = res.lanes.map((l, i) => ({ id: nid(), x: l.x, w: l.w, y0: res.y0, y1: res.y1, label: old[i] && old.length === res.lanes.length ? old[i].label : '' }));
  S.bands = []; S.bandSel = null; S.laneSel = null; invalidateProfiles();
  if (!N) $('n-lanes').value = '';
  if (S.pol === 'auto') { S.autoPol = res.pol; if (S.img.featPol !== res.pol) S.img.feat = null; polNote(); }
  fullRefresh();
  // the lanes lean: offer the correction (the Straighten slider is set to it, nothing is applied until Apply)
  let lean = '';
  if (Math.abs(res.angle || 0) >= 1) { S.angle = clamp(-res.angle, -10, 10); $('s-angle').value = Math.round(S.angle * 10); updateAngleUI(); schedule(); lean = ' The lanes lean about ' + Math.abs(res.angle).toFixed(1) + '°: Image > Straighten > Apply would level them.'; }
  toast('Found ' + res.n + (res.n === 1 ? ' lane.' : ' lanes.') + lean, lean ? 7000 : 2600);
}
function recomputeBand(b) {
  const l = S.lanes.find(q => q.id === b.laneId); if (!l) return;
  const p = getProf(l); b.y0 = clamp(b.y0, l.y0, l.y1 - 3); b.y1 = clamp(b.y1, b.y0 + 3, l.y1);
  const st = A.bandStats(p, b.y0, b.y1); b.peak = st.peak; b.area = st.area; b.yc = st.yc;
  quantExtras(b, l);
}
function bandRect(b, l) {
  const w = S.img.w, h = S.img.h, x0 = clamp(Math.round(l.x + l.w * 0.2), 0, w - 1), x1 = clamp(Math.round(l.x + l.w * 0.8), x0 + 1, w);
  const y0 = clamp(Math.round(b.y0), 0, h - 1), y1 = clamp(Math.round(b.y1), y0 + 1, h);
  return { x0, y0, x1, y1 };
}
function bgSpec() { return S.bgMethod === 'constant' ? { method: 'constant', value: S.bgValue } : { method: S.bgMethod }; }
// saturation is always checked; a background other than the rolling baseline replaces the band's number with the core module's (stored values only)
function quantExtras(b, l) {
  const Q = CB.blot; if (!Q || !S.img) return; b.sat = null; b.net = undefined; b.qerr = null;
  try {
    const w = S.img.w, h = S.img.h, raw = gray(), rect = bandRect(b, l), bits = S.camBits || 16;
    b.sat = Q.saturation(raw, rect, { width: w, height: h, polarity: curPol(), bitDepth: bits });
    if (S.bgMethod !== 'rolling') {
      const others = S.bands.filter(q => q.id !== b.id && q.laneId === l.id).map(q => bandRect(q, l));
      const x0 = rect.x0, x1 = rect.x1, r = Q.quantify(raw, w, h, rect, { polarity: curPol(), bitDepth: bits, background: bgSpec(), others, lane: { x0, x1, y0: Math.round(l.y0), y1: Math.round(l.y1) }, provenance: S.prov, log: S.log });
      b.net = r.netSum; b.area = r.netSum; b.neg = r.negativePixels;
    }
  } catch (err) { b.qerr = err.message; }
}
function updatePcts() {
  for (const l of S.lanes) { const bs = S.bands.filter(b => b.laneId === l.id), tot = bs.reduce((s, b) => s + Math.max(0, b.area), 0); bs.forEach(b => b.pct = tot > 0 ? Math.max(0, b.area) / tot * 100 : 0); }
}
// the thin-feature map of the image (bands, wells), made once per image and polarity
function features() { const im = S.img, pol = curPol(); if (!im.feat || im.featPol !== pol) { im.feat = A.features(gray(), im.w, im.h, pol); im.featPol = pol; } return im.feat; }
function detectBandsAction() {
  if (!S.img) return; if (!S.lanes.length) { toast('Detect or add lanes first'); return; }
  pushUndo(); logOp('detect-bands', { sensitivity: S.sens }); let lanes, res; try { lanes = laneOrder(); res = A.findBandsT(lanes.map(getProf), S.sens, features()); } catch (err) { console.error(err); undoStack.pop(); updateUndoBtns(); toast('Band detection failed: ' + err.message, 6000); return; }
  S.bands = []; lanes.forEach((l, i) => res[i].forEach(b => S.bands.push({ id: nid(), laneId: l.id, y0: b.y0, y1: b.y1, yc: b.yc, peak: b.peak, area: b.area, pct: 0 })));
  S.bands.forEach(recomputeBand); updatePcts(); S.bandSel = null; fullRefresh(); toast(S.bands.length + ' bands found. Drag, resize or delete to correct them.');
}
function laneChanged(ids) {
  invalidateProfiles(); const set = new Set(ids);
  S.bands.forEach(b => { if (set.has(b.laneId)) recomputeBand(b); }); updatePcts();
}
function evenSpacing() {
  const o = laneOrder(); if (o.length < 3) return; pushUndo();
  const c0 = o[0].x + o[0].w / 2, c1 = o[o.length - 1].x + o[o.length - 1].w / 2, step = (c1 - c0) / (o.length - 1);
  o.forEach((l, i) => { l.x = Math.round(c0 + i * step - l.w / 2); }); laneChanged(S.lanes.map(l => l.id)); fullRefresh();
}
function equalWidth() {
  if (!S.lanes.length) return; pushUndo(); const w = medianLaneW();
  S.lanes.forEach(l => { const c = l.x + l.w / 2; l.w = w; l.x = Math.round(c - w / 2); }); laneChanged(S.lanes.map(l => l.id)); fullRefresh();
}
function addLane(cx) {
  if (!S.img) return; pushUndo(); const [y0, y1] = defaultLaneY(), w = medianLaneW();
  if (cx === undefined) { const o = laneOrder(), last = o[o.length - 1]; cx = last ? last.x + last.w + (o.length > 1 ? (last.x - o[o.length - 2].x) - last.w : w * 0.3) + w / 2 : S.img.w / 2; }
  const l = { id: nid(), x: Math.round(clamp(cx - w / 2, 0, S.img.w - w)), w, y0, y1, label: '' };
  S.lanes.push(l); S.laneSel = l.id; S.sel = null; S.bandSel = null; invalidateProfiles(); fullRefresh();
}
function deleteLane(id) {
  pushUndo(); S.lanes = S.lanes.filter(l => l.id !== id); S.bands = S.bands.filter(b => b.laneId !== id); if (S.laneSel === id) S.laneSel = null; invalidateProfiles(); fullRefresh();
}
function nudgeAll(dx) { if (!S.lanes.length) return; pushUndo(); S.lanes.forEach(l => l.x = clamp(l.x + dx, 0, S.img.w - l.w)); laneChanged(S.lanes.map(l => l.id)); fullRefresh(); }

/* ---------- hit testing ---------- */
function hitTest(p) {
  const z = S.zoom, tolPx = 7;
  const sa = getAnno(S.sel);
  if (sa) for (const h of handlesOf(sa)) if (dist(p.sx, p.sy, S.panX + h.x * z, S.panY + h.y * z) <= 9) return { kind: 'ahandle', id: h.id, a: sa };
  for (let i = S.annos.length - 1; i >= 0; i--) if (hitAnno(S.annos[i], p.x, p.y)) return { kind: 'anno', a: S.annos[i] };
  if (S.showLanes) {
    let best = null, bd = 1e9;
    for (const l of S.lanes) {
      const tol = Math.min(tolPx, Math.max(2.5, l.w * z * 0.22)) / z, inY = p.y >= l.y0 - tol && p.y <= l.y1 + tol, inX = p.x >= l.x - tol && p.x <= l.x + l.w + tol;
      const cand = [];
      if (inY) { cand.push(['lane-l', Math.abs(p.x - l.x)], ['lane-r', Math.abs(p.x - l.x - l.w)]); }
      if (inX) { cand.push(['lane-t', Math.abs(p.y - l.y0)], ['lane-b', Math.abs(p.y - l.y1)]); }
      for (const [k, d] of cand) if (d <= tol && d < bd) { bd = d; best = { kind: k, lane: l }; }
    }
    if (best) return best;
  }
  if (S.showLanes) { for (const l of S.lanes) if (p.x >= l.x && p.x <= l.x + l.w && p.y >= l.y0 && p.y <= l.y0 + 24 / z) return { kind: 'lane', lane: l }; }
  if (S.showBands) {
    const tol = 5 / z;
    for (const b of S.bands) { const l = S.lanes.find(q => q.id === b.laneId); if (!l || p.x < l.x || p.x > l.x + l.w) continue; if (Math.abs(p.y - b.y0) <= tol) return { kind: 'band-t', band: b, lane: l }; if (Math.abs(p.y - b.y1) <= tol) return { kind: 'band-b', band: b, lane: l }; }
    for (const b of S.bands) { const l = S.lanes.find(q => q.id === b.laneId); if (l && p.x >= l.x && p.x <= l.x + l.w && p.y >= b.y0 && p.y <= b.y1) return { kind: 'band', band: b, lane: l }; }
  }
  if (S.showLanes) { for (let i = S.lanes.length - 1; i >= 0; i--) { const l = S.lanes[i]; if (p.x >= l.x && p.x <= l.x + l.w && p.y >= l.y0 && p.y <= l.y1) return { kind: 'lane', lane: l }; } }
  return null;
}
function cursorFor(h) {
  if (!h) return 'default';
  switch (h.kind) {
    case 'ahandle': return h.id === 'rot' ? 'grab' : (h.id === 'n' || h.id === 's') ? 'ns-resize' : (h.id === 'e' || h.id === 'w') ? 'ew-resize' : (h.id === 'nw' || h.id === 'se') ? 'nwse-resize' : (h.id === 'ne' || h.id === 'sw') ? 'nesw-resize' : 'crosshair';
    case 'anno': case 'lane': case 'band': return 'move';
    case 'lane-l': case 'lane-r': return 'ew-resize';
    case 'lane-t': case 'lane-b': case 'band-t': case 'band-b': return 'ns-resize';
  }
  return 'default';
}

/* ---------- pointer interactions ---------- */
let drag = null, spaceDown = false, editing = null;
function selectAnno(id) { S.sel = id; if (id) { S.laneSel = null; S.bandSel = null; } syncMarkupUI(); renderObjList(); renderLaneList(); renderBandTable(); schedule(); }
function selectLane(id) { S.laneSel = id; if (id) { S.sel = null; } S.bandSel = null; syncMarkupUI(); renderLaneList(); renderObjList(); renderBandTable(); schedule(); }
function selectBand(b) { S.bandSel = b ? b.id : null; if (b) { S.laneSel = b.laneId; S.sel = null; } renderLaneList(); renderBandTable(); schedule(); }

cv.addEventListener('pointerdown', e => {
  if (!S.img) return; if (editing) commitEdit(); cv.setPointerCapture(e.pointerId);
  const p = toImg(e);
  if (e.button === 1 || e.button === 2 || spaceDown || S.tool === 'pan') { drag = { type: 'pan', ox: e.clientX - S.panX, oy: e.clientY - S.panY }; cv.style.cursor = 'grabbing'; return; }
  const t = S.tool;
  if (t === 'text') {
    pushUndo(); const a = newAnno('text', { x: p.x, y: p.y, text: '' }); S.annos.push(a); S.sel = a.id; S.laneSel = null; setTool('select'); startEdit({ kind: 'anno', id: a.id, isNew: true }); return;
  }
  if (t === 'arrow' || t === 'line' || t === 'rect' || t === 'ellipse') {
    pushUndo(); const a = (t === 'line' || t === 'arrow') ? newAnno(t, { x1: p.x, y1: p.y, x2: p.x, y2: p.y }) : newAnno(t, { x: p.x, y: p.y, w: 0, h: 0 });
    S.annos.push(a); S.sel = a.id; S.laneSel = null; S.bandSel = null; drag = { type: 'draw', id: a.id, sx: p.x, sy: p.y }; syncMarkupUI(); renderObjList(); schedule(); return;
  }
  if (t === 'level') {
    if (S.levelLine && S.levelLine.pending) { S.levelLine.x2 = p.x; S.levelLine.y2 = p.y; finishLevel(); return; }
    S.levelLine = { x1: p.x, y1: p.y, x2: p.x, y2: p.y }; drag = { type: 'level', sx: e.clientX, sy: e.clientY }; return;
  }
  if (t === 'band') {
    const l = S.lanes.find(l => p.x >= l.x && p.x <= l.x + l.w && p.y >= l.y0 && p.y <= l.y1);
    if (!l) { toast('Click inside a lane to add a band'); return; }
    pushUndo(); const pr = getProf(l), bs = S.bands.filter(b => b.laneId === l.id), hh = bs.length ? Math.round(A.median(bs.map(b => b.y1 - b.y0)) / 2) : Math.max(3, Math.round((l.y1 - l.y0) * 0.012));
    const b = { id: nid(), laneId: l.id, y0: Math.round(p.y - hh), y1: Math.round(p.y + hh), yc: p.y, peak: 0, area: 0, pct: 0 }; recomputeBand(b); S.bands.push(b); updatePcts(); S.bandSel = b.id; S.laneSel = l.id; renderBandTable(); renderLaneList(); schedule(); return;
  }
  if (t === 'crop') {
    if (S.crop) { const hs = cropHandles().find(h => dist(p.sx, p.sy, S.panX + h.x * S.zoom, S.panY + h.y * S.zoom) <= 10); if (hs) { drag = { type: 'crop-h', id: hs.id, orig: { ...S.crop } }; return; } if (p.x >= S.crop.x && p.x <= S.crop.x + S.crop.w && p.y >= S.crop.y && p.y <= S.crop.y + S.crop.h) { drag = { type: 'crop-move', orig: { ...S.crop }, sx: p.x, sy: p.y }; return; } }
    S.crop = { x: clamp(p.x, 0, S.img.w), y: clamp(p.y, 0, S.img.h), w: 0, h: 0 }; drag = { type: 'crop-new', sx: S.crop.x, sy: S.crop.y }; return;
  }
  // select tool
  const h = hitTest(p);
  if (!h) { S.sel = null; S.laneSel = null; S.bandSel = null; syncMarkupUI(); renderLaneList(); renderObjList(); renderBandTable(); schedule(); return; }
  if (h.kind === 'ahandle') { drag = { type: 'ahandle', id: h.id, a: h.a, orig: cloneJ(h.a), sx: p.x, sy: p.y, moved: false }; return; }
  if (h.kind === 'anno') { if (S.sel !== h.a.id) selectAnno(h.a.id); drag = { type: 'amove', a: h.a, orig: cloneJ(h.a), sx: p.x, sy: p.y, moved: false }; return; }
  if (h.kind.startsWith('lane')) {
    if (S.laneSel !== h.lane.id || S.sel) selectLane(h.lane.id);
    drag = { type: h.kind, lane: h.lane, origs: cloneJ(S.lanes), sx: p.x, sy: p.y, moved: false, all: S.group !== e.shiftKey, alt: e.altKey, shift: e.shiftKey }; return;
  }
  if (h.kind.startsWith('band')) { selectBand(h.band); drag = { type: h.kind, band: h.band, orig: { ...h.band }, sx: p.x, sy: p.y, moved: false }; return; }
});
cv.addEventListener('pointermove', e => {
  if (!S.img) return; const p = toImg(e);
  $('st-xy').textContent = 'x: ' + Math.round(p.x) + ', y: ' + Math.round(p.y);
  if (p.x >= 0 && p.y >= 0 && p.x < S.img.w && p.y < S.img.h) { const i = (Math.floor(p.y) * S.img.w + Math.floor(p.x)); $('st-val').textContent = S.img.nc === 1 ? 'I: ' + S.img.data[i] : 'RGB: ' + [0, 1, 2].map(c => S.img.data[3 * i + c] >> 8).join(','); } else $('st-val').textContent = '';
  if (!drag) { if (S.levelLine && S.levelLine.pending) { S.levelLine.x2 = p.x; S.levelLine.y2 = p.y; schedule(); } if (S.tool === 'select' && !spaceDown) cv.style.cursor = cursorFor(hitTest(p)); return; }
  const d = drag;
  switch (d.type) {
    case 'pan': S.panX = e.clientX - d.ox; S.panY = e.clientY - d.oy; S.fitted = false; positionEditor(); schedule(); break;
    case 'draw': {
      const a = getAnno(d.id); let x = p.x, y = p.y;
      if (a.type === 'line' || a.type === 'arrow') { if (e.shiftKey) { const ang = Math.round(Math.atan2(y - d.sy, x - d.sx) / (PI / 4)) * PI / 4, r = Math.hypot(x - d.sx, y - d.sy); x = d.sx + r * Math.cos(ang); y = d.sy + r * Math.sin(ang); } a.x2 = x; a.y2 = y; }
      else { let w = x - d.sx, h = y - d.sy; if (e.shiftKey) { const m = Math.max(Math.abs(w), Math.abs(h)); w = Math.sign(w || 1) * m; h = Math.sign(h || 1) * m; } a.x = d.sx; a.y = d.sy; a.w = w; a.h = h; }
      schedule(); break;
    }
    case 'amove': {
      const dx = p.x - d.sx, dy = p.y - d.sy; if (!d.moved && Math.hypot(dx, dy) * S.zoom < 3) break; if (!d.moved) { d.moved = true; pushUndoCapture(d.orig, d.a.id); }
      const a = d.a, o = d.orig; if (a.type === 'line' || a.type === 'arrow') { a.x1 = o.x1 + dx; a.y1 = o.y1 + dy; a.x2 = o.x2 + dx; a.y2 = o.y2 + dy; } else { a.x = o.x + dx; a.y = o.y + dy; }
      schedule(); break;
    }
    case 'ahandle': {
      if (!d.moved) { d.moved = true; pushUndoCapture(d.orig, d.a.id); } const a = d.a, o = d.orig;
      if (a.type === 'line' || a.type === 'arrow') {
        let x = p.x, y = p.y; const fx = d.id === 'p1' ? o.x2 : o.x1, fy = d.id === 'p1' ? o.y2 : o.y1;
        if (e.shiftKey) { const ang = Math.round(Math.atan2(y - fy, x - fx) / (PI / 4)) * PI / 4, r = Math.hypot(x - fx, y - fy); x = fx + r * Math.cos(ang); y = fy + r * Math.sin(ang); }
        if (d.id === 'p1') { a.x1 = x; a.y1 = y; } else { a.x2 = x; a.y2 = y; }
      } else if (a.type === 'rect' || a.type === 'ellipse') {
        let x0 = o.x, y0 = o.y, x1 = o.x + o.w, y1 = o.y + o.h; const id = d.id;
        if (id.includes('w')) x0 = p.x; if (id.includes('e')) x1 = p.x; if (id.includes('n')) y0 = p.y; if (id.includes('s')) y1 = p.y;
        if (e.shiftKey && id.length === 2) { const w = x1 - x0, h = y1 - y0, m = Math.max(Math.abs(w), Math.abs(h)); if (id.includes('w')) x0 = x1 - Math.sign(w || 1) * m; else x1 = x0 + Math.sign(w || 1) * m; if (id.includes('n')) y0 = y1 - Math.sign(h || 1) * m; else y1 = y0 + Math.sign(h || 1) * m; }
        a.x = Math.min(x0, x1); a.y = Math.min(y0, y1); a.w = Math.abs(x1 - x0); a.h = Math.abs(y1 - y0);
      } else if (a.type === 'text') {
        const g = textGeom(o), cx = g.cx, cy = g.cy;
        if (d.id === 'rot') { let ang = Math.atan2(p.y - cy, p.x - cx) * 180 / PI + 90; if (e.shiftKey) ang = Math.round(ang / 15) * 15; if (ang > 180) ang -= 360; a.rot = Math.round(ang * 10) / 10; syncMarkupUI(); }
        else { const s0 = dist(d.sx, d.sy, cx, cy), s1 = dist(p.x, p.y, cx, cy); if (s0 > 1) { a.size = Math.max(4, Math.round(o.size * s1 / s0)); const g2 = textGeom(a); a.x = cx - g2.w / 2; a.y = cy - g2.h / 2; syncMarkupUI(); } }
      }
      schedule(); break;
    }
    case 'lane': case 'lane-l': case 'lane-r': case 'lane-t': case 'lane-b': dragLane(d, p, e); break;
    case 'band': case 'band-t': case 'band-b': {
      const dy = p.y - d.sy; if (!d.moved && Math.abs(dy) * S.zoom < 2) break; if (!d.moved) { d.moved = true; pushUndo(); }
      const b = d.band, o = d.orig, l = S.lanes.find(q => q.id === b.laneId);
      if (d.type === 'band') { const h = o.y1 - o.y0; b.y0 = clamp(o.y0 + dy, l.y0, l.y1 - h); b.y1 = b.y0 + h; } else if (d.type === 'band-t') b.y0 = clamp(o.y0 + dy, l.y0, o.y1 - 3); else b.y1 = clamp(o.y1 + dy, o.y0 + 3, l.y1);
      b.yc = (b.y0 + b.y1) / 2; schedule(); break;
    }
    case 'level': S.levelLine.x2 = p.x; S.levelLine.y2 = p.y; schedule(); break;
    case 'crop-new': { const x = clamp(p.x, 0, S.img.w), y = clamp(p.y, 0, S.img.h); S.crop = { x: Math.min(d.sx, x), y: Math.min(d.sy, y), w: Math.abs(x - d.sx), h: Math.abs(y - d.sy) }; updateCropBar(); schedule(); break; }
    case 'crop-move': { const o = d.orig; S.crop.x = clamp(o.x + p.x - d.sx, 0, S.img.w - o.w); S.crop.y = clamp(o.y + p.y - d.sy, 0, S.img.h - o.h); schedule(); break; }
    case 'crop-h': { const o = d.orig, id = d.id; let x0 = o.x, y0 = o.y, x1 = o.x + o.w, y1 = o.y + o.h; const X = clamp(p.x, 0, S.img.w), Y = clamp(p.y, 0, S.img.h); if (id.includes('w')) x0 = X; if (id.includes('e')) x1 = X; if (id.includes('n')) y0 = Y; if (id.includes('s')) y1 = Y; S.crop = { x: Math.min(x0, x1), y: Math.min(y0, y1), w: Math.abs(x1 - x0), h: Math.abs(y1 - y0) }; updateCropBar(); schedule(); break; }
  }
});
function pushUndoCapture(origAnno, id) { // push an undo snapshot where the annotation is in its pre-drag state
  const a = getAnno(id), cur = cloneJ(a); Object.keys(a).forEach(k => delete a[k]); Object.assign(a, origAnno); pushUndo(); Object.keys(a).forEach(k => delete a[k]); Object.assign(a, cur);
}
function dragLane(d, p, e) {
  const dx = p.x - d.sx, dy = p.y - d.sy; if (!d.moved && Math.hypot(dx, dy) * S.zoom < 3) return; if (!d.moved) { d.moved = true; undoStack.push({ img: S.img, lanes: d.origs, bands: cloneJ(S.bands), annos: cloneJ(S.annos), laneSel: S.laneSel, sel: S.sel }); redoStack = []; updateUndoBtns(); }
  const W = S.img.w, H = S.img.h, o = d.origs, byId = id => o.find(q => q.id === id), me = d.lane, om = byId(me.id);
  const targets = d.all ? S.lanes : [me];
  if (d.type === 'lane') { for (const l of targets) { const q = byId(l.id); l.x = Math.round(clamp(q.x + dx, 0, W - q.w)); } }
  else if (d.type === 'lane-l' || d.type === 'lane-r') {
    let nx, nw;
    if (d.type === 'lane-l') { nx = clamp(om.x + dx, 0, om.x + om.w - 4); nw = om.x + om.w - nx; } else { nw = clamp(om.w + dx, 4, W - om.x); nx = om.x; }
    const link = S.linkW !== d.shift;
    me.x = Math.round(nx); me.w = Math.round(nw);
    if (link) for (const l of S.lanes) if (l !== me) { const q = byId(l.id), c = q.x + q.w / 2; l.w = Math.round(nw); l.x = Math.round(clamp(c - nw / 2, 0, W - nw)); }
  } else {
    const all = !d.alt; const tg = all ? S.lanes : [me];
    for (const l of tg) { const q = byId(l.id); if (d.type === 'lane-t') l.y0 = Math.round(clamp(q.y0 + dy, 0, q.y1 - 10)); else l.y1 = Math.round(clamp(q.y1 + dy, q.y0 + 10, H)); }
  }
  syncLaneFields(); schedule();
}
function endDrag(e) {
  const d = drag; drag = null; if (!d) return; cv.style.cursor = '';
  if (d.type === 'draw') {
    const a = getAnno(d.id); let tiny = false;
    if (a.type === 'line' || a.type === 'arrow') tiny = Math.hypot(a.x2 - a.x1, a.y2 - a.y1) * S.zoom < 6; else { normRect(a); tiny = a.w * S.zoom < 6 && a.h * S.zoom < 6; if (tiny) { const s = 60 * S.unit; a.w = s; a.h = s * (a.type === 'ellipse' ? 0.7 : 0.7); } tiny = false; }
    if (tiny) { S.annos = S.annos.filter(q => q.id !== a.id); S.sel = null; undoStack.pop(); updateUndoBtns(); }
    setTool('select'); syncMarkupUI(); renderObjList(); schedule(); return;
  }
  if (d.type === 'level') {
    const l = S.levelLine;
    if (Math.hypot(e.clientX - d.sx, e.clientY - d.sy) < 8) { l.pending = true; l.x2 = l.x1; l.y2 = l.y1; $('hint').textContent = 'Now click the second point on the same feature (Esc cancels)'; schedule(); return; }
    finishLevel(); return;
  }
  if (d.type.startsWith('lane') && d.moved) { laneChanged(S.lanes.map(l => l.id)); fullRefresh(); }
  if (d.type.startsWith('band') && d.moved) { recomputeBand(d.band); updatePcts(); renderBandTable(); schedule(); }
  if (d.type === 'crop-new' || d.type === 'crop-h' || d.type === 'crop-move') { if (S.crop && (S.crop.w < 4 || S.crop.h < 4)) S.crop = null; updateCropBar(); schedule(); }
  if (d.type === 'amove' || d.type === 'ahandle') { renderObjList(); }
}
cv.addEventListener('pointerup', endDrag); cv.addEventListener('pointercancel', endDrag);
cv.addEventListener('contextmenu', e => e.preventDefault());
cv.addEventListener('wheel', e => { if (!S.img) return; e.preventDefault(); const r = cv.getBoundingClientRect(); zoomAt(Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0016)), e.clientX - r.left, e.clientY - r.top); }, { passive: false });
cv.addEventListener('dblclick', e => {
  if (!S.img || S.tool !== 'select') return; const p = toImg(e), h = hitTest(p);
  if (h && h.kind === 'anno' && h.a.type === 'text') { pushUndo(); startEdit({ kind: 'anno', id: h.a.id }); return; }
  if (h && h.kind.startsWith('lane')) { const l = h.lane; selectLane(l.id); startEdit({ kind: 'lane', id: l.id }); return; }
  if (!h && p.x >= 0 && p.y >= 0 && p.x <= S.img.w && p.y <= S.img.h) addLane(p.x);
});

/* ---------- inline text editor ---------- */
const ed = $('editor');
function startEdit(info) {
  editing = info; const isLane = info.kind === 'lane';
  ed.style.display = 'block'; ed.value = isLane ? (S.lanes.find(l => l.id === info.id).label || '') : getAnno(info.id).text;
  positionEditor(); schedule(); setTimeout(() => { ed.focus(); ed.select(); }, 0);
}
function positionEditor() {
  if (!editing) return; const z = S.zoom;
  if (editing.kind === 'anno') {
    const a = getAnno(editing.id); if (!a) return; const g = textGeom(a);
    ed.style.font = fontStr({ ...a, size: a.size * z }); ed.style.lineHeight = '1.2'; ed.style.color = a.color; ed.style.background = lum(a.color) > 0.6 ? 'rgba(20,24,30,.88)' : 'rgba(255,255,255,.88)'; ed.style.textAlign = a.align || 'left';
    ed.style.left = (S.panX + a.x * z - 2) + 'px'; ed.style.top = (S.panY + a.y * z - 2) + 'px'; ed.style.width = Math.max(g.w * z + 14, 70) + 'px'; ed.style.height = (g.h * z + 4) + 'px'; ed.style.transform = 'rotate(' + (a.rot || 0) + 'deg)'; ed.style.transformOrigin = '50% 50%';
  } else {
    const l = S.lanes.find(q => q.id === editing.id); if (!l) return; const ls = laneLabelStyle(), top = Math.min(...S.lanes.map(q => q.y0)), sz = ls.size * z;
    ed.style.font = '700 ' + sz + 'px ' + FONTS.sans; ed.style.lineHeight = '1.2'; ed.style.color = '#111'; ed.style.textAlign = 'center';
    ed.style.left = (S.panX + (l.x + l.w / 2) * z - 70) + 'px'; ed.style.top = (S.panY + top * z - ls.size * 0.45 * z - sz * 1.3) + 'px'; ed.style.width = '140px'; ed.style.height = (sz * 1.3) + 'px'; ed.style.transform = 'none';
  }
}
ed.addEventListener('input', () => {
  if (!editing) return;
  if (editing.kind === 'anno') { const a = getAnno(editing.id); a.text = ed.value; positionEditor(); }
  else { const l = S.lanes.find(q => q.id === editing.id); l.label = ed.value; renderLaneList(); }
});
ed.addEventListener('keydown', e => {
  e.stopPropagation();
  if (e.key === 'Escape') { commitEdit(true); }
  else if (e.key === 'Enter' && (editing.kind === 'lane' || e.ctrlKey || e.metaKey)) { e.preventDefault(); commitEdit(); }
  else if (e.key === 'Tab' && editing.kind === 'lane') { e.preventDefault(); const o = laneOrder(), i = o.findIndex(l => l.id === editing.id), nxt = o[(i + (e.shiftKey ? o.length - 1 : 1)) % o.length]; commitEdit(); selectLane(nxt.id); startEdit({ kind: 'lane', id: nxt.id }); }
});
ed.addEventListener('blur', () => { if (editing) commitEdit(); });
function commitEdit(cancel) {
  if (!editing) return; const info = editing; editing = null; ed.style.display = 'none';
  if (info.kind === 'anno') { const a = getAnno(info.id); if (a && !a.text.trim()) { S.annos = S.annos.filter(q => q.id !== a.id); if (S.sel === a.id) S.sel = null; if (info.isNew) { undoStack.pop(); updateUndoBtns(); } } }
  else { const l = S.lanes.find(q => q.id === info.id); if (l) l.label = ed.value.trim(); }
  syncMarkupUI(); renderObjList(); renderLaneList(); schedule();
}

/* ---------- geometry transforms ---------- */
function mapAnnos(fp, dAng, centreOnly) {
  for (const a of S.annos) {
    if (a.type === 'line' || a.type === 'arrow') { [a.x1, a.y1] = fp(a.x1, a.y1); [a.x2, a.y2] = fp(a.x2, a.y2); }
    else if (a.type === 'text') { const g = textGeom(a), c = fp(g.cx, g.cy); a.x = c[0] - g.w / 2; a.y = c[1] - g.h / 2; a.rot = (a.rot || 0) + dAng; if (a.rot > 180) a.rot -= 360; if (a.rot < -180) a.rot += 360; }
    else if (centreOnly) { const c = fp(a.x + a.w / 2, a.y + a.h / 2); a.x = c[0] - a.w / 2; a.y = c[1] - a.h / 2; }
    else { const p = fp(a.x, a.y), q = fp(a.x + a.w, a.y + a.h); a.x = Math.min(p[0], q[0]); a.y = Math.min(p[1], q[1]); a.w = Math.abs(q[0] - p[0]); a.h = Math.abs(q[1] - p[1]); }
  }
}
function replaceImage(nw, nh, nc, data) {
  S.img = { w: nw, h: nh, nc, data, gray: null }; S.unit = Math.max(1, Math.max(nw, nh) / 800); setAutoPol();
  S.lanes = []; S.bands = []; S.laneSel = null; S.bandSel = null; S.crop = null; S.angle = 0; $('s-angle').value = 0; updateAngleUI(); invalidateProfiles(); dispDirty = true; computeHist();
  $('st-dim').textContent = nw + ' × ' + nh + ' px'; $('fname').textContent = S.name + '  ·  ' + nw + '×' + nh + (nc === 3 ? ' RGB' : ''); fullRefresh(); fitView();
}
function rotate90(cw) {
  if (!S.img) return; pushUndo(); logOp('rotate90', { clockwise: !!cw }); const { w, h, nc, data } = S.img, out = new Uint16Array(data.length);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const nx = cw ? h - 1 - y : y, ny = cw ? x : w - 1 - x, si = (y * w + x) * nc, di = (ny * h + nx) * nc; for (let c = 0; c < nc; c++) out[di + c] = data[si + c]; }
  const hadLanes = S.lanes.length;
  mapAnnos(cw ? (x, y) => [h - y, x] : (x, y) => [y, w - x], cw ? 90 : -90, false);
  replaceImage(h, w, nc, out); if (hadLanes) toast('Image rotated — lanes cleared, re-detect them');
}
function applyStraighten() {
  if (!S.img || !S.angle) return; pushUndo(); logOp('straighten', { degrees: S.angle }); const th = S.angle * PI / 180, { w, h, nc, data } = S.img, out = new Uint16Array(data.length), cx = w / 2, cy = h / 2, cs = Math.cos(th), sn = Math.sin(th);
  const fill = []; for (let c = 0; c < nc; c++) { const v = []; for (let x = 0; x < w; x += Math.max(1, w >> 6)) { v.push(data[x * nc + c], data[((h - 1) * w + x) * nc + c]); } for (let y = 0; y < h; y += Math.max(1, h >> 6)) { v.push(data[y * w * nc + c], data[(y * w + w - 1) * nc + c]); } fill.push(A.median(v)); }
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const dx = x - cx, dy = y - cy, sx = cx + dx * cs + dy * sn, sy = cy - dx * sn + dy * cs, di = (y * w + x) * nc;
    if (sx < 0 || sy < 0 || sx > w - 1 || sy > h - 1) { for (let c = 0; c < nc; c++) out[di + c] = fill[c]; continue; }
    const x0 = Math.floor(sx), y0 = Math.floor(sy), x1 = Math.min(w - 1, x0 + 1), y1 = Math.min(h - 1, y0 + 1), fx = sx - x0, fy = sy - y0;
    for (let c = 0; c < nc; c++) { const a = data[(y0 * w + x0) * nc + c], b = data[(y0 * w + x1) * nc + c], cc = data[(y1 * w + x0) * nc + c], d = data[(y1 * w + x1) * nc + c]; out[di + c] = (a * (1 - fx) + b * fx) * (1 - fy) + (cc * (1 - fx) + d * fx) * fy; }
  }
  const ang = S.angle; mapAnnos((x, y) => rot(x, y, cx, cy, th), ang, true);
  replaceImage(w, h, nc, out); toast('Straightened by ' + ang.toFixed(1) + '° — lanes cleared, re-detect them');
}
function applyCrop() {
  const r = S.crop; if (!r || !S.img) return; const iw = S.img.w, ih = S.img.h, x0 = clamp(Math.round(r.x), 0, iw), y0 = clamp(Math.round(r.y), 0, ih), cw = clamp(Math.round(r.x + r.w), 0, iw) - x0, ch = clamp(Math.round(r.y + r.h), 0, ih) - y0; if (cw < 4 || ch < 4) return;
  pushUndo(); logOp('crop', { x: x0, y: y0, width: cw, height: ch }); const { w, nc, data } = S.img, out = new Uint16Array(cw * ch * nc);
  for (let y = 0; y < ch; y++) out.set(data.subarray(((y0 + y) * w + x0) * nc, ((y0 + y) * w + x0 + cw) * nc), y * cw * nc);
  const lanes = S.lanes.map(l => ({ ...l, x: l.x - x0, y0: l.y0 - y0, y1: l.y1 - y0 })).filter(l => l.x + l.w > 2 && l.x < cw - 2).map(l => { const x = Math.max(0, l.x), xe = Math.min(cw, l.x + l.w); return { ...l, x, w: xe - x, y0: Math.max(0, l.y0), y1: Math.min(ch, l.y1) }; });
  mapAnnos((x, y) => [x - x0, y - y0], 0, false); const keep = lanes; setTool('select');
  replaceImage(cw, ch, nc, out); S.lanes = keep; invalidateProfiles(); fullRefresh();
}
function cancelCrop() { S.crop = null; updateCropBar(); setTool('select'); schedule(); }
function updateCropBar() {
  const show = !!S.crop && S.tool === 'crop' && S.crop.w > 3; $('cropbar').classList.toggle('hidden', !show);
  if (show) $('crop-info').textContent = 'Crop ' + Math.round(S.crop.w) + ' × ' + Math.round(S.crop.h) + ' px';
}
function revertImage() {
  if (!S.orig || S.img === S.orig) { toast('Already the original'); return; } pushUndo(); logOp('revert', {}); const o = S.orig; replaceImage(o.w, o.h, o.nc, o.data); S.annos = []; fullRefresh();
}
function updateAngleUI() { $('v-angle').textContent = S.angle.toFixed(1) + '°'; $('b-angle-apply').disabled = !S.angle; }

function finishLevel() {
  const l = S.levelLine; S.levelLine = null; const dx = l.x2 - l.x1, dy = l.y2 - l.y1;
  if (Math.hypot(dx, dy) * S.zoom > 20) {
    let ang = Math.atan2(dy, dx) * 180 / PI; if (ang > 90) ang -= 180; if (ang < -90) ang += 180;
    let na = -ang; if (Math.abs(na) > 10) { toast('Tilt is over 10° — rotate 90° first, or draw along the other direction'); na = clamp(na, -10, 10); }
    S.angle = Math.round(na * 10) / 10; $('s-angle').value = Math.round(S.angle * 10); updateAngleUI(); toast('Tilt ' + S.angle.toFixed(1) + '° — press Apply to straighten');
  } else toast('Points too close together — try again');
  setTool('select'); schedule();
}

/* ---------- tools ---------- */
const HINTS = { text: 'Click on the image to place text', arrow: 'Drag to draw an arrow · Shift = 45° steps', line: 'Drag to draw a line · Shift = 45° steps', rect: 'Drag to draw a box · Shift = square', ellipse: 'Drag to draw an ellipse · Shift = circle', band: 'Click inside a lane to add a band', crop: 'Drag a region to crop, then Apply (Enter)', level: 'Drag along a feature that should be horizontal — or click two points on it', pan: 'Drag to pan' };
function setTool(t) {
  if (editing) commitEdit();
  S.tool = t; if (t !== 'crop') S.crop = null; if (t !== 'level') S.levelLine = null;
  ui.querySelectorAll('[data-tool]').forEach(b => { b.classList.toggle('active', b.dataset.tool === t); if (b.classList.contains('btn')) b.classList.toggle('on', b.dataset.tool === t); });
  const hint = $('hint'); if (HINTS[t]) { hint.textContent = HINTS[t]; hint.classList.remove('hidden'); } else hint.classList.add('hidden');
  cv.style.cursor = t === 'select' ? 'default' : t === 'pan' ? 'grab' : 'crosshair'; updateCropBar(); syncMarkupUI(); schedule();
}
ui.querySelectorAll('[data-tool]').forEach(b => b.addEventListener('click', () => setTool(b.dataset.tool)));
$('b-crop').addEventListener('click', () => { if (!S.img) return; setTool('crop'); if (!S.crop) { const m = 0.1; S.crop = { x: S.img.w * m, y: S.img.h * m, w: S.img.w * (1 - 2 * m), h: S.img.h * (1 - 2 * m) }; updateCropBar(); schedule(); } });
$('b-level').addEventListener('click', () => setTool('level'));
$('crop-apply').addEventListener('click', applyCrop); $('crop-cancel').addEventListener('click', cancelCrop);

/* ---------- tabs ---------- */
ui.querySelectorAll('.tab').forEach(t => t.addEventListener('click', () => {
  ui.querySelectorAll('.tab').forEach(x => x.classList.toggle('active', x === t));
  ui.querySelectorAll('.panel').forEach(p => p.classList.toggle('active', p.id === 'gi-p-' + t.dataset.tab));
}));
function showTab(n) { ui.querySelector('.tab[data-tab="' + n + '"]').click(); }

/* ---------- header / view ---------- */
$('btn-undo').addEventListener('click', undo); $('btn-redo').addEventListener('click', redo);
$('z-in').addEventListener('click', () => zoomAt(1.25)); $('z-out').addEventListener('click', () => zoomAt(0.8));
$('z-fit').addEventListener('click', fitView); $('z-100').addEventListener('click', () => zoomAt(1 / S.zoom));
const vpEl = $('viewport');
onDoc('paste', e => {
  if (!live()) return;
  const it = [...(e.clipboardData ? e.clipboardData.items : [])].find(i => i.type.startsWith('image/'));
  if (!it) return;
  e.preventDefault(); const f = it.getAsFile();
  if (S.img && options.openImage) f.arrayBuffer().then(b => options.openImage({ name: 'pasted_image.png', bytes: new Uint8Array(b) }));     // an open image keeps its tab
  else handleFile(f);
});
new ResizeObserver(() => { schedule(); positionEditor(); }).observe(vpEl);

/* ---------- the empty page: click it to choose a picture ---------- */
{
  const dz = $('drop'), card = dz.querySelector('.drop-card'), choose = () => { if (options.chooseFiles) options.chooseFiles(); };
  card.setAttribute('role', 'button'); card.tabIndex = 0; card.title = 'Click to choose a picture';
  card.addEventListener('click', choose);
  card.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); choose(); } });
}

/* ---------- levels UI ---------- */
function levelsChanged() { dispDirty = true; syncLevelUI(); drawHist(); schedule(); markDirty(); }
$('s-black').addEventListener('change', () => logOp('black', { value: S.black })); $('s-white').addEventListener('change', () => logOp('white', { value: S.white })); $('s-gamma').addEventListener('change', () => logOp('gamma', { value: S.gamma }));
$('s-black').addEventListener('input', e => { S.black = Math.min(CloneBio.numfmt.fromInput(e.target) / 1000, S.white - 0.005); levelsChanged(); });
$('s-white').addEventListener('input', e => { S.white = Math.max(CloneBio.numfmt.fromInput(e.target) / 1000, S.black + 0.005); levelsChanged(); });
$('s-gamma').addEventListener('input', e => { S.gamma = CloneBio.numfmt.fromInput(e.target) / 100; levelsChanged(); });
$('b-invert').addEventListener('click', () => { S.invert = !S.invert; logOp('invert', { on: S.invert }); levelsChanged(); });
$('auto-levels').addEventListener('click', () => { if (S.img) { autoLevels(); levelsChanged(); } });
$('b-reset-levels').addEventListener('click', () => { S.black = 0; S.white = 1; S.gamma = 1; S.invert = false; S.showSat = false; levelsChanged(); });
$('b-rotl').addEventListener('click', () => rotate90(false)); $('b-rotr').addEventListener('click', () => rotate90(true));
$('s-angle').addEventListener('input', e => { S.angle = CloneBio.numfmt.fromInput(e.target) / 10; updateAngleUI(); schedule(); });
$('b-angle-apply').addEventListener('click', applyStraighten);
$('b-revert').addEventListener('click', revertImage);

/* ---------- lanes UI ---------- */
$('b-detect').addEventListener('click', detectLanesAction);
$('sel-pol').addEventListener('change', e => { S.pol = e.target.value; S.img && (S.img.feat = null); invalidateProfiles(); polNote(); });
$('b-addlane').addEventListener('click', () => addLane());
$('b-even').addEventListener('click', evenSpacing); $('b-eqw').addEventListener('click', equalWidth);
$('b-nudge-l').addEventListener('click', () => nudgeAll(-Math.max(1, Math.round(S.unit * 2)))); $('b-nudge-r').addEventListener('click', () => nudgeAll(Math.max(1, Math.round(S.unit * 2))));
$('b-clearlanes').addEventListener('click', () => {
  if (!S.lanes.length && !S.bands.length) { toast('No lanes to clear'); return; }
  const nl = S.lanes.length, nb = S.bands.length;
  pushUndo(); S.lanes = []; S.bands = []; S.laneSel = null; S.bandSel = null; invalidateProfiles(); fullRefresh();
  toast('Cleared ' + nl + (nl === 1 ? ' lane' : ' lanes') + (nb ? ' and ' + nb + (nb === 1 ? ' band' : ' bands') : '') + '. Undo brings them back.');
});
$('c-showlanes').addEventListener('change', e => { S.showLanes = e.target.checked; schedule(); });
$('c-showlabels').addEventListener('change', e => { S.showLabels = e.target.checked; schedule(); });
$('c-showbands').addEventListener('change', e => { S.showBands = e.target.checked; schedule(); });
$('c-group').addEventListener('change', e => S.group = e.target.checked); $('c-linkw').addEventListener('change', e => S.linkW = e.target.checked);
$('s-sens').addEventListener('input', e => { S.sens = CloneBio.numfmt.fromInput(e.target); $('v-sens').textContent = S.sens; });
$('s-base').addEventListener('input', e => { S.basePct = CloneBio.numfmt.fromInput(e.target) / 100; S.doBase = S.basePct > 0;       // 0 means no background subtraction
   $('v-base').textContent = e.target.value + '%'; invalidateProfiles(); laneChanged(S.lanes.map(l => l.id)); renderBandTable(); drawProfile(); schedule(); });
$('c-base').addEventListener('change', e => { S.doBase = e.target.checked; invalidateProfiles(); laneChanged(S.lanes.map(l => l.id)); renderBandTable(); drawProfile(); schedule(); });
$('b-bands').addEventListener('click', detectBandsAction);
$('b-profile').addEventListener('click', () => { $('profile').classList.toggle('open'); setTimeout(() => { drawProfile(); fitIfNeeded(); }, 200); });
$('p-close').addEventListener('click', () => { $('profile').classList.remove('open'); setTimeout(fitIfNeeded, 200); });
function fitIfNeeded() { schedule(); }
function profLaneObj() { const o = laneOrder(); return S.lanes.find(l => l.id === (S.laneSel || S.profLane)) || o[0] || null; }
$('p-prev').addEventListener('click', () => stepProf(-1)); $('p-next').addEventListener('click', () => stepProf(1));
function stepProf(d) { const o = laneOrder(); if (!o.length) return; const cur = profLaneObj(), i = Math.max(0, o.indexOf(cur)); selectLane(o[(i + d + o.length) % o.length].id); drawProfile(); }

function renderLaneList() {
  const box = $('lanelist'); box.innerHTML = ''; const o = laneOrder(); $('lane-count').textContent = o.length;
  o.forEach((l, i) => {
    const r = document.createElement('div'); r.className = 'lrow' + (l.id === S.laneSel ? ' sel' : '');
    r.innerHTML = '<div class="n">' + (i + 1) + '</div><input type="text" placeholder="Label (e.g. M, WT, 1)"><button class="xbtn" title="Delete lane">' + ic('x') + '</button>';
    const inp = r.querySelector('input'); inp.value = l.label || '';
    r.querySelector('.n').addEventListener('click', () => selectLane(l.id));
    inp.addEventListener('focus', () => { if (S.laneSel !== l.id) { S.laneSel = l.id; S.sel = null; S.bandSel = null; box.querySelectorAll('.lrow').forEach(x => x.classList.remove('sel')); r.classList.add('sel'); syncLaneFields(); renderBandTable(); schedule(); } });
    inp.addEventListener('input', () => { l.label = inp.value; markDirty(); schedule(); });
    inp.addEventListener('change', () => pushLabelUndo());
    inp.addEventListener('keydown', e => { if (e.key === 'Enter') { const n = box.querySelectorAll('input')[i + 1]; if (n) n.focus(); else inp.blur(); } e.stopPropagation(); });
    r.querySelector('.xbtn').addEventListener('click', () => deleteLane(l.id));
    box.appendChild(r);
  });
  syncLaneFields();
}
function pushLabelUndo() { /* labels are edited in place; keep simple: snapshot after edit for undo of next actions */ }
function syncLaneFields() {
  const l = S.lanes.find(q => q.id === S.laneSel); $('lane-sel-card').classList.toggle('hidden', !l);
  if (l) { if (document.activeElement !== $('ln-x')) $('ln-x').value = Math.round(l.x); if (document.activeElement !== $('ln-w')) $('ln-w').value = Math.round(l.w); if (document.activeElement !== $('ln-y0')) $('ln-y0').value = Math.round(l.y0); if (document.activeElement !== $('ln-y1')) $('ln-y1').value = Math.round(l.y1); $('st-lane').textContent = 'Lane ' + laneIndex(l) + (l.label ? ' (' + l.label + ')' : ''); } else $('st-lane').textContent = '';
}
let laneFieldT = 0;
['ln-x', 'ln-w', 'ln-y0', 'ln-y1'].forEach(id => $(id).addEventListener('input', () => {
  const l = S.lanes.find(q => q.id === S.laneSel); if (!l || !S.img) return; if (Date.now() - laneFieldT > 800) pushUndo(); laneFieldT = Date.now();
  const v = CloneBio.numfmt.fromInput($(id)); if (isNaN(v)) return;
  if (id === 'ln-x') l.x = clamp(v, 0, S.img.w - l.w); else if (id === 'ln-w') l.w = clamp(v, 3, S.img.w - l.x); else if (id === 'ln-y0') S.lanes.forEach(q => q.y0 = clamp(v, 0, q.y1 - 10)); else S.lanes.forEach(q => q.y1 = clamp(v, q.y0 + 10, S.img.h));
  laneChanged(S.lanes.map(q => q.id)); schedule(); renderBandTable();
}));
$('b-quick').addEventListener('click', () => {
  const parts = $('t-quick').value.split(/[,;\n\t]+/).map(s => s.trim()); if (!S.lanes.length || !parts.some(Boolean)) return; pushUndo();
  laneOrder().forEach((l, i) => { if (parts[i] !== undefined) l.label = parts[i]; }); markDirty(); renderLaneList(); schedule();
});
$('t-quick').addEventListener('keydown', e => { e.stopPropagation(); if (e.key === 'Enter') $('b-quick').click(); });
function syncLaneStyleUI() { const ls = laneLabelStyle(); $('sel-lrot').value = String(S.laneStyle.rot); $('n-lsize').value = ls.size; if (S.img) $('c-lcol').value = ls.color; }
$('sel-lrot').addEventListener('change', e => { S.laneStyle.rot = CloneBio.numfmt.fromInput(e.target); schedule(); });
$('n-lsize').addEventListener('input', e => { const v = CloneBio.numfmt.fromInput(e.target); if (v > 0) { S.laneStyle.size = v; schedule(); } });
$('c-lcol').addEventListener('input', e => { S.laneStyle.color = e.target.value; schedule(); });
$('b-lauto').addEventListener('click', () => { S.laneStyle.color = null; if (S.img) $('c-lcol').value = inkAuto(); schedule(); });

/* ---------- band table / profile ---------- */
function fmtInt(v) { return v >= 1e6 ? (v / 1e6).toFixed(2) + 'M' : v >= 1e3 ? (v / 1e3).toFixed(1) + 'k' : v.toFixed(0); }
/* ---------- size standard: a size for every band, from the marker lane ---------- */
function calKinds() { return S.cal.kind === 'protein' ? 'kDa' : 'bp'; }
function calLadders() {
  const A = CB.gelimage;
  return S.cal.kind === 'protein' ? A.PROTEIN_LADDERS.map(l => ({ id: l.id, name: l.name, sizes: l.sizes, verified: !!l.source })) : CB.gel.LADDERS.map(l => ({ id: l.id, name: l.name, sizes: l.bands.slice().sort((a, b) => b - a), verified: !!l.source }));
}
function calSizes() {
  if (S.cal.ladder === 'custom') return CB.gelimage.parseSizes(S.cal.custom);
  const list = calLadders(), l = list.find(x => x.id === S.cal.ladder) || list[0];
  return l ? l.sizes : [];
}
// the markers (position and size) read from the marker lane, matched from the top band down, or null when there are not enough
function calMarkers() {
  const lane = S.lanes.find(l => String(l.id) === String(S.cal.lane)) || laneOrder()[0];
  if (!lane) return null;
  const bs = S.bands.filter(b => b.laneId === lane.id).sort((a, b) => a.yc - b.yc), sizes = calSizes(), n = Math.min(bs.length, sizes.length);
  if (n < 2) return null;
  const rfOf = b => (b.yc - lane.y0) / Math.max(1, lane.y1 - lane.y0);
  let use = sizes.slice(0, n), assist = null;
  if (CB.ladders && bs.length >= 2 && bs.length < sizes.length) { const a = CB.ladders.assign(bs.map(rfOf), sizes); if (a.best) { use = a.best.sizes; assist = a; } }
  const mk = []; for (let i = 0; i < n; i++) mk.push({ rf: rfOf(bs[i]), size: use[i] });
  const m = S.cal.model, fit = CB.sizecal ? CB.sizecal.fit(mk, m === 'poly2' || m === 'poly3' ? 'polynomial' : m, { degree: m === 'poly3' ? 3 : 2 }) : null;
  return { lane, markers: mk, bands: bs.length, ladder: sizes.length, fit, assist };
}
function fmtSize(v) { return S.cal.kind === 'protein' ? String(v >= 100 ? Math.round(v) : Number(v.toPrecision(3))) : String(Math.round(v)); }
function predictSize(cal, rf) {
  if (cal.fit && !cal.fit.error) return cal.fit.predict([rf])[0];
  if (cal.fit) return null;
  const r = CB.gelimage.sizeFromMarkers(cal.markers, [rf]); return r ? r[0] : null;
}
function fitNote(mk) {
  if (!mk || !mk.fit) return '';
  if (mk.fit.error) return ' ' + mk.fit.error;
  const f = mk.fit, W = CB.sizecal.WARNINGS;
  return ' Markers sit ' + f.rms.toFixed(1) + '% from the fit' + (f.looRms !== null ? '; predicting each marker from the others is off by ' + f.looRms.toFixed(1) + '% (rms)' : '') + '.' + f.warnings.map(w => ' ' + (W[w] || w)).join('') + (mk.assist ? ' Marker bands were matched to the ladder by the straightest fit' + (mk.assist.ambiguous ? ' (ambiguous: check them)' : '') + '.' : '') + ' Built-in marker sizes are unverified: compare them with your maker\'s sheet.';
}
function sizeText(b, l, cal) {
  if (!cal) return '';
  const r = predictSize(cal, (b.yc - l.y0) / Math.max(1, l.y1 - l.y0));
  return r ? (r.outside ? '≈ ' : '') + fmtSize(r.size) : '';
}
function syncCalUI() {
  if (!$('sel-skind')) return;
  const c = S.cal, list = calLadders();
  if (c.ladder !== 'custom' && !list.some(l => l.id === c.ladder)) c.ladder = c.kind === 'protein' ? list[0].id : ((CB.defaults && CB.defaults.get('gelLadder') && list.some(l => l.id === CB.defaults.get('gelLadder'))) ? CB.defaults.get('gelLadder') : list[0].id);
  $('sel-skind').value = c.kind; $('sel-model').value = c.model;
  // the lists are only rebuilt when they change, so a menu the person has open is not closed by a redraw of the table
  const lh = list.map(l => '<option value="' + l.id + '">' + l.name + (l.verified ? '' : ' · unverified') + '</option>').join('') + '<option value="custom">Custom sizes…</option>';
  if ($('sel-ladder').dataset.h !== lh) { $('sel-ladder').innerHTML = lh; $('sel-ladder').dataset.h = lh; }
  $('sel-ladder').value = c.ladder;
  $('cal-custom').classList.toggle('hidden', c.ladder !== 'custom');
  const order = laneOrder(), keep = c.lane != null && order.some(l => String(l.id) === String(c.lane)) ? String(c.lane) : (order[0] ? String(order[0].id) : null);
  c.lane = keep;
  const mh = order.map(l => '<option value="' + l.id + '">Lane ' + laneIndex(l) + (l.label ? ' · ' + String(l.label).replace(/[<>&"]/g, '') : '') + '</option>').join('');
  if ($('sel-mlane').dataset.h !== mh) { $('sel-mlane').innerHTML = mh; $('sel-mlane').dataset.h = mh; }
  if (keep) $('sel-mlane').value = keep;
  const nh = '<option value="">First lane</option>' + order.map(l => '<option value="' + l.id + '">Lane ' + laneIndex(l) + '</option>').join('');
  if ($('sel-nref').dataset.h !== nh) { $('sel-nref').innerHTML = nh; $('sel-nref').dataset.h = nh; $('sel-nref').value = S.norm.ref || ''; }
  const mk = calMarkers(), th = $('th-size'); th.textContent = mk ? 'Size (' + calKinds() + ')' : 'Size';
  $('cal-note').textContent = !order.length ? 'Detect lanes and bands first.' : !mk ? 'The marker lane needs at least two detected bands, and the marker at least two sizes.'
    : (mk.bands !== mk.ladder ? 'The marker lane has ' + mk.bands + ' bands and the marker ' + mk.ladder + ' sizes, so they are matched from the top. Add or remove bands in that lane if this is wrong. ' : '') + '“≈” marks a size outside the marker bands, which is only a rough guide.' + fitNote(mk);
}
function bgChanged() {
  $('bg-const').classList.toggle('hidden', S.bgMethod !== 'constant');
  S.bands.forEach(recomputeBand); updatePcts(); renderBandTable(); schedule();
}
$('sel-bg').addEventListener('change', e => { S.bgMethod = e.target.value; logOp('background', { method: S.bgMethod, value: S.bgValue }); bgChanged(); });
$('n-bgval').addEventListener('input', e => { S.bgValue = CloneBio.numfmt.fromInput(e.target) || 0; if (S.bgMethod === 'constant') bgChanged(); });
$('sel-bits').addEventListener('change', e => { S.camBits = CloneBio.numfmt.fromInput(e.target); bgChanged(); });
$('b-sens').addEventListener('click', () => {
  const box = $('sens'), b = S.bands.find(q => q.id === S.bandSel) || S.bands[0], l = b && S.lanes.find(q => q.id === b.laneId);
  if (!b || !CB.blot) { box.classList.remove('hidden'); box.textContent = 'Detect bands first.'; return; }
  const raw = gray(), w = S.img.w, h = S.img.h, rect = bandRect(b, l), others = S.bands.filter(q => q.id !== b.id && q.laneId === l.id).map(q => bandRect(q, l));
  const ms = [{ method: 'none' }, { method: 'ring-median' }, { method: 'lane-percentile' }, { method: 'edge-line' }]; if (S.bgValue > 0) ms.push({ method: 'constant', value: S.bgValue });
  const r = CB.blot.sensitivity(raw, w, h, rect, { polarity: curPol(), bitDepth: S.camBits || 16, others, lane: { x0: rect.x0, x1: rect.x1, y0: Math.round(l.y0), y1: Math.round(l.y1) } }, ms);
  box.classList.remove('hidden');
  box.innerHTML = '<table class="bt"><thead><tr><th>Method</th><th>Net signal</th><th>vs median</th></tr></thead><tbody>' + r.rows.map(x => '<tr><td>' + esc(x.method) + '</td><td>' + (isFinite(x.net) ? fmtInt(x.net) : esc(x.error || '–')) + '</td><td>' + (isFinite(x.ratio) ? x.ratio.toFixed(2) : '') + '</td></tr>').join('') + '</tbody></table><p class="note">' + (r.unstable ? 'The number moves by ' + (isFinite(r.spread) ? Math.round(r.spread * 100) + '%' : 'more than its own size') + ' with the method: say which one you used.' : 'The number moves by ' + Math.round(r.spread * 100) + '% across these methods.') + ' Band ' + (S.bands.filter(q => q.laneId === l.id).sort((a, c) => a.yc - c.yc).indexOf(b) + 1) + ' of lane ' + laneIndex(l) + '.</p>';
});
function normChanged() {
  const N = S.norm; N.mode = $('sel-nmode').value; N.target = Math.max(1, CloneBio.numfmt.intFromInput($('n-ntarget')) || 1); N.control = Math.max(1, CloneBio.numfmt.intFromInput($('n-nctl')) || 2);
  N.ref = $('sel-nref').value; N.calib = $('n-ncal').value; N.loads = $('t-nloads').value;
  N.lmode = $('sel-lmode').value; N.lfirst = $('n-lfirst').value; N.lstep = $('n-lstep').value; N.lsig = $('sel-lsig').value;
  $('nctl-box').classList.toggle('hidden', N.mode !== 'control'); $('tp-box').classList.toggle('hidden', N.mode !== 'total-pic');
  $('load-typed').classList.toggle('hidden', N.lmode !== 'typed'); $('load-series').classList.toggle('hidden', N.lmode !== 'series');
  if (S.tp) { S.tp.pol = $('sel-tppol').value; S.tp.dx = Math.round(CloneBio.numfmt.fromInput($('n-tpdx')) || 0); S.tp.dy = Math.round(CloneBio.numfmt.fromInput($('n-tpdy')) || 0); renderTp(); }
  renderBandTable();
}
['sel-nmode', 'n-ntarget', 'n-nctl', 'sel-nref', 'n-ncal', 't-nloads', 'sel-lmode', 'n-lfirst', 'n-lstep', 'sel-lsig', 'sel-tppol', 'n-tpdx', 'n-tpdy'].forEach(id => $(id).addEventListener(id.startsWith('sel') ? 'change' : 'input', normChanged));
$('sel-nmode').addEventListener('change', () => logOp('normalise', { mode: S.norm.mode }));
$('sel-lmode').addEventListener('change', () => logOp('load-series', { mode: S.norm.lmode }));

/* ---------- total protein from a second picture (spec W1-06, section 6): matched lane for lane, read for numbers only ---------- */
function tpGray(tp) {
  if (tp.gray) return tp.gray;
  if (tp.nc === 1) return (tp.gray = tp.data);
  const n = tp.w * tp.h, g = new Uint16Array(n), d = tp.data;
  for (let i = 0; i < n; i++) g[i] = (d[3 * i] * 0.299 + d[3 * i + 1] * 0.587 + d[3 * i + 2] * 0.114);
  return (tp.gray = g);
}
function renderTp() {
  const tp = S.tp, n = $('tp-note'); if (!n) return;
  $('b-tpx').disabled = !tp;
  n.textContent = tp ? 'Stain picture: ' + tp.name + ', ' + tp.w + ' × ' + tp.h + ' px, SHA-256 ' + tp.prov.sha256.slice(0, 12) + '… Lanes are matched lane for lane to the lanes found on the blot, and the stain is read from its stored values with a low-percentile background taken in each lane.' : 'No second picture. Open the picture of the total-protein stain; it is read for numbers only and never changed.';
  n.title = tp ? 'SHA-256 ' + tp.prov.sha256 : '';
}
function tpOpen(file) {
  if (!file) return;
  if (!S.img || !S.lanes.length) { toast('Detect the lanes on the blot first'); return; }
  const r = new FileReader(), nm = file.name.replace(/\.[^.]+$/, '');
  r.onload = e => {
    const bytes = new Uint8Array(e.target.result); pendingBits = 8;
    const done = (w, h, nc, data) => {
      S.tp = { name: file.name, w, h, nc, data, gray: null, pol: 'auto', autoPol: null, dx: 0, dy: 0, cacheKey: '', cache: null, mainW: S.img.w, mainH: S.img.h, prov: CB.blot.provenance(bytes, { name: file.name, width: w, height: h, bitDepth: pendingBits, channels: nc }) };
      $('sel-tppol').value = 'auto'; $('n-tpdx').value = 0; $('n-tpdy').value = 0;
      logOp('total-protein-picture', { name: file.name, sha256: S.tp.prov.sha256, width: w, height: h }); renderTp(); renderBandTable();
    };
    capture = done;
    if (/\.tiff?$/i.test(file.name) || file.type === 'image/tiff') {
      if (typeof UTIF === 'undefined') { capture = null; toast('TIFF decoder unavailable'); return; }
      try { decodeTiff(e.target.result, nm); } catch (err) { capture = null; console.error(err); toast('Could not decode this TIFF'); }
    } else loadBlobImage(file, nm);
  };
  r.readAsArrayBuffer(file);
}
function tpClear() { if (!S.tp) return; S.tp = null; logOp('total-protein-clear', {}); renderTp(); renderBandTable(); }
// the whole-lane signal of every lane on the stain picture (cached while nothing it depends on changes)
function tpMeasure() {
  const tp = S.tp, Q = CB.blot, out = { rows: new Map(), warnings: [] };
  if (!tp || !Q) return out;
  if (tp.mainW !== S.img.w || tp.mainH !== S.img.h) { out.warnings.push('The blot picture changed size after the stain picture was opened, so the lanes no longer match: open the stain picture again.'); return out; }
  const order = laneOrder(), boxes = order.map(l => ({ id: l.id, x0: clamp(Math.round(l.x + l.w * 0.2), 0, S.img.w - 1), x1: clamp(Math.round(l.x + l.w * 0.8), 1, S.img.w), y0: clamp(Math.round(l.y0), 0, S.img.h - 1), y1: clamp(Math.round(l.y1), 1, S.img.h) }));
  const key = JSON.stringify([boxes, tp.dx, tp.dy, tp.pol, S.camBits]);
  if (tp.cacheKey !== key) {
    const g = tpGray(tp);
    if (tp.pol === 'auto' && !tp.autoPol) tp.autoPol = A.polarityEvidence(g, tp.w, tp.h).pol;
    const pol = tp.pol === 'auto' ? tp.autoPol : tp.pol, m = Q.mapLanes(boxes, { w: S.img.w, h: S.img.h }, { w: tp.w, h: tp.h }, { dx: tp.dx, dy: tp.dy });
    const res = Q.totalProtein(g, tp.w, tp.h, m.lanes, { polarity: pol, bitDepth: S.camBits || 16, background: { method: 'lane-percentile', percentile: 10 }, provenance: tp.prov, log: S.log });
    tp.cache = { rows: res.rows, warnings: m.warnings.concat(m.dropped.map(d => 'Lane ' + d.id + ': ' + d.reason), res.warnings), pol }; tp.cacheKey = key;
  }
  tp.cache.rows.forEach(r => out.rows.set(r.id, r)); out.warnings = tp.cache.warnings.slice();
  return out;
}
$('b-tp').addEventListener('click', () => $('f-tp').click());
$('f-tp').addEventListener('change', e => { tpOpen(e.target.files[0]); e.target.value = ''; });
$('b-tpx').addEventListener('click', tpClear);
function calChanged() { syncCalUI(); renderBandTable(); }
$('sel-skind').addEventListener('change', e => { S.cal.kind = e.target.value; S.cal.ladder = null; calChanged(); });
$('sel-ladder').addEventListener('change', e => { S.cal.ladder = e.target.value; calChanged(); });
$('sel-model').addEventListener('change', e => { S.cal.model = e.target.value; logOp('size-model', { model: S.cal.model }); calChanged(); });
$('sel-mlane').addEventListener('change', e => { S.cal.lane = e.target.value; calChanged(); });
$('t-msizes').addEventListener('input', e => { S.cal.custom = e.target.value; syncCalUI(); renderBandTable(); });

const bandSig = b => b.net !== undefined ? b.net : b.area;
function computeNorm() {
  const N = S.norm, Q = CB.blot, out = { rows: new Map(), flags: new Map(), warnings: [], on: N.mode !== 'off' };
  if (!Q) return out;
  const order = laneOrder(), sorted = l => S.bands.filter(b => b.laneId === l.id).sort((a, b) => a.yc - b.yc);
  const tpm = (N.mode === 'total-pic' || N.lsig === 'lane') ? (S.tp ? tpMeasure() : { rows: new Map(), warnings: [] }) : null;
  if (tpm && !S.tp) out.warnings.push('Open the total-protein picture (Normalise card) to use it.');
  if (tpm && N.mode === 'total-pic') out.warnings.push(...tpm.warnings);
  if (N.mode !== 'off') {
    const lanes = order.map(l => {
      const bs = sorted(l), t = bs[N.target - 1], c = bs[N.control - 1], flags = [], tr = tpm && tpm.rows.get(l.id);
      if (N.mode === 'control' && c && c.sat && c.sat.saturated) flags.push('saturated');
      if (N.mode === 'total-pic' && tr && tr.saturation && tr.saturation.saturated) flags.push('saturated');
      const control = N.mode === 'total-pic' ? (tr && isFinite(tr.signal) ? tr.signal : undefined) : N.mode === 'total' ? (bs.length ? bs.reduce((s, b) => s + Math.max(0, bandSig(b)), 0) : NaN) : (c ? bandSig(c) : undefined);
      return { id: l.id, bandId: t && t.id, target: t ? bandSig(t) : undefined, control, controlFlags: flags };
    });
    const ref = N.ref && order.some(l => String(l.id) === String(N.ref)) ? N.ref : (order[0] && order[0].id), res = Q.normalise(lanes, { reference: ref });
    out.warnings.push(...res.warnings);
    const cal = CloneBio.numfmt.num(N.calib) > 0 ? Q.calibrate([{ id: 'first', calibratorId: 'c', values: [{ id: 'c', value: CloneBio.numfmt.num(N.calib) }] }, { id: 'this', calibratorId: ref, values: res.rows.map(r => ({ id: r.id, value: r.normalised })) }]) : null;
    if (cal && cal.left.length) out.warnings.push('Blots not compared: ' + cal.left.map(x => x.reason).join(' '));
    const scaled = cal && cal.blots.find(b => b.id === 'this');
    res.rows.forEach((r, i) => {
      const lane = lanes[i], v = scaled ? scaled.values[i].value : r.relative;
      out.rows.set(lane.bandId, { text: v === null || v === undefined ? '–' : Number(v.toPrecision(3)).toString(), title: r.reason || ('Normalised ' + (r.normalised === null ? '–' : Number(r.normalised.toPrecision(4))) + (r.warnings.length ? '. ' + r.warnings.join(' ') : '')) });
      r.warnings.forEach(w => out.warnings.push('Lane ' + laneIndex(S.lanes.find(q => q.id === r.id)) + ': ' + w));
    });
  }
  let loads = [];
  if (N.lmode === 'series') {
    const sr = Q.seriesLoads(CloneBio.numfmt.num(N.lfirst), CloneBio.numfmt.num(N.lstep), order.length);
    if (sr.error) { if (order.length >= 3) out.warnings.push('Series: ' + sr.error); } else loads = sr.loads;
  } else loads = String(N.loads || '').split(/[\s,;]+/).filter(Boolean).map(CloneBio.numfmt.num);
  if (loads.length >= 3) {
    if (loads.length !== order.length) out.warnings.push('There are ' + loads.length + ' loads but ' + order.length + ' lanes.');
    else {
      if (N.lsig === 'lane' && !S.tp) out.warnings.push('The series is set to use the whole lane, but no total-protein picture is open.');
      const pts = order.map((l, i) => {
        const t = sorted(l)[N.target - 1];
        if (N.lsig === 'lane') { const tr = tpm && tpm.rows.get(l.id); return { load: loads[i], signal: tr ? tr.signal : NaN, saturated: !!(tr && tr.saturation && tr.saturation.saturated), bandId: t && t.id }; }
        return { load: loads[i], signal: t ? bandSig(t) : NaN, saturated: !!(t && t.sat && t.sat.saturated), bandId: t && t.id };
      }), lr = Q.autoLinearRange(pts);
      if (!lr.range) out.warnings.push('Linear range: ' + lr.reason);
      else {
        out.warnings.push('Linear range picked automatically: loads ' + lr.range.lo + ' to ' + lr.range.hi + ' (' + lr.range.points + ' points, R² ' + lr.range.r2.toFixed(3) + '). ' + lr.note);
        if (lr.setAside.length) out.warnings.push('Left out of the search: ' + lr.setAside.map(x => 'load ' + x.load + ' (' + x.reason + ')').join(', ') + '.');
        Q.flagBands(pts.filter(p => isFinite(p.signal) && !p.saturated).map(p => ({ netSum: p.signal, bandId: p.bandId })), lr.range).forEach(r => { if (r.rangeFlag !== 'inRange') out.flags.set(r.bandId, r.rangeFlag); });
      }
    }
  }
  return out;
}
function csvRel(b) { const n = computeNorm(), r = n.rows.get(b.id); return r ? r.text : ''; }
function flagHtml(b, nm) {
  let h = '';
  if (b.sat && b.sat.saturated) h += ' <b style="color:#c2410c" title="' + b.sat.saturatedPixels + ' of ' + b.sat.pixels + ' pixels are at the top of the range: this band reads low">S</b>';
  else if (b.sat && b.sat.nearSaturation) h += ' <span style="color:#c2410c" title="The brightest pixel is within 5% of the top of the range">s</span>';
  if (nm.flags.has(b.id)) h += ' <b style="color:#c2410c" title="Outside the linear range of the load series (' + nm.flags.get(b.id) + ')">L</b>';
  if (b.neg) h += ' <span style="color:#c2410c" title="' + b.neg + ' pixels are below the background">−</span>';
  return h;
}
function renderBandTable() {
  syncCalUI(); const cal = calMarkers(), nm = computeNorm();
  $('th-rel').classList.toggle('hidden', !nm.on);
  const tb = $('btbody'); tb.innerHTML = ''; const order = laneOrder(); let rows = 0;
  const lanes = S.laneSel ? order.filter(l => l.id === S.laneSel) : order;
  for (const l of lanes) {
    const bs = S.bands.filter(b => b.laneId === l.id).sort((a, b) => a.yc - b.yc);
    bs.forEach((b, i) => {
      const tr = document.createElement('tr'); if (b.id === S.bandSel) tr.className = 'sel'; const rf = (b.yc - l.y0) / Math.max(1, l.y1 - l.y0);
      tr.innerHTML = '<td>' + (l.label || laneIndex(l)) + '</td><td>' + (i + 1) + '</td><td>' + rf.toFixed(3) + '</td><td>' + sizeText(b, l, cal) + '</td><td>' + b.pct.toFixed(1) + '</td><td>' + fmtInt(b.area) + flagHtml(b, nm) + '</td>' + (nm.on ? '<td title="' + esc((nm.rows.get(b.id) || {}).title || '') + '">' + ((nm.rows.get(b.id) || {}).text || '') + '</td>' : '');
      tr.addEventListener('click', () => selectBand(b)); tb.appendChild(tr); rows++;
    });
  }
  $('bt-note').textContent = (rows ? (S.laneSel ? 'Selected lane. Click empty gel to show all lanes.' : 'All lanes. Rf = fraction of lane length from the top.') : 'No bands yet — press “Detect bands”.') + (nm.warnings.length ? ' ' + nm.warnings.join(' ') : '');
  drawProfile();
}
function drawProfile() {
  const panel = $('profile'); if (!panel.classList.contains('open')) return; const c = $('pcv'), W = c.clientWidth, H = c.clientHeight, dpr = window.devicePixelRatio || 1;
  c.width = W * dpr; c.height = H * dpr; const g = c.getContext('2d'); g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, W, H);
  const l = profLaneObj(); if (!l || !S.img) { g.fillStyle = '#94a3b8'; g.font = '13px ' + FONTS.sans; g.fillText('Detect lanes to see intensity profiles.', 16, 30); $('plbl').textContent = 'Lane profile'; return; }
  const p = getProf(l), n = p.n, L = 44, R = 12, T = 12, B = 22, pw = W - L - R, ph = H - T - B; $('plbl').textContent = 'Lane ' + laneIndex(l) + (l.label ? ' · ' + l.label : '') + ' — intensity along lane (top → bottom)';
  let mx = 0; for (let i = 0; i < n; i++) if (p.raw[i] > mx) mx = p.raw[i]; let mn = Infinity; for (let i = 0; i < n; i++) mn = Math.min(mn, p.raw[i]); mx = Math.max(mx, 1e-6); const lo = Math.min(mn, S.doBase ? Math.min(...p.base) : mn);
  const X = i => L + i / (n - 1) * pw, Y = v => T + ph - (v - lo) / (mx - lo || 1) * ph;
  { const cs = getComputedStyle(document.documentElement); g.strokeStyle = cs.getPropertyValue('--line').trim() || '#e2e8f0'; g.fillStyle = cs.getPropertyValue('--muted').trim() || '#64748b'; } g.lineWidth = 1; g.font = '10px ' + FONTS.mono; g.textAlign = 'center';
  for (let k = 0; k <= 10; k++) { const x = L + k / 10 * pw; g.beginPath(); g.moveTo(x, T); g.lineTo(x, T + ph); g.stroke(); g.fillText((k / 10).toFixed(1), x, H - 7); }
  g.textAlign = 'right'; for (let k = 0; k <= 4; k++) { const v = lo + (mx - lo) * k / 4, y = Y(v); g.beginPath(); g.moveTo(L, y); g.lineTo(L + pw, y); g.stroke(); g.fillText(CloneBio.numfmt.format(Math.round(v * 65535)), L - 4, y + 3); }
  for (const b of S.bands.filter(q => q.laneId === l.id)) { const a = X(clamp(b.y0 - p.y0, 0, n - 1)), e = X(clamp(b.y1 - p.y0, 0, n - 1)); g.fillStyle = b.id === S.bandSel ? 'rgba(232,89,12,.30)' : 'rgba(232,89,12,.14)'; g.fillRect(a, T, Math.max(1, e - a), ph); }
  if (S.doBase) { g.strokeStyle = '#94a3b8'; g.setLineDash([4, 3]); g.beginPath(); for (let i = 0; i < n; i++) { const x = X(i), y = Y(p.base[i]); i ? g.lineTo(x, y) : g.moveTo(x, y); } g.stroke(); g.setLineDash([]); }
  g.strokeStyle = ACCENT_D; g.lineWidth = 1.8; g.beginPath(); for (let i = 0; i < n; i++) { const x = X(i), y = Y(p.raw[i]); i ? g.lineTo(x, y) : g.moveTo(x, y); } g.stroke();
  g.fillStyle = '#c2410c'; g.font = '700 10px ' + FONTS.sans; g.textAlign = 'center'; S.bands.filter(q => q.laneId === l.id).sort((a, b) => a.yc - b.yc).forEach((b, i) => g.fillText(String(i + 1), X(clamp(b.yc - p.y0, 0, n - 1)), T + 9));
}
$('pcv').addEventListener('click', e => {
  const l = profLaneObj(); if (!l) return; const r = $('pcv').getBoundingClientRect(), p = getProf(l), L = 44, pw = r.width - 56, y = l.y0 + (e.clientX - r.left - L) / pw * p.n;
  let best = null, bd = 1e9; for (const b of S.bands.filter(q => q.laneId === l.id)) { const d = Math.abs(b.yc - y); if (d < bd) { bd = d; best = b; } } if (best && bd < p.n * 0.04) selectBand(best);
});
$('b-csv').addEventListener('click', () => {
  if (!S.bands.length) { toast('No bands to export'); return; }
  const rows = [['lane', 'label', 'band', 'y_centre_px', 'y_top_px', 'y_bottom_px', 'Rf', 'peak_intensity', 'integrated_density', 'percent_of_lane_bands', 'size_' + calKinds(), 'saturated', 'relative', 'background', 'original_sha256', 'total_protein_sha256']];
  const calc = calMarkers();
  for (const l of laneOrder()) S.bands.filter(b => b.laneId === l.id).sort((a, b) => a.yc - b.yc).forEach((b, i) => rows.push([laneIndex(l), '"' + (l.label || '').replace(/"/g, '""') + '"', i + 1, b.yc.toFixed(1), b.y0.toFixed(0), b.y1.toFixed(0), ((b.yc - l.y0) / (l.y1 - l.y0)).toFixed(4), Math.round(b.peak * 65535), Math.round(b.area), b.pct.toFixed(2), calc ? (() => { const r = predictSize(calc, (b.yc - l.y0) / (l.y1 - l.y0)); return r ? (r.outside ? '~' : '') + Number(r.size.toPrecision(4)) : ''; })() : '', b.sat && b.sat.saturated ? 'yes' : 'no', csvRel(b), S.bgMethod, S.prov ? S.prov.sha256 : '', S.tp ? S.tp.prov.sha256 : '']));
  saveBlob(new Blob([rows.map(r => r.join(',')).join('\n')], { type: 'text/csv' }), S.name + '_bands.csv');
});

// A report of the measurement (Wave 2 slice C, B10): text, CSV, SVG or PDF, made by core/benchreport.js from the log and the stored values
function buildReport() {
  const calc = calMarkers(), bands = [];
  for (const l of laneOrder()) S.bands.filter(b => b.laneId === l.id).sort((a, b) => a.yc - b.yc).forEach((b, i) => {
    const r = calc ? predictSize(calc, (b.yc - l.y0) / (l.y1 - l.y0)) : null;
    bands.push({ lane: laneIndex(l), label: l.label || '', band: i + 1, rf: (b.yc - l.y0) / (l.y1 - l.y0), size: r ? r.size : null, sizeOutside: !!(r && r.outside), integratedDensity: b.area, percentOfLane: b.pct, saturated: !!(b.sat && b.sat.saturated), relative: csvRel(b) || null });
  });
  return CB.benchreport.build({ title: S.name + ' (gel or blot report)', version: options && options.version ? options.version() : undefined, provenance: S.prov, log: S.log,
    notes: S.tp ? ['Total protein measured on a second picture: ' + S.tp.name + ', SHA-256 ' + S.tp.prov.sha256 + ' (read only, lanes matched lane for lane, low-percentile background in each lane).'] : [],
    settings: { polarity: curPol(), background: bgSpec(), sizeModel: calc ? (S.cal && S.cal.model ? S.cal.model : 'size calibration from markers') + ' (' + calKinds() + ')' : null, display: { black: S.black, white: S.white, gamma: S.gamma, invert: S.invert } }, bands });
}
$('b-report').addEventListener('click', e => {
  if (!S.img || !CB.benchreport) { toast('Open an image first'); return; }
  const r = e.currentTarget.getBoundingClientRect(), name = S.name + '_report', mk = (label, ext, make) => ({ label, onClick: async () => { try { const rep = buildReport(); await saveBlob(make(rep), name + '.' + ext); } catch (err) { toast('Could not save the report: ' + err.message, 6000); } } });
  CB.contextMenu.show([
    mk('Text (.txt)', 'txt', rep => new Blob([CB.benchreport.toText(rep)], { type: 'text/plain' })),
    mk('Table (.csv)', 'csv', rep => new Blob([CB.benchreport.toCsv(rep)], { type: 'text/csv' })),
    mk('Figure (.svg)', 'svg', rep => new Blob([CB.scene.toSvg(CB.figures.reportScene(rep))], { type: 'image/svg+xml' })),
    mk('Figure (.pdf)', 'pdf', rep => new Blob([CB.scene.toPdf([CB.figures.reportScene(rep)])], { type: 'application/pdf' }))
  ], r.left, r.bottom);
});

/* ---------- markup UI ---------- */
let propUndoT = 0;
function curTypeForUI() { const a = getAnno(S.sel); if (a) return a.type; return ['text', 'arrow', 'line', 'rect', 'ellipse'].includes(S.tool) ? S.tool : null; }
function syncMarkupUI() {
  const a = getAnno(S.sel), t = curTypeForUI(), st = a || S.style, d = defaults();
  const show = (id, v) => $(id).classList.toggle('hidden', !v);
  show('pr-none', !t); show('pr-color', !!t); show('pr-stroke', !!t && t !== 'text'); show('pr-head', t === 'arrow'); show('pr-fill', t === 'rect' || t === 'ellipse'); show('pr-text', t === 'text'); show('pr-actions', !!a);
  const col = (a ? a.color : (S.style.color || inkAuto())); renderSwatches(col);
  $('s-sw').value = st.width || d.width; $('v-sw').textContent = st.width || d.width; $('c-dash').checked = !!st.dash;
  ui.querySelectorAll('#gi-seg-head button').forEach(b => b.classList.toggle('on', b.dataset.v === (st.head || 'end')));
  $('c-fill').checked = !!st.fill; $('c-fillcol').value = st.fill || '#ffffff'; $('s-fa').value = Math.round((st.fillAlpha == null ? 0.3 : st.fillAlpha) * 100); $('v-fa').textContent = $('s-fa').value + '%';
  $('sel-font').value = st.font || 'sans'; $('n-size').value = st.size || d.size;
  ui.querySelectorAll('#gi-seg-style button').forEach(b => b.classList.toggle('on', !!st[b.dataset.k]));
  ui.querySelectorAll('#gi-seg-align button').forEach(b => b.classList.toggle('on', b.dataset.v === (st.align || 'left')));
  ui.querySelectorAll('#gi-seg-tbg button').forEach(b => b.classList.toggle('on', b.dataset.v === (st.tbg || 'none')));
  const r = a && a.type === 'text' ? (a.rot || 0) : (st.rot || 0); $('s-rot').value = r; $('v-rot').textContent = Math.round(r) + '°';
  $('mk-hint').textContent = a ? 'Drag to move. Handles resize' + (a.type === 'text' ? ' (corners scale the text, top handle rotates)' : '') + '. Delete removes. Double-click text to edit.' : 'Pick a tool, then click or drag on the image. Double-click text to edit it.';
}
function renderSwatches(cur) {
  const box = $('swatches'); box.innerHTML = '';
  SWATCHES.forEach(c => { const s = document.createElement('div'); s.className = 'sw' + (c.toLowerCase() === (cur || '').toLowerCase() ? ' on' : ''); s.style.background = c; s.addEventListener('click', () => applyProp('color', c)); box.appendChild(s); });
  const ci = document.createElement('input'); ci.type = 'color'; ci.value = /^#[0-9a-f]{6}$/i.test(cur) ? cur : '#ffffff'; ci.title = 'Custom colour'; ci.addEventListener('input', () => applyProp('color', ci.value)); box.appendChild(ci);
}
function applyProp(k, v) {
  if (!S.img) return; const a = getAnno(S.sel);
  if (a) { if (Date.now() - propUndoT > 700) pushUndo(); propUndoT = Date.now(); a[k] = v; if (a.type === 'text' && (k === 'size' || k === 'font' || k === 'bold' || k === 'italic')) { /* keep top-left */ } }
  if (k !== 'rot') S.style[k] = v;
  if (k === 'color' && !a) S.style.color = v;
  syncMarkupUI(); renderObjList(); positionEditor(); schedule();
}
$('s-sw').addEventListener('input', e => applyProp('width', CloneBio.numfmt.fromInput(e.target)));
$('c-dash').addEventListener('change', e => applyProp('dash', e.target.checked));
ui.querySelectorAll('#gi-seg-head button').forEach(b => b.addEventListener('click', () => applyProp('head', b.dataset.v)));
$('c-fill').addEventListener('change', e => applyProp('fill', e.target.checked ? $('c-fillcol').value : null));
$('c-fillcol').addEventListener('input', e => { $('c-fill').checked = true; applyProp('fill', e.target.value); });
$('s-fa').addEventListener('input', e => applyProp('fillAlpha', CloneBio.numfmt.fromInput(e.target) / 100));
$('sel-font').addEventListener('change', e => applyProp('font', e.target.value));
$('n-size').addEventListener('input', e => { const v = CloneBio.numfmt.fromInput(e.target); if (v >= 4) applyProp('size', v); });
ui.querySelectorAll('#gi-seg-style button').forEach(b => b.addEventListener('click', () => { const a = getAnno(S.sel), cur = a ? a[b.dataset.k] : S.style[b.dataset.k]; applyProp(b.dataset.k, !cur); }));
ui.querySelectorAll('#gi-seg-align button').forEach(b => b.addEventListener('click', () => applyProp('align', b.dataset.v)));
ui.querySelectorAll('#gi-seg-tbg button').forEach(b => b.addEventListener('click', () => applyProp('tbg', b.dataset.v)));
$('s-rot').addEventListener('input', e => applyProp('rot', CloneBio.numfmt.fromInput(e.target)));
ui.querySelectorAll('[data-rot]').forEach(b => b.addEventListener('click', () => applyProp('rot', +b.dataset.rot)));
function dupAnno() { const a = getAnno(S.sel); if (!a) return; pushUndo(); const c = cloneJ(a); c.id = nid(); const o = 14 * S.unit; if (c.type === 'line' || c.type === 'arrow') { c.x1 += o; c.x2 += o; c.y1 += o; c.y2 += o; } else { c.x += o; c.y += o; } S.annos.push(c); selectAnno(c.id); }
function delAnno() { const a = getAnno(S.sel); if (!a) return; pushUndo(); S.annos = S.annos.filter(q => q.id !== a.id); S.sel = null; syncMarkupUI(); renderObjList(); schedule(); }
function zOrder(front) { const a = getAnno(S.sel); if (!a) return; pushUndo(); S.annos = S.annos.filter(q => q.id !== a.id); front ? S.annos.push(a) : S.annos.unshift(a); renderObjList(); schedule(); }
$('b-dup').addEventListener('click', dupAnno); $('b-dup2').addEventListener('click', dupAnno); $('b-del').addEventListener('click', delAnno);
$('b-front').addEventListener('click', () => zOrder(true)); $('b-back').addEventListener('click', () => zOrder(false));
$('b-ladder').addEventListener('click', async () => {
  const o = laneOrder(); if (!o.length) { toast('Detect lanes (and bands) first'); return; }
  const first = o[0], bs = S.bands.filter(b => b.laneId === first.id).sort((a, b) => a.yc - b.yc);
  if (!bs.length) { toast('Detect bands first — labels snap to the first lane\'s bands'); return; }
  const dflt = calSizes(); const txt = await askText('Marker sizes from the top band down (comma separated):', (dflt.length ? dflt : [10000, 8000, 6000, 5000, 4000, 3000, 2000, 1500, 1000, 500]).join(',')); if (!txt) return;
  const sizes = txt.split(/[,\s;]+/).filter(Boolean); pushUndo(); const d = defaults(), gap = d.size * 0.5;
  sizes.slice(0, bs.length).forEach((s, i) => { const a = newAnno('text', { text: s, x: 0, y: 0, align: 'right', bold: false }); a.size = Math.round(d.size * 0.85); const g = textGeom(a); a.x = first.x - gap - g.w; a.y = bs[i].yc - g.h / 2; S.annos.push(a); });
  renderObjList(); schedule();
});
function renderObjList() { /* the object list was removed from the Markup panel; kept so the callers stay simple */ }

/* ---------- refresh ---------- */
function fullRefresh() {
  updateUndoBtns(); syncLevelUI(); renderLaneList(); renderObjList(); renderBandTable(); syncMarkupUI(); syncLaneStyleUI();
  if (S.img) { $('st-dim').textContent = S.img.w + ' × ' + S.img.h + ' px'; notify(); }
  schedule();
}

/* ---------- keyboard ---------- */
function isTyping(t) { return t && (t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || (t.tagName === 'INPUT' && !['range', 'checkbox', 'color', 'file'].includes(t.type))); }
onDoc('keydown', e => {
  if (!live()) return;
  if (isTyping(e.target)) return;
  const k = e.key, ctrl = e.ctrlKey || e.metaKey;
  if (k === ' ') { if (e.target && e.target.tagName === 'BUTTON') return; if (!spaceDown) { spaceDown = true; cv.style.cursor = 'grab'; } e.preventDefault(); return; }
  // Undo and Redo (Cmd/Ctrl Z, Shift Z, Y) come from CloneBio's Edit menu, like in a sequence
  if (ctrl && k.toLowerCase() === 'd') { e.preventDefault(); dupAnno(); return; }
  if (ctrl || !S.img) return;
  if (k === 'Delete' || k === 'Backspace') {
    e.preventDefault();
    if (S.sel) delAnno(); else if (S.bandSel) { pushUndo(); S.bands = S.bands.filter(b => b.id !== S.bandSel); S.bandSel = null; updatePcts(); renderBandTable(); schedule(); } else if (S.laneSel) deleteLane(S.laneSel); return;
  }
  if (k === 'Escape') { if (S.crop) cancelCrop(); else if (S.tool !== 'select') setTool('select'); else { S.sel = null; S.laneSel = null; S.bandSel = null; syncMarkupUI(); renderLaneList(); renderObjList(); renderBandTable(); schedule(); } return; }
  if (k === 'Enter' && S.crop) { applyCrop(); return; }
  if (k === 'Enter' && S.angle && !$('b-angle-apply').disabled) { e.preventDefault(); applyStraighten(); return; }       // Level by line / Straighten: Enter applies
  if (k.startsWith('Arrow')) {
    const step = e.shiftKey ? 10 : 1, dx = k === 'ArrowLeft' ? -step : k === 'ArrowRight' ? step : 0, dy = k === 'ArrowUp' ? -step : k === 'ArrowDown' ? step : 0, a = getAnno(S.sel), l = S.lanes.find(q => q.id === S.laneSel), b = S.bands.find(q => q.id === S.bandSel);
    if (a) { e.preventDefault(); if (Date.now() - propUndoT > 700) pushUndo(); propUndoT = Date.now(); if (a.type === 'line' || a.type === 'arrow') { a.x1 += dx; a.x2 += dx; a.y1 += dy; a.y2 += dy; } else { a.x += dx; a.y += dy; } schedule(); }
    else if (b && dy) { e.preventDefault(); if (Date.now() - propUndoT > 700) pushUndo(); propUndoT = Date.now(); b.y0 += dy; b.y1 += dy; recomputeBand(b); updatePcts(); renderBandTable(); schedule(); }
    else if (l && dx) { e.preventDefault(); if (Date.now() - propUndoT > 700) pushUndo(); propUndoT = Date.now(); const tg = S.group ? S.lanes : [l]; tg.forEach(q => q.x = clamp(q.x + dx, 0, S.img.w - q.w)); laneChanged(tg.map(q => q.id)); syncLaneFields(); schedule(); }
    return;
  }
  const map = { v: 'select', h: 'pan', t: 'text', a: 'arrow', l: 'line', r: 'rect', o: 'ellipse', b: 'band', c: 'crop' };
  if (map[k.toLowerCase()]) { setTool(map[k.toLowerCase()]); if (['text', 'arrow', 'line', 'rect', 'ellipse'].includes(map[k.toLowerCase()])) showTab('markup'); return; }
  if (k === '+' || k === '=') zoomAt(1.25); else if (k === '-') zoomAt(0.8); else if (k === '0') fitView(); else if (k === '1') zoomAt(1 / S.zoom);
});
onDoc('keyup', e => { if (!live()) return; if (e.key === ' ') { spaceDown = false; cv.style.cursor = S.tool === 'select' ? 'default' : ''; } });

/* ---------- export ---------- */
const CRC = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
function crc32(u8) { let c = 0xFFFFFFFF; for (let i = 0; i < u8.length; i++) c = CRC[(c ^ u8[i]) & 255] ^ (c >>> 8); return (c ^ 0xFFFFFFFF) >>> 0; }
function pngSetDpi(buf, dpi) {
  const src = new Uint8Array(buf), ppm = Math.round(dpi / 0.0254), chunk = new Uint8Array(21), dv = new DataView(chunk.buffer);
  dv.setUint32(0, 9); chunk.set([0x70, 0x48, 0x59, 0x73], 4); dv.setUint32(8, ppm); dv.setUint32(12, ppm); chunk[16] = 1; dv.setUint32(17, crc32(chunk.subarray(4, 17)));
  const out = new Uint8Array(src.length + 21); out.set(src.subarray(0, 33), 0); out.set(chunk, 33); out.set(src.subarray(33), 54); return out;
}
function encodeTiff(w, h, spp, bits, px, dpi, alpha) {
  const bpp = bits / 8, dataLen = w * h * spp * bpp; let off = 8; const dataOff = off; off += dataLen; if (off & 1) off++;
  const bpsOff = off; if (spp > 1) off += spp * 2; const xr = off; off += 8; const yr = off; off += 8; const nEnt = 12 + (alpha ? 1 : 0), ifd = off, total = ifd + 2 + nEnt * 12 + 4;
  const buf = new ArrayBuffer(total), dv = new DataView(buf), u8 = new Uint8Array(buf); u8[0] = 0x49; u8[1] = 0x49; dv.setUint16(2, 42, true); dv.setUint32(4, ifd, true);
  u8.set(new Uint8Array(px.buffer, px.byteOffset, dataLen), dataOff);
  if (spp > 1) for (let i = 0; i < spp; i++) dv.setUint16(bpsOff + 2 * i, bits, true);
  dv.setUint32(xr, dpi, true); dv.setUint32(xr + 4, 1, true); dv.setUint32(yr, dpi, true); dv.setUint32(yr + 4, 1, true);
  let p = ifd; dv.setUint16(p, nEnt, true); p += 2;
  const ent = (tag, type, count, val) => { dv.setUint16(p, tag, true); dv.setUint16(p + 2, type, true); dv.setUint32(p + 4, count, true); if (type === 3 && count === 1) dv.setUint16(p + 8, val, true); else dv.setUint32(p + 8, val, true); p += 12; };
  ent(256, 4, 1, w); ent(257, 4, 1, h); ent(258, 3, spp, spp > 1 ? bpsOff : bits); ent(259, 3, 1, 1); ent(262, 3, 1, spp >= 3 ? 2 : 1); ent(273, 4, 1, dataOff); ent(277, 3, 1, spp); ent(278, 4, 1, h); ent(279, 4, 1, dataLen); ent(282, 5, 1, xr); ent(283, 5, 1, yr); ent(296, 3, 1, 2);
  if (alpha) ent(338, 3, 1, 2);
  return new Blob([buf], { type: 'image/tiff' });
}
function exportOpts() {
  return { fmt: $('x-fmt').value, tmode: $('x-tmode').value, scale: CloneBio.numfmt.fromInput($('x-scale')), q: CloneBio.numfmt.fromInput($('x-q')) / 100, dpi: Math.max(36, CloneBio.numfmt.fromInput($('x-dpi')) || 300), ann: $('x-ann').checked, lanesUI: $('x-lanes').checked, margin: Math.max(0, CloneBio.numfmt.fromInput($('x-margin')) || 0), bg: $('x-bg').value };
}
function renderExportCanvas(o) {
  ensureDisplay(); const w = S.img.w, h = S.img.h; let x0 = 0, y0 = 0, x1 = w, y1 = h;
  if (o.ann) { const bs = S.annos.map(annBounds); if (S.showLabels) bs.push(...laneLabelBounds()); for (const b of bs) { x0 = Math.min(x0, b[0] - 2); y0 = Math.min(y0, b[1] - 2); x1 = Math.max(x1, b[2] + 2); y1 = Math.max(y1, b[3] + 2); } }
  x0 = Math.floor(x0 - o.margin); y0 = Math.floor(y0 - o.margin); x1 = Math.ceil(x1 + o.margin); y1 = Math.ceil(y1 + o.margin);
  const bw = x1 - x0, bh = y1 - y0, sc = o.scale, c = document.createElement('canvas'); c.width = Math.round(bw * sc); c.height = Math.round(bh * sc);
  const g = c.getContext('2d'), bg = o.bg === 'auto' ? edgeColor : o.bg;
  if (bg !== 'none') { g.fillStyle = bg; g.fillRect(0, 0, c.width, c.height); }
  g.scale(sc, sc); g.translate(-x0, -y0); g.imageSmoothingEnabled = sc !== 1; g.imageSmoothingQuality = 'high';
  if (S.angle) { g.save(); g.beginPath(); g.rect(0, 0, w, h); g.clip(); g.translate(w / 2, h / 2); g.rotate(S.angle * PI / 180); g.drawImage(disp, -w / 2, -h / 2); g.restore(); } else g.drawImage(disp, 0, 0);
  if (o.lanesUI) { if (S.lanes.length) drawLaneUI(g, true); if (S.bands.length) drawBandUI(g, true); }
  if (o.ann) drawMarkup(g, {});
  return c;
}
function canvasBlob(c, type, q) { return new Promise(res => c.toBlob(res, type, q)); }
async function buildExport(o) {
  const base = S.name + '_edited';
  if (o.fmt === 'tiff' && o.tmode !== 'rgb8') {
    const im = S.img, n = im.w * im.h, g16 = new Uint16Array(n), src = gray();
    if (o.tmode === 'g16v') { const lut = new Uint16Array(65536); for (let v = 0; v < 65536; v++) lut[v] = Math.round(levelFn(v) * 65535); for (let i = 0; i < n; i++) g16[i] = lut[src[i]]; } else g16.set(src);
    return { blob: encodeTiff(im.w, im.h, 1, 16, g16, o.dpi, false), name: base + '.tif' };
  }
  const c = renderExportCanvas(o);
  if (o.fmt === 'png') { const b = await canvasBlob(c, 'image/png'); return { blob: new Blob([pngSetDpi(await b.arrayBuffer(), o.dpi)], { type: 'image/png' }), name: base + '.png' }; }
  if (o.fmt === 'jpeg' || o.fmt === 'webp') {
    let cc = c; if (o.fmt === 'jpeg' && o.bg === 'none') { cc = document.createElement('canvas'); cc.width = c.width; cc.height = c.height; const g = cc.getContext('2d'); g.fillStyle = '#fff'; g.fillRect(0, 0, cc.width, cc.height); g.drawImage(c, 0, 0); }
    return { blob: await canvasBlob(cc, 'image/' + o.fmt, o.q), name: base + (o.fmt === 'jpeg' ? '.jpg' : '.webp') };
  }
  const id = c.getContext('2d').getImageData(0, 0, c.width, c.height).data, n = c.width * c.height, alpha = o.bg === 'none', spp = alpha ? 4 : 3, out = new Uint8Array(n * spp);
  for (let i = 0; i < n; i++) { out[i * spp] = id[i * 4]; out[i * spp + 1] = id[i * 4 + 1]; out[i * spp + 2] = id[i * 4 + 2]; if (alpha) out[i * spp + 3] = id[i * 4 + 3]; }
  return { blob: encodeTiff(c.width, c.height, spp, 8, out, o.dpi, alpha), name: base + '.tif' };
}
function updateExportUI() {
  const f = $('x-fmt').value, tm = $('x-tmode').value, is16 = f === 'tiff' && tm !== 'rgb8';
  $('x-tiffbox').classList.toggle('hidden', f !== 'tiff'); $('x-markbox').classList.toggle('hidden', is16); $('x-scalebox').classList.toggle('hidden', is16);
  $('x-qbox').classList.toggle('hidden', !(f === 'jpeg' || f === 'webp')); $('x-dpibox').classList.toggle('hidden', f === 'jpeg');
  let t = ''; if (S.img) { t = S.img.w + ' × ' + S.img.h + ' px source. '; if (is16) t += tm === 'g16v' ? 'Levels, gamma and invert are baked into 16-bit values; markup is not included.' : 'Untouched intensity data (after any crop/rotation) — best for quantification elsewhere (ImageJ, etc.).'; else if (f === 'png' || f === 'tiff') t += 'Lossless. Annotations outside the gel automatically extend the canvas.'; if (S.angle && is16) t += ' Pending straighten is not applied here — press Apply first.'; if (S.img.nc === 3 && is16) t += ' Colour source converted to grey.'; }
  $('x-info').textContent = t;
}
['x-fmt', 'x-tmode'].forEach(id => $(id).addEventListener('change', updateExportUI));
['x-fmt', 'x-tmode', 'x-dpi', 'x-scale', 'x-q', 'x-ann', 'x-lanes', 'x-margin', 'x-bg'].forEach(id => $(id).addEventListener('change', () => { if (S.img) markDirty(); }));
$('b-copy').addEventListener('click', async () => { try { if (!S.img) { toast('Open an image first'); return; } const o = exportOpts(); o.fmt = 'png'; const c = renderExportCanvas(o), b = await canvasBlob(c, 'image/png'); await navigator.clipboard.write([new ClipboardItem({ 'image/png': b })]); toast('Copied to the clipboard'); } catch (err) { toast('Could not copy: ' + err.message); } });
// File > Save and Save As: the first save of an image asks where (named <name>_edited, so the original photo is never written over);
// after that Save writes to the same file. The file type picked in the window decides TIFF, PNG or JPEG.
async function save(o) {
  o = o || {};
  if (!S.img) return null;
  let dest = o.path && !o.askWhere ? { path: o.path } : null;
  if (!dest) { dest = await options.chooseImage(S.name + '_edited', $('x-fmt').value); if (!dest) return null; }
  const ext = (dest.path.split('.').pop() || '').toLowerCase(), fmt = ext === 'png' ? 'png' : /^jpe?g$/.test(ext) ? 'jpeg' : 'tiff';
  $('x-fmt').value = fmt; updateExportUI();
  const r = await buildExport(Object.assign(exportOpts(), { fmt }));
  const res = await options.writeImage(dest.path, new Uint8Array(await r.blob.arrayBuffer()));
  S.dirty = false; notify();
  toast('Saved ' + (res && res.name || r.name) + ' (' + (r.blob.size / 1048576).toFixed(1) + ' MB)');
  return Object.assign({ format: fmt }, res, { path: dest.path });
}
/* ---------- init ---------- */
setTool('select'); applySettings(); syncLevelUI(); renderSwatches(S.style.color || '#ffffff'); updateUndoBtns(); syncMarkupUI(); schedule();

    new ResizeObserver(() => { if (S.img && vp.clientWidth > 0) { if (S.fitted) fitView(); else schedule(); } }).observe(vp);
    return {
      // a file from the Open dialog, a drop or the folder pane: { name, bytes }
      loadFile(f) { handleFile(new File([f.bytes], f.name)); },
      save, say: toast, isDirty: () => !!S.dirty, hasImage: () => !!S.img, undo, redo,
      refresh() { schedule(); },
      destroy() { offs.forEach(f => f()); ui.remove(); }
    };
  }

  V.createGelImageTab = createGelImageTab;
})(self);
