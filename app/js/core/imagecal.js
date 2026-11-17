// @ts-check
// Picture scale, scale bars, z-projection and regions of interest (Wave 2 slice C, B15). Pure functions on bytes and typed arrays.
//
//   const I = CloneBio.imagecal;
//   I.readCalibration(bytes)                  -> { source: 'png'|'tiff'|'jpeg', pixelsPerUnit, unit, umPerPixel, umPerPixelY } | { umPerPixel: null, reason }
//   I.fromKnownLength(pixels, length, unit)   -> { umPerPixel } | { error }
//   I.scaleBar(umPerPixel, maxWidthPx)        -> { lengthUm, widthPx, label } | { error }
//   I.zProject(planes, mode)                  'max' | 'mean' | 'sum' over equal-size planes -> Float64Array
//   I.roiStats(raw, w, h, rois)               rectangles and ellipses: area, sum, mean, min, max
//
// What is read, from the published format descriptions: PNG `pHYs` (pixels per unit in X and Y, unit 1 = metre; PNG specification section on pHYs);
// TIFF 6.0 tags XResolution (282), YResolution (283) and ResolutionUnit (296: 1 none, 2 inch, 3 centimetre) in the first image directory, either byte order;
// JPEG JFIF 1.02 APP0 density (units 0 none, 1 dots per inch, 2 dots per centimetre). A file with no unit gives an aspect ratio only, never a size, so nothing
// is guessed. A microscope's own file may keep its scale elsewhere (in a private tag or a sidecar); then the scale has to be typed or measured from a known length.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).imagecal = api;
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';
  /** @type {any} */
  const I = {};
  const none = (/** @type {string} */ reason) => ({ source: null, umPerPixel: null, reason });
  const UM = { nm: 1e-3, um: 1, mm: 1e3, cm: 1e4, m: 1e6 };
  const PER = { inch: 25400, cm: 10000, metre: 1e6 };

  function png(/** @type {Uint8Array} */ b) {
    const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
    let p = 8;
    while (p + 12 <= b.length) {
      const len = dv.getUint32(p), type = String.fromCharCode(b[p + 4], b[p + 5], b[p + 6], b[p + 7]);
      if (type === 'IDAT' || type === 'IEND') break;
      if (type === 'pHYs') {
        if (len < 9 || p + 8 + 9 > b.length) return none('The PNG resolution chunk is cut short.');
        const x = dv.getUint32(p + 8), y = dv.getUint32(p + 12), unit = b[p + 16];
        if (unit !== 1) return none('The PNG records only the shape of a pixel, not a size (no unit).');
        if (!x || !y) return none('The PNG resolution is zero.');
        return { source: 'png', pixelsPerUnit: x, unit: 'metre', umPerPixel: PER.metre / x, umPerPixelY: PER.metre / y };
      }
      p += 12 + len;
    }
    return none('The PNG has no resolution chunk.');
  }
  function jpeg(/** @type {Uint8Array} */ b) {
    let p = 2;
    while (p + 4 <= b.length && b[p] === 0xff) {
      const marker = b[p + 1], len = (b[p + 2] << 8) | b[p + 3];
      if (marker === 0xda) break;
      if (marker === 0xe0 && len >= 16 && p + 4 + 12 <= b.length && b[p + 4] === 0x4a && b[p + 5] === 0x46 && b[p + 6] === 0x49 && b[p + 7] === 0x46 && b[p + 8] === 0) {
        const units = b[p + 11], x = (b[p + 12] << 8) | b[p + 13], y = (b[p + 14] << 8) | b[p + 15];
        if (units !== 1 && units !== 2) return none('The JPEG records only the shape of a pixel, not a size (no unit).');
        if (!x || !y) return none('The JPEG resolution is zero.');
        const k = units === 1 ? PER.inch : PER.cm;
        return { source: 'jpeg', pixelsPerUnit: x, unit: units === 1 ? 'inch' : 'cm', umPerPixel: k / x, umPerPixelY: k / y };
      }
      p += 2 + len;
    }
    return none('The JPEG has no JFIF resolution.');
  }
  function tiff(/** @type {Uint8Array} */ b) {
    const dv = new DataView(b.buffer, b.byteOffset, b.byteLength), le = b[0] === 0x49;
    if (dv.getUint16(2, le) !== 42) return none('Not a TIFF file.');
    const ifd = dv.getUint32(4, le);
    if (ifd + 2 > b.length) return none('The TIFF directory is outside the file.');
    const n = dv.getUint16(ifd, le), vals = /** @type {any} */ ({});
    for (let i = 0; i < n; i++) {
      const e = ifd + 2 + i * 12;
      if (e + 12 > b.length) return none('The TIFF directory is cut short.');
      const tag = dv.getUint16(e, le), type = dv.getUint16(e + 2, le);
      if (tag === 282 || tag === 283) {
        if (type !== 5) continue;
        const off = dv.getUint32(e + 8, le);
        if (off + 8 > b.length) return none('The TIFF resolution value is outside the file.');
        const num = dv.getUint32(off, le), den = dv.getUint32(off + 4, le);
        if (den) vals[tag] = num / den;
      } else if (tag === 296 && type === 3) vals.unit = dv.getUint16(e + 8, le);
    }
    const unit = vals.unit === undefined ? 2 : vals.unit;            // TIFF 6.0 says the default unit is inch when the tag is absent
    if (unit === 1) return none('The TIFF records only the shape of a pixel, not a size (no unit).');
    if (unit !== 2 && unit !== 3) return none('The TIFF resolution unit is not one this reader knows.');
    if (!(vals[282] > 0)) return none('The TIFF has no resolution.');
    const k = unit === 2 ? PER.inch : PER.cm;
    return { source: 'tiff', pixelsPerUnit: vals[282], unit: unit === 2 ? 'inch' : 'cm', umPerPixel: k / vals[282], umPerPixelY: vals[283] > 0 ? k / vals[283] : null };
  }
  /** @param {any} bytes @returns {any} */
  I.readCalibration = function (bytes) {
    try {
      const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
      if (b.length >= 16 && b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47) return png(b);
      if (b.length >= 4 && b[0] === 0xff && b[1] === 0xd8) return jpeg(b);
      if (b.length >= 8 && ((b[0] === 0x49 && b[1] === 0x49) || (b[0] === 0x4d && b[1] === 0x4d))) return tiff(b);
      return none('The picture format has no scale this reader knows.');
    } catch (_) { return none('The file ended before its scale could be read.'); }
  };

  /** @returns {any} */
  I.fromKnownLength = function (/** @type {number} */ pixels, /** @type {number} */ length, /** @type {string} */ unit) {
    if (!(pixels > 0)) return { error: 'The measured distance in pixels must be more than zero.' };
    if (!(length > 0)) return { error: 'The known length must be more than zero.' };
    const k = /** @type {any} */ (UM)[unit];
    if (!k) return { error: 'The unit must be one of nm, um, mm, cm or m.' };
    return { umPerPixel: length * k / pixels };
  };

  /** @returns {any} */
  I.scaleBar = function (/** @type {number} */ umPerPixel, /** @type {number} */ maxWidthPx) {
    if (!(umPerPixel > 0) || !(maxWidthPx > 0)) return { error: 'A scale bar needs a scale and a width.' };
    const maxUm = maxWidthPx * umPerPixel * (1 + 1e-9);
    let best = 0;
    for (let k = Math.floor(Math.log10(maxUm)) + 1; k >= Math.floor(Math.log10(maxUm)) - 2; k--) for (const m of [5, 2, 1]) { const L = m * Math.pow(10, k); if (L <= maxUm && L > best) best = L; }
    if (!best) return { error: 'The bar would be too small to draw.' };
    const label = best < 1 ? (best * 1000) + ' nm' : best < 1000 ? best + ' µm' : (best / 1000) + ' mm';
    return { lengthUm: best, widthPx: best / umPerPixel, label };
  };

  /** @param {ArrayLike<number>[]} planes @param {string} mode @returns {any} */
  I.zProject = function (planes, mode) {
    if (!Array.isArray(planes) || !planes.length) throw Object.assign(new Error('A z-projection needs at least one plane.'), { code: 'NO_PLANES' });
    if (mode !== 'max' && mode !== 'mean' && mode !== 'sum') throw Object.assign(new Error('The projection is max, mean or sum.'), { code: 'BAD_MODE' });
    const n = planes[0].length;
    if (planes.some(p => p.length !== n)) throw Object.assign(new Error('All planes must be the same size.'), { code: 'UNEQUAL_PLANES' });
    const out = new Float64Array(n);
    for (let i = 0; i < n; i++) {
      let v = mode === 'max' ? -Infinity : 0;
      for (const p of planes) { if (mode === 'max') { if (p[i] > v) v = p[i]; } else v += p[i]; }
      out[i] = mode === 'mean' ? v / planes.length : v;
    }
    return out;
  };

  /** @param {ArrayLike<number>} raw @param {number} w @param {number} h @param {any[]} rois @returns {any[]} */
  I.roiStats = function (raw, w, h, rois) {
    if (!(w > 0 && h > 0) || raw.length < w * h) throw Object.assign(new Error('The picture size does not match its pixels.'), { code: 'BAD_SIZE' });
    return (rois || []).map((r, index) => {
      let x0, y0, x1, y1;
      if (r && r.type === 'rect') { x0 = r.x0; y0 = r.y0; x1 = r.x1; y1 = r.y1; }
      else if (r && r.type === 'ellipse' && r.rx > 0 && r.ry > 0) { x0 = Math.floor(r.cx - r.rx); x1 = Math.ceil(r.cx + r.rx); y0 = Math.floor(r.cy - r.ry); y1 = Math.ceil(r.cy + r.ry); }
      else throw Object.assign(new Error('Region ' + (index + 1) + ' is not a rectangle or an ellipse.'), { code: 'BAD_ROI' });
      if (![x0, y0, x1, y1].every(Number.isFinite) || x1 <= x0 || y1 <= y0) throw Object.assign(new Error('Region ' + (index + 1) + ' has no area.'), { code: 'BAD_ROI' });
      const cx0 = Math.max(0, x0), cy0 = Math.max(0, y0), cx1 = Math.min(w, x1), cy1 = Math.min(h, y1);
      if (cx1 <= cx0 || cy1 <= cy0) throw Object.assign(new Error('Region ' + (index + 1) + ' is outside the picture.'), { code: 'ROI_OUTSIDE' });
      let area = 0, sum = 0, min = Infinity, max = -Infinity;
      for (let y = cy0; y < cy1; y++) for (let x = cx0; x < cx1; x++) {
        if (r.type === 'ellipse') { const dx = (x + 0.5 - r.cx) / r.rx, dy = (y + 0.5 - r.cy) / r.ry; if (dx * dx + dy * dy > 1) continue; }
        const v = raw[y * w + x]; area++; sum += v; if (v < min) min = v; if (v > max) max = v;
      }
      return { index, type: r.type, name: r.name || 'Region ' + (index + 1), area, sum, mean: area ? sum / area : null, min: area ? min : null, max: area ? max : null, clipped: cx0 !== x0 || cy0 !== y0 || cx1 !== x1 || cy1 !== y1 };
    });
  };
  return I;
});
