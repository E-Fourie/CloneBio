// @ts-check
// A report of a gel or blot measurement that a reviewer can follow (Wave 2 slice C, B10). Pure functions; no clock (a time stamp, if any, comes from the edit log).
//
//   const R = CloneBio.benchreport;
//   R.build({ title, version, provenance, log, settings, bands, ladder, notes }) -> report
//   R.toText(report)  -> plain text         R.toCsv(report) -> one row per band, every field quoted
//   figures.reportScene(report)             -> a scene for scene.toSvg / scene.toPdf (see figures.js)
//
// input.provenance is blot.provenance(...) of the original file; input.log is a blot edit log (or its entries); input.settings is
// { polarity, background: { method, ... }, sizeModel, display: { black, white, gamma, invert } }; input.bands is
// [{ lane, label, band, rf, size, sizeOutside, integratedDensity, percentOfLane, saturated, relative }]; input.ladder is { name, unit, source, verified }.
// The findings about resampling and display come from blot.integrity, so the report says what the log says and nothing else.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const blot = (typeof module === 'object' && module.exports) ? require('./blot.js') : root.CloneBio.blot;
  const api = factory(blot);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).benchreport = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ blot) {
  'use strict';
  /** @type {any} */
  const R = {};
  const show = (/** @type {any} */ v) => (v === null || v === undefined || v === '' ? 'not recorded' : String(v));
  const num = (/** @type {any} */ v, /** @type {number} */ d) => (Number.isFinite(v) ? Number(v.toFixed(d)) : null);

  /** @param {any} input @returns {any} */
  R.build = function (input) {
    input = input || {};
    const prov = input.provenance || null, s = input.settings || {}, bg = s.background || { method: 'none' };
    const entries = input.log ? (Array.isArray(input.log) ? input.log : input.log.entries()) : [];
    const integrity = blot.integrity(entries, s.display || {});
    const edits = entries.map((/** @type {any} */ e) => ({ n: e.n, op: e.op, cls: e.cls, params: e.params, at: e.at }));
    const bands = (input.bands || []).map((/** @type {any} */ b) => ({ lane: b.lane, label: b.label || '', band: b.band, rf: num(b.rf, 4), size: Number.isFinite(b.size) ? Number(b.size.toPrecision(4)) : null, sizeOutside: !!b.sizeOutside,
      integratedDensity: num(b.integratedDensity, 0), percentOfLane: num(b.percentOfLane, 2), saturated: !!b.saturated, relative: b.relative === undefined || b.relative === null ? null : b.relative }));
    const software = { name: 'CloneBio', version: show(input.version) };
    const original = prov ? { name: prov.name, bytes: prov.bytes, sha256: prov.sha256, width: prov.width, height: prov.height, bitDepth: prov.bitDepth, channels: prov.channels } : null;
    const ladder = input.ladder ? { name: input.ladder.name, unit: input.ladder.unit, source: input.ladder.source || null, verified: !!input.ladder.verified } : null;
    const sections = [];
    sections.push({ heading: 'What was measured', lines: original ? ['File: ' + original.name, 'SHA-256 of the original file: ' + original.sha256, 'Size of the file: ' + original.bytes + ' bytes; picture ' + original.width + ' by ' + original.height + ' pixels, ' + show(original.bitDepth) + ' bits, ' + show(original.channels) + ' channel(s)']
      : ['The original file was not recorded for this picture, so the measurements cannot be tied to a file.'] });
    sections.push({ heading: 'Settings', lines: ['Polarity: ' + show(s.polarity), 'Background method: ' + show(bg.method) + (Object.keys(bg).filter(k => k !== 'method').length ? ' (' + Object.keys(bg).filter(k => k !== 'method').map(k => k + ' ' + bg[k]).join(', ') + ')' : ''),
      'Size model: ' + show(s.sizeModel) + (ladder ? '; ladder ' + show(ladder.name) + ' in ' + show(ladder.unit) + (ladder.verified ? ' (source: ' + show(ladder.source) + ')' : ' (sizes not verified against a source: ' + (ladder.source ? ladder.source : 'no source recorded') + ')') : '')] });
    sections.push({ heading: 'What was done to the picture', lines: (edits.length ? edits.map((/** @type {any} */ e) => e.n + '. ' + e.op + ' (' + e.cls + ')' + (e.params && Object.keys(e.params).length ? ' ' + JSON.stringify(e.params) : '') + (e.at ? ' at ' + e.at : '')) : ['No edits were logged.']) });
    sections.push({ heading: 'Integrity findings', lines: integrity.notes.concat([integrity.figureNote]) });
    sections.push({ heading: 'Bands', lines: bands.length ? bands.map((/** @type {any} */ b) => 'Lane ' + b.lane + (b.label ? ' (' + b.label + ')' : '') + ', band ' + b.band + ': Rf ' + show(b.rf) + (b.size !== null ? ', size ' + (b.sizeOutside ? '~' : '') + b.size : '') + ', integrated density ' + show(b.integratedDensity) + ', ' + show(b.percentOfLane) + '% of the lane' + (b.relative !== null ? ', relative ' + b.relative : '') + (b.saturated ? ', SATURATED' : '')) : ['No bands were measured.'] });
    if (input.notes && input.notes.length) sections.push({ heading: 'Notes', lines: input.notes.map(String) });
    sections.push({ heading: 'Software', lines: [software.name + ' version ' + software.version + '. Measurements were made on the stored pixel values, not on what the screen shows.'] });
    return { title: input.title || (original ? original.name : 'Gel or blot report'), software, original, settings: { polarity: s.polarity || null, background: bg, sizeModel: s.sizeModel || null, display: s.display || null }, ladder, edits, integrity, bands, notes: input.notes || [], sections };
  };

  R.toText = function (/** @type {any} */ report) {
    const out = [report.title, '='.repeat(Math.min(60, report.title.length)), ''];
    for (const s of report.sections) { out.push(s.heading, '-'.repeat(s.heading.length)); for (const l of s.lines) out.push(l); out.push(''); }
    return out.join('\n');
  };

  const cell = (/** @type {any} */ v) => { let t = v === null || v === undefined ? '' : String(v); if (/^[=+\-@\t\r]/.test(t) && !/^-?\d+(\.\d+)?$/.test(t)) t = "'" + t; return '"' + t.replace(/"/g, '""') + '"'; };
  R.CSV_COLUMNS = ['lane', 'label', 'band', 'rf', 'size', 'size_outside_markers', 'integrated_density', 'percent_of_lane', 'saturated', 'relative', 'background_method', 'polarity', 'original_sha256', 'software_version'];
  R.toCsv = function (/** @type {any} */ report) {
    const rows = [R.CSV_COLUMNS.map(cell).join(',')];
    for (const b of report.bands) rows.push([b.lane, b.label, b.band, b.rf, b.size, b.sizeOutside ? 'yes' : 'no', b.integratedDensity, b.percentOfLane, b.saturated ? 'yes' : 'no', b.relative, report.settings.background.method, report.settings.polarity, report.original ? report.original.sha256 : '', report.software.version].map(cell).join(','));
    return rows.join('\n') + '\n';
  };
  return R;
});
