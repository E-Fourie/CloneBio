// @ts-check
// A quality summary of a read file and a per-barcode report of a multiplexed run (Wave 2 slice C, Q7 and Q10). Nothing is mapped and nothing is called.
//
//   const F = CloneBio.fastqreport;
//   F.createAccumulator()                 -> { add(record), result() }       constant memory: only counters and fixed-size tables are kept
//   F.summarise(text, opts)               -> { reads, bases, lengthBins, perPosition, ... }   streams the reads through readers.fastqRecords
//   F.parseBarcodes(text)                 -> [{ name, seq }]                  one "name,sequence" (or tab, or space) per line
//   F.barcodeReport(text, barcodes, { maxMismatch, where, maxRecords })       -> { rows, ambiguous, unassigned, total, ... }
//   F.barcodeCsv(report)
//   F.handle(message, post)               the worker's message handler (app/js/workers/fastq-worker.js calls it)
//
// Qualities are Phred scores read as Phred+33 (Sanger-style FASTQ; Cock PJA et al. 2010 Nucleic Acids Res 38:1767-1771). Q20 and Q30 are the shares of bases
// at or above those scores (Phred, Ewing B and Green P 1998, Genome Res 8:186-194: Q = -10 log10 of the probability that the call is wrong). The
// per-position mean is the arithmetic mean of the Phred scores at that position, as read-quality plots conventionally show. Barcodes are matched at the
// start (or the end) of the read by counting substitutions only (the Hamming distance; no insertions or deletions); N in a read counts as a mismatch.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const readers = (typeof module === 'object' && module.exports) ? require('./readers.js') : root.CloneBio.readers;
  const api = factory(readers);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).fastqreport = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ readers) {
  'use strict';
  /** @type {any} */
  const F = {};
  F.MAX_POSITIONS = 500;
  F.MAX_READS = 5000000;
  const EDGES = [1, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000, 50000, 100000];       // lower edges of the length bins (1 to 9, 10 to 19, ...)
  const err = (/** @type {string} */ code, /** @type {string} */ msg) => Object.assign(new Error(msg), { code });

  F.createAccumulator = function () {
    const sum = new Float64Array(F.MAX_POSITIONS), cnt = new Float64Array(F.MAX_POSITIONS), bins = new Array(EDGES.length + 1).fill(0);
    let reads = 0, bases = 0, q20 = 0, q30 = 0, qsum = 0, gc = 0, acgt = 0, allN = 0, tailSum = 0, tailCnt = 0, minLen = Infinity, maxLen = 0, empty = 0;
    return {
      add(/** @type {{ seq: string, qual: string }} */ r) {
        reads++; const n = r.seq.length; bases += n; if (n < minLen) minLen = n; if (n > maxLen) maxLen = n;
        if (n === 0) empty++;
        let b = 0; while (b < EDGES.length && n >= EDGES[b]) b++; bins[b]++;
        let nn = 0;
        for (let i = 0; i < n; i++) {
          const q = r.qual.charCodeAt(i) - 33, ch = r.seq.charCodeAt(i);
          qsum += q; if (q >= 20) q20++; if (q >= 30) q30++;
          if (i < F.MAX_POSITIONS) { sum[i] += q; cnt[i]++; } else { tailSum += q; tailCnt++; }
          if (ch === 71 || ch === 67) { gc++; acgt++; } else if (ch === 65 || ch === 84) acgt++; else if (ch === 78) nn++;
        }
        if (n > 0 && nn === n) allN++;
      },
      result() {
        const last = (() => { let k = F.MAX_POSITIONS; while (k > 0 && cnt[k - 1] === 0) k--; return k; })();
        const labels = bins.map((_, i) => (i === 0 ? '0' : i === EDGES.length ? EDGES[EDGES.length - 1] + ' or more' : EDGES[i - 1] + ' to ' + (EDGES[i] - 1)));
        return { reads, bases, minLength: reads ? minLen : null, maxLength: reads ? maxLen : null, meanLength: reads ? bases / reads : null, emptyReads: empty,
          lengthBins: bins.map((c, i) => ({ label: labels[i], count: c })).filter((x, i) => !(i === 0 && x.count === 0)), meanQuality: bases ? qsum / bases : null,
          shareQ20: bases ? q20 / bases : null, shareQ30: bases ? q30 / bases : null, gc: acgt ? gc / acgt : null, allNReads: allN,
          perPosition: Array.from({ length: last }, (_, i) => sum[i] / cnt[i]), positionsPooledAfter: tailCnt ? F.MAX_POSITIONS : null, meanQualityPooled: tailCnt ? tailSum / tailCnt : null,
          notes: ['Qualities are read as Phred+33. Nothing was mapped or called; this describes the file only.'].concat(tailCnt ? ['Positions beyond ' + F.MAX_POSITIONS + ' are pooled into one mean.'] : []) };
      }
    };
  };

  /** @param {any} text @param {{ maxRecords?: number }} [o] @returns {any} */
  F.summarise = function (text, o) {
    const limit = (o && o.maxRecords) || F.MAX_READS, acc = F.createAccumulator();
    let n = 0, truncated = false;
    for (const r of readers.fastqRecords(text, { maxRecords: limit + 1 })) { if (++n > limit) { truncated = true; break; } acc.add(r); }
    return Object.assign(acc.result(), { truncated });
  };

  /** @param {string} text @returns {{ name: string, seq: string }[]} */
  F.parseBarcodes = function (text) {
    const out = [];
    for (const [i, raw] of String(text || '').split(/\r\n|\r|\n/).entries()) {
      const line = raw.trim(); if (!line || line[0] === '#') continue;
      const f = line.split(/[,\t ]+/).filter(Boolean);
      if (f.length !== 2) throw err('BAD_BARCODE_LINE', 'Line ' + (i + 1) + ': write one barcode as a name and a sequence, such as bc01,ACGTACGT.');
      out.push({ name: f[0], seq: f[1].toUpperCase() });
    }
    return out;
  };
  const validate = (/** @type {any[]} */ list, /** @type {number} */ m) => {
    if (!Array.isArray(list) || !list.length) throw err('NO_BARCODES', 'Enter at least one barcode.');
    const len = String(list[0].seq).length, names = new Set(), seqs = new Set(), warnings = [];
    if (len < 4) throw err('BARCODE_TOO_SHORT', 'A barcode of ' + len + ' bases is too short to tell apart; use 4 or more.');
    for (const b of list) {
      if (!b || !b.name || !/^[ACGT]+$/.test(String(b.seq))) throw err('BAD_BARCODE', 'Barcode "' + (b && b.name) + '" must be letters A, C, G and T only.');
      if (b.seq.length !== len) throw err('BARCODE_LENGTH', 'All barcodes must be the same length (' + len + ' bases); "' + b.name + '" has ' + b.seq.length + '.');
      if (names.has(b.name)) throw err('DUPLICATE_BARCODE', 'The name "' + b.name + '" is used twice.');
      if (seqs.has(b.seq)) throw err('DUPLICATE_BARCODE', 'The sequence of "' + b.name + '" is the same as an earlier barcode.');
      names.add(b.name); seqs.add(b.seq);
    }
    for (let i = 0; i < list.length; i++) for (let j = i + 1; j < list.length; j++) { let d = 0; for (let k = 0; k < len; k++) if (list[i].seq[k] !== list[j].seq[k]) d++; if (d <= 2 * m) warnings.push(list[i].name + ' and ' + list[j].name + ' differ in only ' + d + ' base' + (d === 1 ? '' : 's') + ', so reads between them can be counted as ambiguous at ' + m + ' allowed mismatch' + (m === 1 ? '' : 'es') + '.'); }
    return { len, warnings };
  };

  /** @param {any} text @param {{ name: string, seq: string }[]} barcodes @param {{ maxMismatch?: number, where?: string, maxRecords?: number }} [o] @returns {any} */
  F.barcodeReport = function (text, barcodes, o) {
    o = o || {}; const m = o.maxMismatch === undefined ? 1 : o.maxMismatch, where = o.where === 'end' ? 'end' : 'start';
    if (!Number.isInteger(m) || m < 0 || m > 3) throw err('BAD_MISMATCH', 'Allowed mismatches is a whole number from 0 to 3.');
    const { len, warnings } = validate(barcodes, m), limit = o.maxRecords || F.MAX_READS;
    const rows = barcodes.map(b => ({ name: b.name, seq: b.seq, reads: 0, bases: 0, qsum: 0 }));
    let ambiguous = 0, unassigned = 0, total = 0, truncated = false;
    for (const r of readers.fastqRecords(text, { maxRecords: limit + 1 })) {
      if (++total > limit) { total--; truncated = true; break; }
      if (r.seq.length < len) { unassigned++; continue; }
      const tag = where === 'start' ? r.seq.slice(0, len) : r.seq.slice(r.seq.length - len);
      let best = -1, tied = false, bestD = m + 1;
      for (let i = 0; i < rows.length; i++) {
        const s = rows[i].seq; let d = 0;
        for (let k = 0; k < len && d <= m; k++) if (tag[k] !== s[k]) d++;
        if (d > m) continue;
        if (d < bestD) { bestD = d; best = i; tied = false; } else if (d === bestD) tied = true;
      }
      if (best < 0) unassigned++; else if (tied) ambiguous++;
      else { const row = rows[best]; row.reads++; row.bases += r.seq.length; for (let i = 0; i < r.qual.length; i++) row.qsum += r.qual.charCodeAt(i) - 33; }
    }
    return { total, where, maxMismatch: m, barcodeLength: len, truncated, warnings, ambiguous, unassigned,
      rows: rows.map(r => ({ name: r.name, seq: r.seq, reads: r.reads, share: total ? r.reads / total : 0, bases: r.bases, meanLength: r.reads ? r.bases / r.reads : null, meanQuality: r.bases ? r.qsum / r.bases : null })),
      notes: ['Barcodes are matched by substitutions only, at the ' + where + ' of each read; nothing is trimmed, mapped or called.'] };
  };
  const cell = (/** @type {any} */ v) => { let t = v === null || v === undefined ? '' : String(v); if (/^[=+\-@\t\r]/.test(t) && !/^-?\d+(\.\d+)?$/.test(t)) t = "'" + t; return '"' + t.replace(/"/g, '""') + '"'; };
  F.barcodeCsv = function (/** @type {any} */ rep) {
    const out = [['barcode', 'sequence', 'reads', 'share_of_reads', 'bases', 'mean_length', 'mean_quality'].map(cell).join(',')];
    for (const r of rep.rows) out.push([r.name, r.seq, r.reads, r.share.toFixed(6), r.bases, r.meanLength === null ? '' : r.meanLength.toFixed(2), r.meanQuality === null ? '' : r.meanQuality.toFixed(2)].map(cell).join(','));
    out.push(['ambiguous', '', rep.ambiguous, rep.total ? (rep.ambiguous / rep.total).toFixed(6) : '', '', '', ''].map(cell).join(','), ['unassigned', '', rep.unassigned, rep.total ? (rep.unassigned / rep.total).toFixed(6) : '', '', '', ''].map(cell).join(','));
    return out.join('\n') + '\n';
  };

  /** the worker's message handler: { id, type: 'summary' | 'barcodes', text, barcodes?, options? } -> post({ id, result }) or post({ id, error, code, line }) */
  F.handle = function (/** @type {any} */ m, /** @type {(x: any) => void} */ post) {
    try {
      if (m.type === 'summary') post({ id: m.id, result: F.summarise(m.text, m.options) });
      else if (m.type === 'barcodes') post({ id: m.id, result: F.barcodeReport(m.text, m.barcodes, m.options) });
      else post({ id: m.id, error: 'Unknown request.', code: 'BAD_REQUEST' });
    } catch (e) { post({ id: m && m.id, error: String(e && /** @type {any} */ (e).message || e), code: e && /** @type {any} */ (e).code || 'ERROR', line: e && /** @type {any} */ (e).line || 0 }); }
  };
  return F;
});
