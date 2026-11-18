// @ts-check
// Plates: geometry (96 and 384 wells), plate maps, and plain-text imports of plate-reader and qPCR instrument exports (Wave 2 slice C, B17 and L9).
//
//   const P = CloneBio.plate;
//   P.FORMATS                         { 96: { rows: 8, cols: 12 }, 384: { rows: 16, cols: 24 } }
//   P.wellName(row, col)              (0-based) -> 'A1';  P.parseWell('B07', fmt?) -> { row, col, name }
//   P.range('A1:B3,H12', fmt)         -> ['A1','A2','A3','B1','B2','B3','H12']
//   P.wells(fmt)                      every well, row by row
//   P.createMap(fmt) / P.assign(map, spec, { role, sample, conc }) / P.mapToCsv(map) / P.mapFromCsv(text, fmt?) / P.replicateGroups(map, values)
//   P.parsePlateText(text, opts)      a plate-reader export as a grid or a list -> { layout, format, preamble, values, wells, flags, plates }
//   P.parseQpcrText(text, opts)       a table of wells with a quantification cycle -> { preamble, columns, rows: [{ well, sample, target, cq, undetermined }] }
//   P.qpcrGroups(rows)                replicates by sample and target, summarised
//
// The header words each reader accepts are in P.HEADERS. They were written from the general shape of such exports and not compared with any instrument's own
// file (UNVERIFIED): a header the readers do not know is an error that lists the headers found and the ones accepted, never a guess. Over-range markers and empty
// cells become null and are listed in `flags`; "Undetermined" is null with undetermined: true, never 0 or 40. Every error is a ReadError with a `code` and,
// where there is one, the 1-based `line`. Input over `maxChars` (5,000,000), with a zero byte, or with a line over `maxLineLength` (100,000) is refused.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const rs = (typeof module === 'object' && module.exports) ? require('./repstats.js') : root.CloneBio.repstats;
  const api = factory(rs);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).plate = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ rs) {
  'use strict';
  /** @type {any} */
  const P = {};
  P.FORMATS = { 96: { rows: 8, cols: 12 }, 384: { rows: 16, cols: 24 } };
  P.ROLES = ['blank', 'standard', 'sample', 'control', 'empty'];
  P.HEADERS = {
    well: ['well', 'well position', 'well id', 'well name', 'position', 'pos'],
    value: ['value', 'od', 'absorbance', 'signal', 'rfu', 'rlu', 'raw', 'reading', 'result', 'intensity'],
    sample: ['sample', 'sample name', 'sample id', 'name', 'content'],
    conc: ['concentration', 'conc', 'conc.'],
    target: ['target', 'target name', 'detector', 'gene', 'assay'],
    cq: ['cq', 'ct', 'cp', 'c(t)', 'cycle threshold', 'quantification cycle'],
    temperature: ['temperature', 'temp', 'temp.', 'temperature (c)', 'temperature (°c)', 't (c)', 't (°c)', 'temp (c)', 'temp (°c)'],
    melt: ['-d(rfu)/dt', '-dfluorescence/dt', '-df/dt', '-d(f)/dt', 'derivative', 'fluorescence', 'rfu', 'signal', 'value', 'df/dt']
  };
  P.LIMITS = { maxChars: 5000000, maxLineLength: 100000 };

  class ReadError extends Error {
    /** @param {string} code @param {string} message @param {number} [line] */
    constructor(code, message, line) { super((line ? 'Line ' + line + ': ' : '') + message); this.code = code; this.line = line || 0; }
  }
  P.ReadError = ReadError;
  const fail = (/** @type {string} */ code, /** @type {string} */ msg, /** @type {number} */ line = 0) => { throw new ReadError(code, msg, line); };

  /* ---- geometry ---- */
  const fmtOf = (/** @type {any} */ fmt) => { const f = P.FORMATS[fmt || 384]; if (!f) fail('BAD_FORMAT', 'A plate has 96 or 384 wells.'); return f; };
  const rowLetter = (/** @type {number} */ r) => String.fromCharCode(65 + r);
  P.wellName = function (/** @type {number} */ row, /** @type {number} */ col, /** @type {number} */ fmt) {
    const f = fmtOf(fmt);
    if (!Number.isInteger(row) || !Number.isInteger(col) || row < 0 || col < 0 || row >= f.rows || col >= f.cols) fail('BAD_WELL', 'Row ' + row + ', column ' + col + ' is outside a ' + (fmt || 384) + '-well plate.');
    return rowLetter(row) + (col + 1);
  };
  /** @returns {{ row: number, col: number, name: string }} */
  P.parseWell = function (/** @type {string} */ text, /** @type {number} */ fmt) {
    const m = /^([A-Pa-p])\s*0*(\d{1,2})$/.exec(String(text).trim());
    if (!m) fail('BAD_WELL', '"' + String(text).slice(0, 20) + '" is not a well name such as A1 or H12.');
    const row = m[1].toUpperCase().charCodeAt(0) - 65, col = Number(m[2]) - 1;
    if (col < 0) fail('BAD_WELL', 'Column numbers start at 1.');
    const f = fmtOf(fmt);
    if (row >= f.rows || col >= f.cols) fail('BAD_WELL', String(text).trim() + ' is outside a ' + (fmt || 384) + '-well plate.');
    return { row, col, name: rowLetter(row) + (col + 1) };
  };
  P.wells = function (/** @type {number} */ fmt) { const f = fmtOf(fmt), out = []; for (let r = 0; r < f.rows; r++) for (let c = 0; c < f.cols; c++) out.push(rowLetter(r) + (c + 1)); return out; };
  /** @returns {string[]} */
  P.range = function (/** @type {string} */ spec, /** @type {number} */ fmt) {
    const out = [];
    for (const part of String(spec).split(',').map(s => s.trim()).filter(Boolean)) {
      const ab = part.split(':');
      if (ab.length > 2) fail('BAD_RANGE', '"' + part + '" is not a range such as A1:B3.');
      const a = P.parseWell(ab[0], fmt), b = P.parseWell(ab[ab.length - 1], fmt);
      for (let r = Math.min(a.row, b.row); r <= Math.max(a.row, b.row); r++) for (let c = Math.min(a.col, b.col); c <= Math.max(a.col, b.col); c++) out.push(rowLetter(r) + (c + 1));
    }
    return out;
  };

  /* ---- plate map ---- */
  P.createMap = function (/** @type {number} */ fmt) { fmtOf(fmt); return { format: fmt || 384, wells: /** @type {any} */ ({}) }; };
  /** @returns {any} */
  P.assign = function (/** @type {any} */ map, /** @type {string} */ spec, /** @type {any} */ o) {
    o = o || {};
    if (!P.ROLES.includes(o.role)) fail('BAD_ROLE', 'A well is one of: ' + P.ROLES.join(', ') + '.');
    const conc = o.conc === undefined || o.conc === null || o.conc === '' ? null : Number(o.conc);
    if (conc !== null && !(conc >= 0 && Number.isFinite(conc))) fail('BAD_CONC', 'A concentration is a number, zero or more.');
    const wells = Object.assign({}, map.wells);
    for (const w of P.range(spec, map.format)) wells[w] = { role: o.role, sample: o.sample === undefined ? '' : String(o.sample), conc };
    return { format: map.format, wells };
  };
  const q = (/** @type {any} */ v) => '"' + String(v === null || v === undefined ? '' : v).replace(/"/g, '""') + '"';
  P.mapToCsv = function (/** @type {any} */ map) {
    const order = P.wells(map.format), rows = ['"well","role","sample","concentration"'];
    for (const w of order) { const e = map.wells[w]; if (e) rows.push([q(w), q(e.role), q(e.sample), q(e.conc)].join(',')); }
    return rows.join('\n') + '\n';
  };
  /** one CSV line into fields, honouring double quotes */
  function splitLine(/** @type {string} */ line, /** @type {string} */ d) {
    const out = []; let cur = '', inq = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (inq) { if (ch === '"') { if (line[i + 1] === '"') { cur += '"'; i++; } else inq = false; } else cur += ch; }
      else if (ch === '"' && cur === '') inq = true;
      else if (ch === d) { out.push(cur); cur = ''; }
      else cur += ch;
    }
    out.push(cur); return out;
  }
  function lines(/** @type {any} */ text, /** @type {any} */ o) {
    if (typeof text !== 'string') fail('NOT_TEXT', 'The input is not text.');
    const lim = Object.assign({}, P.LIMITS, o || {});
    if (text.length > lim.maxChars) fail('TOO_BIG', 'The file is over ' + lim.maxChars.toLocaleString('en-US') + ' characters; it is not read.');
    if (text.indexOf('\u0000') >= 0) fail('NOT_TEXT', 'The file holds a zero byte, so it is not a text export.');
    const out = text.replace(/^﻿/, '').split(/\r\n|\r|\n/);
    out.forEach((l, i) => { if (l.length > lim.maxLineLength) fail('LINE_TOO_LONG', 'The line is over ' + lim.maxLineLength.toLocaleString('en-US') + ' characters.', i + 1); });
    return out;
  }
  P.mapFromCsv = function (/** @type {string} */ text, /** @type {number} */ fmt) {
    const ls = lines(text).filter(l => l.trim() !== '');
    if (!ls.length) fail('EMPTY', 'The plate map file is empty.');
    const head = splitLine(ls[0], ',').map(h => h.trim().toLowerCase()), iw = head.indexOf('well'), ir = head.indexOf('role'), is = head.indexOf('sample'), ic = head.indexOf('concentration');
    if (iw < 0 || ir < 0) fail('UNKNOWN_HEADER', 'A plate map needs the columns well and role; found: ' + head.join(', ') + '.', 1);
    let map = P.createMap(fmt || 96);
    for (let i = 1; i < ls.length; i++) {
      const f = splitLine(ls[i], ',');
      if (fmt === undefined) { try { P.parseWell(f[iw], map.format); } catch (_) { map = Object.assign(P.createMap(384), { wells: map.wells }); } }
      try { map = P.assign(map, f[iw], { role: (f[ir] || '').trim(), sample: is >= 0 ? f[is] : '', conc: ic >= 0 ? f[ic] : null }); }
      catch (e) { throw new ReadError(/** @type {any} */ (e).code || 'BAD_ROW', /** @type {any} */ (e).message, i + 1); }
    }
    return map;
  };
  /** replicates: the wells with the same role and sample name. values: { well: number|null } */
  P.replicateGroups = function (/** @type {any} */ map, /** @type {any} */ values) {
    /** @type {any} */ const groups = {};
    for (const w of P.wells(map.format)) {
      const e = map.wells[w]; if (!e || e.role === 'empty') continue;
      const key = e.role + '␟' + e.sample + '␟' + (e.conc === null ? '' : e.conc);
      const g = groups[key] = groups[key] || { role: e.role, sample: e.sample, conc: e.conc, wells: [], values: [] };
      g.wells.push(w); const v = values && values[w]; if (typeof v === 'number' && Number.isFinite(v)) g.values.push(v);
    }
    return Object.keys(groups).map(k => Object.assign(groups[k], { summary: rs.summarise(groups[k].values) }));
  };

  /* ---- imports ---- */
  function delimiterOf(/** @type {string[]} */ ls) {
    let best = ',', bestN = -1;
    for (const d of ['\t', ';', ',']) { let n = 0; for (const l of ls) if (l.indexOf(d) >= 0) n++; if (n > bestN) { best = d; bestN = n; } }
    return best;
  }
  const OVER = /^(ovrflw|overflow|over|ovr|\?+|#+|sat|saturated|oor|out of range|>>+)$/i;
  function number(/** @type {string} */ raw, /** @type {string} */ d, /** @type {number} */ line, /** @type {string} */ where) {
    let t = raw.trim();
    if (t === '') return { v: null, flag: 'empty' };
    if (OVER.test(t)) return { v: null, flag: 'overflow' };
    if ((d === ';' || d === '\t') && /^-?\d+,\d+$/.test(t)) t = t.replace(',', '.');   // a decimal comma in a file whose columns are not split by commas
    if (!/^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/.test(t)) fail('BAD_VALUE', '"' + raw.trim().slice(0, 30) + '" at ' + where + ' is not a number.', line);
    return { v: Number(t), flag: null };
  }
  const wellAt = (/** @type {any} */ t, /** @type {number} */ line) => { try { return P.parseWell(t === undefined ? '' : t, 384).name; } catch (e) { throw new ReadError(/** @type {any} */ (e).code, /** @type {any} */ (e).message, line); } };
  const norm = (/** @type {string} */ s) => s.trim().toLowerCase().replace(/\s+/g, ' ');
  const idx = (/** @type {string[]} */ head, /** @type {string[]} */ names) => { for (const n of names) { const i = head.indexOf(n); if (i >= 0) return i; } return -1; };
  const accepted = (/** @type {string[]} */ ...keys) => keys.map(k => P.HEADERS[k].join(' / ')).join('; ');

  /** @returns {any} */
  P.parsePlateText = function (/** @type {string} */ text, /** @type {any} */ opts) {
    const ls = lines(text, opts), d = delimiterOf(ls.filter(l => l.trim() !== ''));
    const flags = [];
    // a list: a header row with a well column
    for (let i = 0; i < ls.length; i++) {
      if (ls[i].trim() === '') continue;
      const head = splitLine(ls[i], d).map(norm), iw = idx(head, P.HEADERS.well);
      if (iw < 0 || head.length < 2 || head.slice(1).filter(h => h !== '').every(h => /^\d+$/.test(h))) continue;      // a grid's own header row is not a list header
      const iv = (() => { const j = idx(head, P.HEADERS.value); if (j >= 0) return j; return head.findIndex(h => /^(od|a)\s?\d{3}$/.test(h)); })();
      if (iv < 0) fail('UNKNOWN_HEADER', 'Found a well column but no reading column. Headers found: ' + head.join(', ') + '. Reading columns accepted: ' + accepted('value') + '.', i + 1);
      const is = idx(head, P.HEADERS.sample), ic = idx(head, P.HEADERS.conc), wells = [], values = /** @type {any} */ ({});
      let max = 0;
      for (let k = i + 1; k < ls.length; k++) {
        if (ls[k].trim() === '') continue;
        const f = splitLine(ls[k], d), well = wellAt(f[iw], k + 1), n = number(f[iv] === undefined ? '' : f[iv], d, k + 1, well);
        if (well in values) fail('DUPLICATE_WELL', 'Well ' + well + ' appears twice.', k + 1);
        const p = P.parseWell(well, 384); max = Math.max(max, p.row >= 8 || p.col >= 12 ? 384 : 96);
        values[well] = n.v; if (n.flag) flags.push({ well, kind: n.flag });
        wells.push({ well, value: n.v, sample: is >= 0 && f[is] !== undefined ? f[is].trim() : undefined, conc: ic >= 0 && f[ic] !== undefined && f[ic].trim() !== '' ? number(f[ic], d, k + 1, well + ' concentration').v : undefined });
      }
      if (!wells.length) fail('NO_DATA', 'The header was found but no wells follow it.', i + 1);
      return { layout: 'list', format: max || 96, delimiter: d, preamble: ls.slice(0, i).filter(l => l.trim() !== ''), values, wells, flags, plates: null };
    }
    // a grid: a row of column numbers 1, 2, 3 ... then a row letter and one value for each column
    const plates = [];
    for (let i = 0; i < ls.length; i++) {
      const head = splitLine(ls[i], d).map(s => s.trim());
      if (head.length < 3) continue;
      const nums = head.slice(1);
      let n = nums.length; while (n > 0 && nums[n - 1] === '') n--;
      if (n < 2 || !nums.slice(0, n).every((s, j) => s === String(j + 1)) || !(head[0] === '' || /^(<>|#|plate|well|rows?|\\)$/i.test(head[0]))) continue;
      const cols = n, values = /** @type {any} */ ({}), pre = ls.slice(plates.length ? plates[plates.length - 1].end : 0, i).filter(l => l.trim() !== '');
      let rows = 0, k = i + 1;
      for (; k < ls.length; k++) {
        if (ls[k].trim() === '') { if (rows) break; continue; }
        const f = splitLine(ls[k], d);
        if (!/^[A-Pa-p]$/.test(f[0].trim()) || f[0].trim().toUpperCase().charCodeAt(0) - 65 !== rows) break;
        for (let c = 0; c < cols; c++) { const w = rowLetter(rows) + (c + 1), r = number(f[c + 1] === undefined ? '' : f[c + 1], d, k + 1, w); values[w] = r.v; if (r.flag === 'overflow') flags.push({ well: w, kind: 'overflow' }); else if (r.flag === 'empty') flags.push({ well: w, kind: 'empty' }); }
        rows++;
      }
      if (!rows) fail('NO_DATA', 'The column numbers were found but no row of values follows.', i + 1);
      if (rows > 16 || cols > 24) fail('BAD_PLATE', 'The grid is ' + rows + ' rows by ' + cols + ' columns, larger than a 384-well plate.', i + 1);
      plates.push({ format: rows <= 8 && cols <= 12 ? 96 : 384, rows, cols, values, preamble: pre, end: k });
      i = k - 1;
    }
    if (plates.length) {
      const first = plates[0];
      return { layout: 'grid', format: first.format, delimiter: d, preamble: first.preamble, values: first.values, wells: Object.keys(first.values).map(w => ({ well: w, value: first.values[w] })), flags, plates: plates.map(p => ({ format: p.format, rows: p.rows, cols: p.cols, values: p.values, preamble: p.preamble })) };
    }
    const firstLine = (ls.find(l => l.trim() !== '') || '').slice(0, 80);
    return fail('UNKNOWN_LAYOUT', 'This does not look like a plate-reader grid (a row of column numbers 1, 2, 3 ... then rows A, B, C ...) or a list with a well column. First line: "' + firstLine + '". Well headers accepted: ' + accepted('well') + '.');
  };

  const UNDET = /^(undetermined|undetermined \(no ct\)|no ct|no cq|n\/a|na|nan|-+|\*|not detected|nd)$/i;
  /** @returns {any} */
  P.parseQpcrText = function (/** @type {string} */ text, /** @type {any} */ opts) {
    const ls = lines(text, opts), d = delimiterOf(ls.filter(l => l.trim() !== ''));
    let seen = '';
    for (let i = 0; i < ls.length; i++) {
      if (ls[i].trim() === '') continue;
      const head = splitLine(ls[i], d).map(norm), iw = idx(head, P.HEADERS.well), ic = idx(head, P.HEADERS.cq);
      if (iw >= 0 && ic >= 0) {
        const is = idx(head, P.HEADERS.sample), it = idx(head, P.HEADERS.target), rows = [];
        for (let k = i + 1; k < ls.length; k++) {
          if (ls[k].trim() === '') { if (rows.length) break; continue; }
          const f = splitLine(ls[k], d), raw = (f[ic] === undefined ? '' : f[ic]).trim(), well = wellAt(f[iw], k + 1);
          const und = raw === '' || UNDET.test(raw), cq = und ? null : number(raw, d, k + 1, well).v;
          rows.push({ well, sample: is >= 0 && f[is] !== undefined ? f[is].trim() : '', target: it >= 0 && f[it] !== undefined ? f[it].trim() : '', cq, undetermined: und });
        }
        if (!rows.length) fail('NO_DATA', 'The header was found but no wells follow it.', i + 1);
        return { preamble: ls.slice(0, i).filter(l => l.trim() !== ''), columns: { well: head[iw], cq: head[ic], sample: is >= 0 ? head[is] : null, target: it >= 0 ? head[it] : null }, rows };
      }
      if (iw >= 0 || ic >= 0 || head.some(h => /^(cq|ct|cp)\b/.test(h))) seen = head.join(', ');
    }
    const firstLine = (ls.find(l => l.trim() !== '') || '').slice(0, 80);
    return fail('UNKNOWN_HEADER', 'No header row with a well column and a quantification-cycle column was found' + (seen ? ' (closest row: ' + seen + ')' : ' (first line: "' + firstLine + '")') + '. Well headers accepted: ' + accepted('well') + '. Cycle headers accepted: ' + P.HEADERS.cq.join(' / ') + '. A column holding only a mean or a standard deviation is not a per-well value.');
  };
  P.qpcrGroups = function (/** @type {any[]} */ rows) {
    /** @type {any} */ const g = {};
    for (const r of rows) { const k = r.sample + '␟' + r.target; const e = g[k] = g[k] || { sample: r.sample, target: r.target, wells: [], values: [], undetermined: 0 }; e.wells.push(r.well); if (r.cq === null) e.undetermined++; else e.values.push(r.cq); }
    return Object.keys(g).map(k => Object.assign(g[k], { summary: rs.summarise(g[k].values), note: g[k].undetermined ? g[k].undetermined + ' of ' + g[k].wells.length + ' replicate' + (g[k].wells.length === 1 ? '' : 's') + ' undetermined and left out of the mean' : null }));
  };
  /** the reading helpers, shared with core/qpcr.js (melt data) so that there is one set of rules for delimiters, numbers and refusals */
  P.textTools = { lines, delimiterOf, splitLine, number, wellAt, norm, idx, accepted };
  return P;
});
