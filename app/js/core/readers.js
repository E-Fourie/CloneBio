// @ts-check
// Readers for annotation and read files: GTF, BED (3 to 12 columns), VCF 4.x and FASTQ (Wave 2 slice A, S5).
//
//   const R = CloneBio.readers;
//   R.parseGtf(text, opts)    -> { records: [{ seqid, source, type, start, end, score, strand, phase, attributes }], truncated, warnings }
//   R.parseBed(text, opts)    -> { records: [{ chrom, start, end, name, score, strand, thickStart, thickEnd, rgb, blocks, columns }], header[], truncated }
//   R.parseVcf(text, opts)    -> { version, meta[], samples[], records: [{ chrom, pos, id[], ref, alt[], qual, filter[], info, format, calls[] }], truncated }
//   R.fastqRecords(text, opts) -> generator of { name, description, seq, qual } read one at a time (nothing is kept)
//   R.parseFastq(text, opts)  -> { records, truncated }      the generator collected, up to opts.maxRecords
//   R.fastqSummary(text, opts) -> { reads, bases, minLength, maxLength, meanLength, meanQuality, gc, encoding }   streamed, constant memory
//   R.gtfToFeatures(records, seqid) / R.bedToFeatures(records, chrom) -> features for a document (see the model in formats.js)
//
// Positions in GTF and VCF are 1-based and inclusive in the file; in the records returned here GTF start/end stay as written (1-based,
// inclusive) and VCF pos stays as written, because that is how a person reads them. BED is 0-based, half open, as written, which is
// also how CloneBio holds positions. The feature converters produce CloneBio's own 0-based half-open positions.
//
// Parsing is safe for input of any size and shape: it reads line by line without building a copy of the input, refuses lines longer than
// opts.maxLineLength (default 1,000,000 characters), stops at opts.maxRecords (default 200,000; `truncated` is then true) and throws an
// Error with a `code` and the 1-based `line` for anything malformed. It never evaluates the text and uses no pattern that can back-track.
// Specifications: GTF (the nine-column format of Ensembl's documentation of GTF2.2), BED (UCSC format FAQ, the 3 to 12 column layout),
// VCF 4.3 (Danecek P et al. 2011 Bioinformatics 27:2156-2158; the HTS specifications working group, "The Variant Call Format Specification, VCFv4.3"),
// FASTQ (Cock PJA et al. 2010 Nucleic Acids Res 38:1767-1771, the Sanger variant with Phred+33 qualities).
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).readers = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ dna) {
  const DEFAULTS = { maxRecords: 200000, maxLineLength: 1000000, maxColumns: 20000 };

  class ReadError extends Error {
    /** @param {string} code @param {string} message @param {number} [line] */
    constructor(code, message, line) { super((line ? 'Line ' + line + ': ' : '') + message); this.code = code; this.line = line || 0; }
  }
  const fail = (/** @type {string} */ code, /** @type {string} */ msg, /** @type {number} */ line = 0) => { throw new ReadError(code, msg, line); };
  const opt = (/** @type {any} */ o) => Object.assign({}, DEFAULTS, o || {});
  const text = (/** @type {any} */ t) => { if (typeof t !== 'string') { if (t && typeof t.length === 'number' && typeof t !== 'function') t = new TextDecoder('utf-8').decode(t); else fail('NOT_TEXT', 'The input is not text.'); } return /** @type {string} */ (t); };

  // Lines one at a time, without splitting the whole input. \n, \r\n and a lone \r all end a line.
  function* lines(/** @type {string} */ t, /** @type {number} */ maxLen) {
    let p = 0, n = 1;
    if (t.charCodeAt(0) === 0xFEFF) p = 1;
    const len = t.length;
    while (p < len) {
      let q = p;
      while (q < len) { const c = t.charCodeAt(q); if (c === 10 || c === 13) break; q++; }
      if (q - p > maxLen) fail('LINE_TOO_LONG', 'this line is longer than ' + maxLen + ' characters; it is probably not a text file of this format.', n);
      yield { text: t.slice(p, q), n };
      n++;
      if (q < len && t.charCodeAt(q) === 13 && t.charCodeAt(q + 1) === 10) q++;
      p = q + 1;
    }
  }
  const isUint = (/** @type {string} */ s) => s.length > 0 && s.length < 16 && /^[0-9]+$/.test(s);
  const isNum = (/** @type {string} */ s) => s.length > 0 && s.length < 32 && /^[-+]?([0-9]+\.?[0-9]*|\.[0-9]+)([eE][-+]?[0-9]+)?$/.test(s);
  const cols = (/** @type {string} */ line, /** @type {number} */ max, /** @type {number} */ n) => { const c = line.split('\t'); if (c.length > max) fail('TOO_MANY_COLUMNS', 'more than ' + max + ' columns.', n); return c; };
  const SEQID = /^[A-Za-z0-9._*+@|:#=%-]{1,200}$/;
  const checkText = (/** @type {string} */ s, /** @type {number} */ n) => { for (let i = 0; i < s.length && i < 4096; i++) if (s.charCodeAt(i) === 0) fail('BINARY', 'a zero byte: this is not a text file.', n); };

  // ── GTF ──
  // attributes: key "value"; key value;  (a repeated key gives a list). Quotes may hold \" and ; inside.
  function gtfAttributes(/** @type {string} */ s, /** @type {number} */ n) {
    /** @type {Record<string, string[]>} */
    const out = {};
    let i = 0;
    const len = s.length;
    while (i < len) {
      while (i < len && (s[i] === ' ' || s[i] === ';' || s[i] === '\t')) i++;
      if (i >= len) break;
      let k = i;
      while (i < len && s[i] !== ' ' && s[i] !== '\t' && s[i] !== ';') i++;
      const key = s.slice(k, i);
      while (i < len && (s[i] === ' ' || s[i] === '\t')) i++;
      let val = '';
      if (s[i] === '"') {
        i++;
        let closed = false;
        while (i < len) {
          if (s[i] === '\\' && i + 1 < len) { val += s[i + 1]; i += 2; continue; }
          if (s[i] === '"') { closed = true; i++; break; }
          val += s[i++];
        }
        if (!closed) fail('GTF_ATTRIBUTE', 'an attribute value starts with a quote that is never closed.', n);
      } else {
        k = i;
        while (i < len && s[i] !== ';') i++;
        val = s.slice(k, i).trim();
      }
      if (!key) fail('GTF_ATTRIBUTE', 'an attribute has no name.', n);
      if (Object.keys(out).length >= 200 && !(key in out)) fail('GTF_ATTRIBUTE', 'more than 200 different attributes on one line.', n);
      (out[key] = out[key] || []).push(val);
    }
    return out;
  }

  function parseGtf(/** @type {any} */ input, /** @type {any} */ opts) {
    const o = opt(opts), t = text(input);
    /** @type {any[]} */ const records = [];
    let truncated = false;
    for (const { text: line, n } of lines(t, o.maxLineLength)) {
      if (!line.trim() || line[0] === '#') continue;
      checkText(line, n);
      const c = cols(line, o.maxColumns, n);
      if (c.length < 8 || c.length > 9) fail('GTF_COLUMNS', 'a GTF line has 9 tab-separated columns; this one has ' + c.length + '.', n);
      if (!SEQID.test(c[0])) fail('GTF_SEQID', 'the sequence name "' + c[0].slice(0, 40) + '" has characters that are not allowed.', n);
      if (!isUint(c[3]) || !isUint(c[4])) fail('GTF_POSITION', 'start and end must be whole numbers.', n);
      const start = Number(c[3]), end = Number(c[4]);
      if (start < 1) fail('GTF_POSITION', 'positions start at 1.', n);
      if (end < start) fail('GTF_POSITION', 'the end (' + end + ') is before the start (' + start + ').', n);
      if (c[5] !== '.' && !isNum(c[5])) fail('GTF_SCORE', 'the score must be a number or a dot.', n);
      if (c[6] !== '+' && c[6] !== '-' && c[6] !== '.') fail('GTF_STRAND', 'the strand must be +, - or a dot.', n);
      if (c[7] !== '.' && c[7] !== '0' && c[7] !== '1' && c[7] !== '2') fail('GTF_FRAME', 'the frame must be 0, 1, 2 or a dot.', n);
      if (c[2] === 'CDS' && c[7] === '.') fail('GTF_FRAME', 'a CDS line must give its frame (0, 1 or 2).', n);
      if (records.length >= o.maxRecords) { truncated = true; break; }
      records.push({ seqid: c[0], source: c[1], type: c[2], start, end, score: c[5] === '.' ? null : Number(c[5]), strand: c[6], phase: c[7] === '.' ? null : Number(c[7]), attributes: c.length > 8 ? gtfAttributes(c[8], n) : {} });
    }
    return { records, truncated, warnings: [] };
  }

  // ── BED ──
  function parseBed(/** @type {any} */ input, /** @type {any} */ opts) {
    const o = opt(opts), t = text(input);
    /** @type {any[]} */ const records = [], header = [];
    let truncated = false, width = 0;
    for (const { text: line, n } of lines(t, o.maxLineLength)) {
      if (!line.trim()) continue;
      if (line[0] === '#' || line.startsWith('track') || line.startsWith('browser')) { if (header.length < 1000) header.push(line); continue; }
      checkText(line, n);
      const c = (line.indexOf('\t') >= 0 ? line.split('\t') : line.trim().split(/ +/)).map(s => s.trim());
      if (c.length > o.maxColumns) fail('TOO_MANY_COLUMNS', 'more than ' + o.maxColumns + ' columns.', n);
      if (c.length < 3 || c.length > 12) fail('BED_COLUMNS', 'a BED line has 3 to 12 columns; this one has ' + c.length + '.', n);
      if (c.length === 10 || c.length === 11) fail('BED_COLUMNS', 'a BED line with ' + c.length + ' columns is not a layout BED defines (use 3 to 9 or 12).', n);
      if (!width) width = c.length; else if (c.length !== width) fail('BED_COLUMNS', 'this line has ' + c.length + ' columns but the lines before it had ' + width + '.', n);
      if (!SEQID.test(c[0])) fail('BED_SEQID', 'the sequence name "' + c[0].slice(0, 40) + '" has characters that are not allowed.', n);
      if (!isUint(c[1]) || !isUint(c[2])) fail('BED_POSITION', 'start and end must be whole numbers (0-based start).', n);
      const start = Number(c[1]), end = Number(c[2]);
      if (end < start) fail('BED_POSITION', 'the end (' + end + ') is before the start (' + start + ').', n);
      const r = { chrom: c[0], start, end, name: c.length > 3 ? c[3] : null, score: null, strand: '.', thickStart: null, thickEnd: null, rgb: null, blocks: null, columns: c.length };
      if (c.length > 4) {
        if (!isUint(c[4]) || Number(c[4]) > 1000) fail('BED_SCORE', 'the score must be a whole number from 0 to 1000.', n);
        r.score = Number(c[4]);
      }
      if (c.length > 5) {
        if (c[5] !== '+' && c[5] !== '-' && c[5] !== '.') fail('BED_STRAND', 'the strand must be +, - or a dot.', n);
        r.strand = c[5];
      }
      if (c.length > 7) {
        if (!isUint(c[6]) || !isUint(c[7])) fail('BED_THICK', 'thickStart and thickEnd must be whole numbers.', n);
        r.thickStart = Number(c[6]); r.thickEnd = Number(c[7]);
        if (r.thickStart > r.thickEnd || r.thickStart < start || r.thickEnd > end) fail('BED_THICK', 'the thick part must lie inside the feature.', n);
      }
      if (c.length > 8) {
        if (c[8] !== '0' && c[8] !== '.') {
          const p = c[8].split(',');
          if (p.length !== 3 || p.some(x => !isUint(x) || Number(x) > 255)) fail('BED_RGB', 'itemRgb must be 0 or three numbers from 0 to 255.', n);
          r.rgb = p.map(Number);
        }
      }
      if (c.length === 12) {
        if (!isUint(c[9]) || Number(c[9]) < 1 || Number(c[9]) > 100000) fail('BED_BLOCKS', 'blockCount must be a whole number from 1 to 100000.', n);
        const count = Number(c[9]);
        const sizes = c[10].replace(/,$/, '').split(','), starts = c[11].replace(/,$/, '').split(',');
        if (sizes.length !== count || starts.length !== count) fail('BED_BLOCKS', 'blockCount is ' + count + ' but there are ' + sizes.length + ' sizes and ' + starts.length + ' starts.', n);
        if (!sizes.every(isUint) || !starts.every(isUint)) fail('BED_BLOCKS', 'block sizes and starts must be whole numbers.', n);
        const blocks = [];
        let prevEnd = 0;
        for (let i = 0; i < count; i++) {
          const s = Number(starts[i]), z = Number(sizes[i]);
          if (z < 1) fail('BED_BLOCKS', 'a block must be at least 1 base long.', n);
          if (i === 0 && s !== 0) fail('BED_BLOCKS', 'the first block must start at 0.', n);
          if (i > 0 && s < prevEnd) fail('BED_BLOCKS', 'blocks must be in order and must not overlap.', n);
          blocks.push({ from: start + s, to: start + s + z });
          prevEnd = s + z;
        }
        if (prevEnd !== end - start) fail('BED_BLOCKS', 'the last block must end at the end of the feature.', n);
        r.blocks = blocks;
      }
      if (records.length >= o.maxRecords) { truncated = true; break; }
      records.push(r);
    }
    return { records, header, truncated };
  }

  // ── VCF ──
  const pctDecode = (/** @type {string} */ s) => (s.indexOf('%') < 0 ? s : s.replace(/%([0-9A-Fa-f]{2})/g, (_, h) => String.fromCharCode(parseInt(h, 16))));
  const BASES = /^[ACGTNacgtn]+$/;
  function vcfAlt(/** @type {string} */ a, /** @type {number} */ n) {
    if (a === '*' || a === '.') return { text: a, kind: a === '*' ? 'deleted' : 'none' };
    if (BASES.test(a)) return { text: a.toUpperCase(), kind: 'sequence' };
    if (a.length > 2 && a[0] === '<' && a[a.length - 1] === '>' && a.indexOf(',') < 0 && a.indexOf('<', 1) < 0) return { text: a, kind: 'symbolic' };
    if (a.indexOf('[') >= 0 || a.indexOf(']') >= 0) {
      if (a.length < 5 || a.length > 4096 || /[^A-Za-z0-9:\[\]<>._*|-]/.test(a)) fail('VCF_ALT', 'a breakend ALT allele is malformed.', n);
      return { text: a, kind: 'breakend' };
    }
    return fail('VCF_ALT', 'the ALT allele "' + a.slice(0, 40) + '" is not a base string, a symbolic allele, a breakend or * .', n);
  }

  function parseVcf(/** @type {any} */ input, /** @type {any} */ opts) {
    const o = opt(opts), t = text(input);
    /** @type {any[]} */ const records = [], meta = [];
    /** @type {string[]} */ let samples = [];
    let version = '', header = false, truncated = false, first = true;
    for (const { text: line, n } of lines(t, o.maxLineLength)) {
      if (first) {
        first = false;
        if (!line.startsWith('##fileformat=VCFv')) fail('VCF_VERSION', 'a VCF file starts with a ##fileformat=VCFv4.x line.', n);
        version = line.slice('##fileformat=VCFv'.length).trim();
        if (!/^4\.[0-3]$/.test(version)) fail('VCF_VERSION', 'VCF version "' + version.slice(0, 20) + '" is not supported (4.0 to 4.3 are).', n);
      }
      if (!line.trim()) continue;
      checkText(line, n);
      if (line.startsWith('##')) { if (meta.length < 100000) meta.push(line); continue; }
      if (line[0] === '#') {
        const c = cols(line, o.maxColumns, n);
        const fixed = ['#CHROM', 'POS', 'ID', 'REF', 'ALT', 'QUAL', 'FILTER', 'INFO'];
        if (c.length < 8 || fixed.some((x, i) => c[i] !== x)) fail('VCF_HEADER', 'the column header line must start #CHROM, POS, ID, REF, ALT, QUAL, FILTER, INFO.', n);
        if (c.length === 9) fail('VCF_HEADER', 'a FORMAT column needs at least one sample column after it.', n);
        if (c.length > 9 && c[8] !== 'FORMAT') fail('VCF_HEADER', 'the ninth column must be FORMAT.', n);
        samples = c.slice(9);
        header = true;
        continue;
      }
      if (!header) fail('VCF_HEADER', 'a data line comes before the #CHROM header line.', n);
      const c = cols(line, o.maxColumns, n);
      if (c.length !== 8 && c.length !== 9 + samples.length) fail('VCF_COLUMNS', 'this line has ' + c.length + ' columns; the header promises ' + (samples.length ? 9 + samples.length : 8) + '.', n);
      if (!c[0] || /[\s:<>]/.test(c[0]) || c[0].length > 200) fail('VCF_CHROM', 'the CHROM value is not allowed.', n);
      if (!isUint(c[1])) fail('VCF_POS', 'POS must be a whole number.', n);
      if (!BASES.test(c[3])) fail('VCF_REF', 'REF must be one or more of A, C, G, T, N.', n);
      const alt = c[4].split(',').map(a => vcfAlt(a, n));
      if (c[5] !== '.' && !isNum(c[5])) fail('VCF_QUAL', 'QUAL must be a number or a dot.', n);
      /** @type {Record<string, string|true>} */ const info = {};
      if (c[7] !== '.') for (const kv of c[7].split(';')) {
        if (!kv) continue;
        const e = kv.indexOf('=');
        const k = e < 0 ? kv : kv.slice(0, e);
        if (!k || /[\s=]/.test(k)) fail('VCF_INFO', 'an INFO key is empty or has a space.', n);
        info[k] = e < 0 ? true : pctDecode(kv.slice(e + 1));
      }
      const r = { chrom: c[0], pos: Number(c[1]), id: c[2] === '.' ? [] : c[2].split(';'), ref: c[3].toUpperCase(), alt, qual: c[5] === '.' ? null : Number(c[5]), filter: c[6] === '.' ? null : c[6].split(';'), info, format: null, calls: [] };
      if (c.length > 8) {
        r.format = c[8].split(':');
        r.calls = c.slice(9).map(s => s.split(':'));
      }
      if (records.length >= o.maxRecords) { truncated = true; break; }
      records.push(r);
    }
    if (first) fail('VCF_VERSION', 'the file is empty.', 0);
    return { version, meta, samples, records, truncated };
  }

  // ── FASTQ ──
  function* fastqRecords(/** @type {any} */ input, /** @type {any} */ opts) {
    const o = opt(opts), t = text(input);
    let state = 0, name = '', desc = '', seq = '', count = 0, startLine = 0;
    for (const { text: line, n } of lines(t, o.maxLineLength)) {
      if (state === 0) {
        if (!line.trim()) continue;
        if (line[0] !== '@') fail('FASTQ_HEADER', 'a read must start with a line beginning @.', n);
        const h = line.slice(1);
        const sp = h.search(/[ \t]/);
        name = sp < 0 ? h : h.slice(0, sp); desc = sp < 0 ? '' : h.slice(sp + 1).trim();
        if (!name) fail('FASTQ_HEADER', 'a read has no name after the @.', n);
        startLine = n; state = 1;
      } else if (state === 1) {
        for (let i = 0; i < line.length; i++) {
          const ch = line.charCodeAt(i);
          const ok = (ch >= 65 && ch <= 90) || (ch >= 97 && ch <= 122) || ch === 45 || ch === 46 || ch === 42;
          if (!ok) fail('FASTQ_SEQUENCE', 'the sequence of read "' + name.slice(0, 40) + '" has a character that is not a letter.', n);
        }
        seq = line; state = 2;
      } else if (state === 2) {
        if (line[0] !== '+') fail('FASTQ_SEPARATOR', 'the third line of a read must begin with +.', n);
        const again = line.slice(1).trim();
        if (again && again.split(/[ \t]/)[0] !== name) fail('FASTQ_SEPARATOR', 'the name after + (' + again.slice(0, 40) + ') is not the read name.', n);
        state = 3;
      } else {
        if (line.length !== seq.length) fail('FASTQ_LENGTH', 'read "' + name.slice(0, 40) + '" has ' + seq.length + ' bases but ' + line.length + ' quality characters.', n);
        for (let i = 0; i < line.length; i++) { const q = line.charCodeAt(i); if (q < 33 || q > 126) fail('FASTQ_QUALITY', 'a quality character is outside the printable range (! to ~).', n); }
        if (++count > o.maxRecords) return;
        yield { name, description: desc, seq: seq.toUpperCase(), qual: line, line: startLine };
        state = 0;
      }
    }
    if (state !== 0) fail('FASTQ_TRUNCATED', 'the file ends in the middle of read "' + name.slice(0, 40) + '".', startLine);
  }

  function parseFastq(/** @type {any} */ input, /** @type {any} */ opts) {
    const o = opt(opts);
    const records = [];
    for (const r of fastqRecords(input, Object.assign({}, o, { maxRecords: o.maxRecords + 1 }))) {
      if (records.length >= o.maxRecords) return { records, truncated: true };
      records.push(r);
    }
    return { records, truncated: false };
  }

  // Counts and averages over a whole file with memory that does not grow with the file.
  function fastqSummary(/** @type {any} */ input, /** @type {any} */ opts) {
    let reads = 0, bases = 0, minL = Infinity, maxL = 0, qsum = 0, gc = 0, lo = 127, hi = 0;
    const o = Object.assign({}, opts || {}, { maxRecords: Infinity });
    for (const r of fastqRecords(input, o)) {
      reads++; bases += r.seq.length;
      if (r.seq.length < minL) minL = r.seq.length;
      if (r.seq.length > maxL) maxL = r.seq.length;
      for (let i = 0; i < r.qual.length; i++) { const q = r.qual.charCodeAt(i); qsum += q - 33; if (q < lo) lo = q; if (q > hi) hi = q; const b = r.seq[i]; if (b === 'G' || b === 'C') gc++; }
    }
    return { reads, bases, minLength: reads ? minL : 0, maxLength: maxL, meanLength: reads ? bases / reads : 0, meanQuality: bases ? qsum / bases : 0, gc: bases ? gc / bases : 0, lowestQualityChar: reads ? String.fromCharCode(lo) : '', highestQualityChar: reads ? String.fromCharCode(hi) : '' };
  }

  // ── to document features ──
  let counter = 0;
  const mk = (/** @type {string} */ type, /** @type {string} */ name, /** @type {any[]} */ locations, /** @type {number} */ strand, /** @type {any} */ qualifiers) => ({ id: 'r' + (++counter), type, name, strand, locations, qualifiers: qualifiers || {}, color: null });

  // Lines on `seqid` become features. exon and CDS lines of one transcript are joined into one feature each (CDS and exon), reading order
  // along the transcript (the strand says which end first); other lines become one feature each.
  function gtfToFeatures(/** @type {any[]} */ records, /** @type {string} */ seqid, /** @type {number} */ seqLength) {
    const out = [], skipped = [];
    const groups = new Map();
    for (const r of records) {
      if (seqid && r.seqid !== seqid) continue;
      if (seqLength != null && r.end > seqLength) { skipped.push(r); continue; }
      const strand = r.strand === '-' ? -1 : r.strand === '+' ? 1 : 0;
      const tid = r.attributes.transcript_id && r.attributes.transcript_id[0];
      const q = {};
      for (const k of Object.keys(r.attributes)) q[k] = r.attributes[k].slice();
      if ((r.type === 'exon' || r.type === 'CDS') && tid) {
        const key = r.type + '\u0000' + tid;
        if (!groups.has(key)) groups.set(key, { type: r.type, tid, strand, q, parts: [], name: (r.attributes.gene_name || r.attributes.gene_id || [tid])[0] });
        groups.get(key).parts.push({ from: r.start - 1, to: r.end, strand: strand || 1 });
      } else out.push(mk(r.type === 'gene' || r.type === 'CDS' ? r.type : r.type, (r.attributes.gene_name || r.attributes.gene_id || r.attributes.transcript_id || [r.type])[0], [{ from: r.start - 1, to: r.end, strand: strand || 1 }], strand, q));
    }
    for (const g of groups.values()) {
      g.parts.sort((a, b) => a.from - b.from);
      if (g.strand === -1) g.parts.reverse();
      out.push(mk(g.type, g.name, g.parts, g.strand, g.q));
    }
    return { features: out, skipped };
  }

  function bedToFeatures(/** @type {any[]} */ records, /** @type {string} */ chrom, /** @type {number} */ seqLength) {
    const out = [], skipped = [];
    for (const r of records) {
      if (chrom && r.chrom !== chrom) continue;
      if (seqLength != null && r.end > seqLength) { skipped.push(r); continue; }
      const strand = r.strand === '-' ? -1 : r.strand === '+' ? 1 : 0;
      const parts = (r.blocks || [{ from: r.start, to: r.end }]).map((/** @type {any} */ b) => ({ from: b.from, to: b.to, strand: strand || 1 }));
      if (strand === -1) parts.reverse();
      const f = mk('misc_feature', r.name || 'BED feature', parts, strand, {});
      if (r.score != null) f.qualifiers.note = ['BED score ' + r.score];
      if (r.rgb) f.color = '#' + r.rgb.map((/** @type {number} */ x) => x.toString(16).padStart(2, '0')).join('');
      out.push(f);
    }
    return { features: out, skipped };
  }

  // One 'variation' feature per sequence allele of each VCF record: from POS (1-based) over the length of REF, with the change in a note.
  function vcfToFeatures(/** @type {any[]} */ records, /** @type {string} */ chrom, /** @type {number} */ seqLength) {
    const out = [], skipped = [];
    for (const r of records) {
      if (chrom && r.chrom !== chrom) continue;
      if (seqLength != null && r.pos - 1 + r.ref.length > seqLength) { skipped.push(r); continue; }
      for (const a of r.alt) {
        if (a.kind !== 'sequence') { skipped.push(r); continue; }
        const f = mk('variation', r.id.length ? r.id[0] : r.ref + '>' + a.text, [{ from: r.pos - 1, to: r.pos - 1 + r.ref.length, strand: 1 }], 1, { note: [r.ref + ' to ' + a.text + (r.filter && r.filter.join(';') !== 'PASS' ? ' (filter ' + r.filter.join(';') + ')' : '')] });
        out.push(f);
      }
    }
    return { features: out, skipped };
  }

  return { vcfToFeatures, ReadError, DEFAULTS, parseGtf, parseBed, parseVcf, parseFastq, fastqRecords, fastqSummary, gtfToFeatures, bedToFeatures, gtfAttributes };
});
