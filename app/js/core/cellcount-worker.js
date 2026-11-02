// Runs the cell counter (core/cellcount.js) off the page's main thread, so the screen stays smooth while a big picture is counted.
//   { type: 'load', width, height, data }   the picture's RGBA bytes, kept here for the runs that follow
//   { type: 'run', id, options }            -> { id, result }  (or { id, error })
importScripts('cellcount.js');
let img = null;
self.onmessage = e => {
  const m = e.data;
  if (m.type === 'load') { img = { width: m.width, height: m.height, data: new Uint8ClampedArray(m.data) }; return; }
  if (m.type === 'run') {
    try { self.postMessage({ id: m.id, result: self.CloneBio.cellcount.analyse(img, m.options) }); }
    catch (err) { self.postMessage({ id: m.id, error: String(err && err.message || err) }); }
  }
};
