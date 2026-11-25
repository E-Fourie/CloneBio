// File formats. Reads GenBank, EMBL, GFF3, FASTA, plain text and the legacy binary .dna format. Writes only open formats: GenBank,
// DDBJ, EMBL, GFF3, FASTA and plain text (never the legacy .dna format).
//
// A document is
//   { name, molecule: 'DNA' | 'protein', seq, circular, features[], primers[], meta }
// and a feature is
//   { id, type, name, strand: 1 | -1 | 0, locations: [{ from, to, strand }], qualifiers: { key: [values] }, color }
// with positions as described in dna.js (0-based, half open; from > to means over the origin).
(function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'), load('coords'), load('location'), load('so'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).formats = api;
})(typeof self !== 'undefined' ? self : this, function (dna, coords, loc, so) {
  // Colours that molecular biologists expect for each feature type.
  const TYPE_COLORS = {
    CDS: '#a9d6f5', gene: '#b9e6d3', promoter: '#ffd9b8', terminator: '#ffbfc4', rep_origin: '#cdd3f5', primer_bind: '#e4f1c4',
    misc_feature: '#dde1e8', regulatory: '#fbd5e5', protein_bind: '#e5d8f7', RBS: '#fff0b3', polyA_signal: '#f7c6d9', sig_peptide: '#c9ecd2',
    misc_recomb: '#bfe3fb', enhancer: '#ffe0b3', mRNA: '#d3f0df', tag: '#d7c9f2', source: '#e9ecf0'
  };
  const colorForType = type => TYPE_COLORS[type] || TYPE_COLORS.misc_feature;
  // The record of what has been done to a sequence travels in the file: one /clonebio_history="time|what" qualifier per step on the
  // source feature. Other programs keep or drop an unknown qualifier without showing it; CloneBio reads it back into meta.history.
  const HISTORY_KEY = 'clonebio_history', HISTORY_MAX = 1000;
  function pullHistory(meta) {
    const q = meta.source && meta.source.qualifiers && meta.source.qualifiers[HISTORY_KEY];
    if (!q) return;
    meta.history = q.map(v => { const i = String(v).indexOf('|'); return i < 0 ? null : { at: String(v).slice(0, i), label: String(v).slice(i + 1) }; }).filter(Boolean);
    delete meta.source.qualifiers[HISTORY_KEY];
  }
  const sourceWithHistory = meta => {
    const h = (meta.history || []).slice(-HISTORY_MAX);
    if (!meta.source && !h.length) return null;
    const qualifiers = {};
    if (meta.source) for (const k of Object.keys(meta.source.qualifiers)) qualifiers[k] = meta.source.qualifiers[k].slice();
    delete qualifiers[HISTORY_KEY];
    if (h.length) qualifiers[HISTORY_KEY] = h.map(x => x.at + '|' + String(x.label).replace(/[\r\n]+/g, ' '));
    return { qualifiers, qOrder: meta.source ? meta.source.qOrder : null };
  };
  // GenBank and EMBL feature keys are one word of up to 15 characters; any other type is written as misc_feature.
  const featureKey = f => (/^[A-Za-z0-9_'*-]{1,15}$/.test(f.type) ? f.type : 'misc_feature');

  function makeDoc(p) {
    const doc = {
      name: p.name || 'Untitled', molecule: p.molecule || 'DNA', seq: p.seq || '', circular: !!p.circular,
      features: p.features || [], primers: p.primers || [], meta: p.meta || {}
    };
    doc.features.forEach((f, i) => { f.id = i + 1; if (!f.color) f.color = colorForType(f.type); });
    return doc;
  }

  function featureName(type, q) {
    for (const k of ['label', 'gene', 'product', 'standard_name', 'note']) if (q[k] && q[k][0]) return q[k][0].slice(0, 80);
    return type;
  }
  const strandOf = parts => (parts.length ? parts[0].strand : 0);

  // ── GenBank ──────────────────────────────────────────────
  // Location text such as join(complement(1..5),8..10) → [{ from, to, strand, ... }] in reading order (see location.js). Returns null
  // when no part lies on this record (a location on another record, which CloneBio does not follow, or text that cannot be read).
  function parseLocation(text, opts) {
    const r = loc.parseInsdc(text, opts);
    return r.parts.length ? r.parts : null;
  }

  // The INSDC qualifier names: letters, digits, underscore, apostrophe and hyphen.
  const QUAL_KEY = /^[A-Za-z0-9_'-]+$/;
  const QUAL_START = /^\/([A-Za-z0-9_'-]+)(=|$)/;
  // Qualifiers whose wrapped lines are joined with nothing (they hold no spaces).
  const GLUE_KEYS = new Set(['translation', 'transl_except', 'anticodon', 'db_xref', 'protein_id']);
  // Keys the feature table defines as literal text or controlled vocabulary: written without quotes.
  const LITERAL_KEYS = new Set(['anticodon', 'citation', 'codon_start', 'compare', 'direction', 'estimated_length', 'mod_base', 'number', 'rpt_type', 'rpt_unit_range', 'tag_peptide', 'transl_except', 'transl_table']);
  const FORCED_CUT = 58;          // a line of this many characters after the 21 columns of indent reaches column 79: it was cut, not wrapped
  const CAPS = { value: 64 * 1024, translation: 1024 * 1024, perFeature: 1000, features: 200000, line: 1024 * 1024, block: 256 * 1024 };

  // Lines of a feature's qualifiers (as they stand in the file, with their indent) → { q: { key: [values] }, order: [[key, index, flags]] }.
  // flags: 1 = written without quotes (or as a bare flag), 2 = written as an empty quoted value. A line starts a new qualifier only
  // when no quote is open and it looks like /name or /name=; a quote is open while an odd number of " has been read in the value.
  function parseQualifiers(lines, ctx) {
    const warn = ctx && ctx.warn;
    const q = {}, order = [];
    let key = null, value = '', isFlag = false, open = false, prevText = '', prevValuePart = '', count = 0, capped = false;
    const cap = k => (k === 'translation' ? CAPS.translation : CAPS.value);
    const flush = () => {
      if (!key) return;
      let v = value, flags = 0;
      if (isFlag) { v = ''; flags = 1; }
      else if (v[0] === '"') {
        v = (v.length >= 2 && v.endsWith('"') && !open) ? v.slice(1, -1) : v.slice(1);
        v = v.replace(/""/g, '"');
        if (v === '') flags = 2;
      } else flags = 1;
      if (v.length > cap(key)) { v = v.slice(0, cap(key)); if (warn) warn('QUAL_CAP', 'The value of /' + key + ' was longer than ' + cap(key) + ' characters and was cut.'); }
      if (count >= CAPS.perFeature) { if (!capped && warn) warn('QUAL_CAP', 'A feature with more than ' + CAPS.perFeature + ' qualifiers was cut.'); capped = true; return; }
      count++;
      (q[key] = q[key] || []).push(v);
      order.push([key, q[key].length - 1, flags]);
    };
    const quotes = s => { let c = 0; for (let i = 0; i < s.length; i++) if (s.charCodeAt(i) === 34) c++; return c & 1; };
    for (const raw of lines) {
      let line = raw.length > CAPS.line ? raw.slice(0, CAPS.line) : raw;
      let ind = 0; while (ind < 21 && line.charCodeAt(ind) === 32) ind++;
      line = line.slice(ind).replace(/\s+$/, '');
      const m = open ? null : QUAL_START.exec(line.replace(/^\s+/, ''));
      if (m) {
        flush();
        const text = line.replace(/^\s+/, '');
        key = m[1]; isFlag = m[2] === '';
        value = isFlag ? '' : text.slice(m[0].length);
        open = quotes(value) === 1;
        prevText = text; prevValuePart = value.replace(/^"/, '');
      } else if (key) {
        // translations are one long word, a cut line has no space in it; everything else was wrapped at a space
        const glue = GLUE_KEYS.has(key) || (prevText.length >= FORCED_CUT && (line[0] === ' ' || !/ /.test(prevValuePart.replace(/^\s+/, ''))));
        value += (glue ? '' : ' ') + line;
        if (quotes(line)) open = !open;
        prevText = line; prevValuePart = line;
        if (value.length > cap(key) + 8) value = value.slice(0, cap(key) + 8);
      }
    }
    flush();
    return { q, order };
  }

  // Returns { features, source, unplaced }; `source` holds the qualifiers of the whole-molecule "source" entry, which
  // is kept apart from the features so it does not draw as one giant feature. `unplaced` lists features none of whose
  // parts lie on this record: they cannot be drawn, so they are kept as they were and written back.
  function parseFeatureTable(lines, ctx) {
    const c = ctx || {};
    const features = [], unplaced = [];
    const sources = [];
    let cur = null;
    let overCap = false;
    const finish = () => {
      if (!cur) return;
      if (features.length + unplaced.length >= CAPS.features) { if (!overCap && c.warn) c.warn('QUAL_CAP', 'A record with more than ' + CAPS.features + ' features was cut.'); overCap = true; cur = null; return; }
      const text = cur.loc.join('');
      const r = loc.parseInsdc(text, { n: c.n, circular: c.circular });
      for (const w of r.warnings) if (c.warn) c.warn(w.code, w.message + ' (' + cur.type + ' ' + text.slice(0, 60) + ')');
      const pq = parseQualifiers(cur.q, c);
      if (cur.type === 'source') { const s = { qualifiers: pq.q, qOrder: pq.order, location: text }; if (c.n !== undefined && text === '1..' + c.n) s.whole = true; sources.push(s); }
      else if (!r.parts.length) {
        unplaced.push({ type: cur.type, location: r.remote || text, qualifiers: pq.q, qOrder: pq.order });
        if (c.warn) c.warn('LOC_DROPPED', 'The ' + cur.type + ' at ' + text.slice(0, 60) + ' has no part on this record, so it is kept but not drawn.');
      } else {
        const parts = r.parts;
        const q = pq.q;
        // GenBank cannot say "no direction"; CloneBio notes it in a qualifier so a saved file reads back the same.
        const undirected = q.clonebio_direction && q.clonebio_direction[0] === 'none';
        delete q.clonebio_direction;
        // a feature type that is not a valid GenBank key was saved as misc_feature, with its own name kept alongside
        if (q.clonebio_type) { cur.type = q.clonebio_type[0]; delete q.clonebio_type; }
        if (undirected) parts.forEach(p => { p.strand = 0; });
        const strand = strandOf(parts);
        const color = colourOf(q, strand);
        const f = { type: cur.type, name: featureName(cur.type, q), strand, locations: parts, qualifiers: q, qOrder: pq.order, color };
        if (r.locOp === 'order') f.locOp = 'order';
        if (r.remote) f.remote = r.remote;
        features.push(f);
      }
      cur = null;
    };
    for (const line of lines) {
      if (!line.trim()) continue;
      if (/^ {1,8}\S/.test(line) && !/^ {9,}/.test(line)) {
        finish();
        const m = /^ {1,8}(\S+)\s+(\S.*)$/.exec(line);
        if (m) cur = { type: m[1], loc: [m[2].trim()], q: [] };
      } else if (cur) {
        const t = line.trim();
        if (t.startsWith('/') || cur.q.length) cur.q.push(line);
        else cur.loc.push(t);
      }
    }
    finish();
    return { features, source: sources[0] || null, sources, unplaced };
  }

  // ── sequence letters of a flat file ──
  // Reads the sequence section of a record: digits and white space are ignored; U is read as T (meta.rna says so); a gap or any
  // character that is not a nucleotide code becomes N so that no position shifts, and every such change is counted into a warning.
  // Case is kept as runs of lower-case letters (see applySequenceMeta). A protein record keeps its letters.
  function readSequence(raw, protein, warn, opts) {
    const dropGaps = !!(opts && opts.gaps === 'drop');
    const text = String(raw);
    if (protein) return { seq: dna.cleanProtein(text.replace(/\d/g, '')), protein: true };
    const out = [], runs = [];
    let gaps = 0, invalid = 0, sawT = false, sawU = false, lowerN = 0, upperN = 0, runFrom = -1;
    for (let i = 0; i < text.length; i++) {
      const c = text.charCodeAt(i);
      if (c <= 32 || (c >= 48 && c <= 57)) continue;
      let ch = text[i];
      const isLetter = (c >= 65 && c <= 90) || (c >= 97 && c <= 122);
      const lower = c >= 97 && c <= 122;
      if (isLetter) {
        ch = ch.toUpperCase();
        if (ch === 'U') { sawU = true; ch = 'T'; } else if (ch === 'T') sawT = true;
        if (!'ACGTRYSWKMBDHVN'.includes(ch)) { invalid++; ch = 'N'; }
        if (lower) lowerN++; else upperN++;
      } else if (dropGaps && (ch === '-' || ch === '.')) { gaps++; continue; } else { if (ch === '-' || ch === '.') gaps++; else invalid++; ch = 'N'; }
      const pos = out.length;
      out.push(ch);
      if (lower && isLetter) { if (runFrom < 0) runFrom = pos; } else if (runFrom >= 0) { runs.push([runFrom, pos]); runFrom = -1; }
    }
    if (runFrom >= 0) runs.push([runFrom, out.length]);
    const res = { seq: out.join(''), rna: sawU && !sawT, mixedUT: sawU && sawT };
    if (gaps && warn) warn('SEQ_GAP', gaps + (dropGaps ? ' gap character(s) were removed from the sequence.' : ' gap character(s) in the sequence were read as N so that positions do not move.'));
    if (invalid && warn) warn('SEQ_INVALID', invalid + ' character(s) that are not nucleotide codes were read as N.');
    if (res.mixedUT && warn) warn('SEQ_MIXED_UT', 'The sequence has both T and U; every U was read as T.');
    if (!lowerN && !upperN) res.style = null;
    else if (!upperN && !runs.length) res.style = 'lower';
    else if (!runs.length) res.style = 'upper';
    else if (runs.length > 100000) { res.style = 'upper'; if (warn) warn('QUAL_CAP', 'More than 100000 lower-case runs; the letters were read as upper case.'); }
    else { res.style = 'mixed'; res.runs = runs; }
    // a record with lower-case letters only is the usual case in a flat file; it needs no note
    return res;
  }
  function applySequenceMeta(meta, sq) {
    if (sq.rna) meta.rna = true;
    if (sq.style) meta.caseStyle = sq.style;
    if (sq.runs) meta.caseRuns = sq.runs;
  }
  // The letters of a document as a file writes them: U for T when the record is RNA, and the case it had (flat files default to lower
  // case, FASTA to upper case, when the record carries no case of its own).
  function sequenceText(doc, dflt) {
    const meta = doc.meta || {};
    let s = doc.seq;
    if (meta.rna && doc.molecule !== 'protein') s = s.replace(/T/g, 'U');
    if (meta.caseStyle === 'mixed' && meta.caseRuns && doc.molecule !== 'protein') {
      const up = s.toUpperCase();
      let out = '', at = 0;
      for (const [a, b] of meta.caseRuns) { const x = Math.min(a, s.length), y = Math.min(b, s.length); if (y <= x || x < at) continue; out += up.slice(at, x) + up.slice(x, y).toLowerCase(); at = y; }
      return out + up.slice(at);
    }
    if (meta.caseStyle === 'upper') return s.toUpperCase();
    if (meta.caseStyle === 'lower') return s.toLowerCase();
    return dflt === 'lower' ? s.toLowerCase() : s.toUpperCase();
  }

  // ── header blocks (shared by GenBank and EMBL) ──
  const stripBom = s => (s.charCodeAt(0) === 0xFEFF ? s.slice(1) : s);
  const MONTHS = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];
  const cleanName = s => String(s || 'Untitled').replace(/\s+/g, '_').slice(0, 255);
  // Wrapped header lines are joined with a space, except after a line cut at the full width that holds one unbroken word.
  const joinText = (parts, width) => {
    const w = width || 67;
    let out = '', prev = '';
    for (const raw of parts) {
      const s = raw.trim();
      if (!s) continue;
      out += (out && !(prev.length >= w && !/ /.test(prev)) ? ' ' : '') + s;
      prev = s;
    }
    return out;
  };

  // LOCUS <name> <length> bp|aa [<molecule type>] [linear|circular] [<division>] [<date>], read by tokens.
  function parseLocusLine(line, warn) {
    const tok = line.trim().split(/\s+/);
    if (tok.length < 4 || !/^\d+$/.test(tok[2]) || !/^(bp|aa)$/i.test(tok[3])) return null;
    const out = { name: tok[1], length: Number(tok[2]), unit: tok[3].toLowerCase() };
    if (out.name.length > 255) { if (warn) warn('QUAL_CAP', 'A record name longer than 255 characters was cut.'); out.name = out.name.slice(0, 255); }
    let rest = tok.slice(4);
    const di = rest.findIndex(x => /^\d{1,2}-[A-Za-z]{3}-\d{4}$/.test(x));
    if (di >= 0) { out.date = rest[di]; rest = rest.filter((x, i) => i !== di); }
    const ti = rest.findIndex(x => /^(linear|circular)$/i.test(x));
    if (ti >= 0) { out.topology = rest[ti].toLowerCase(); out.moleculeType = rest.slice(0, ti).join(' '); rest = rest.slice(ti + 1); }
    else if (rest.length && /DNA|RNA/i.test(rest[0])) { out.moleculeType = rest[0]; rest = rest.slice(1); }
    if (rest.length && /^[A-Z]{3}$/.test(rest[0])) out.division = rest[0];
    if (!out.moleculeType) delete out.moleculeType;
    return out;
  }

  // The header of a GenBank record (the lines between LOCUS and FEATURES) as blocks: a line starting in column 1 opens a block, indented
  // lines continue it.
  function genbankBlocks(lines, warn) {
    const blocks = [];
    let size = 0;
    for (const l of lines) {
      if (!l.trim()) continue;
      if (/^\S/.test(l)) { const m = /^(\S+)\s*(.*)$/.exec(l); blocks.push({ tag: m[1], head: m[2], rest: [] }); size = l.length; }
      else if (blocks.length) {
        size += l.length;
        if (size > CAPS.block) { if (size - l.length <= CAPS.block && warn) warn('QUAL_CAP', 'A header block longer than ' + CAPS.block + ' characters was cut.'); continue; }
        blocks[blocks.length - 1].rest.push(l);
      }
    }
    return blocks;
  }
  const REF_FIELDS = { AUTHORS: 'authors', CONSRTM: 'consrtm', TITLE: 'title', JOURNAL: 'journal', MEDLINE: 'medline', PUBMED: 'pubmed', REMARK: 'remark' };
  function genbankReference(b) {
    const m = /^(\d+)\s*(.*)$/.exec(b.head) || [0, '', b.head];
    const ref = { n: m[1] === '' ? null : Number(m[1]), range: m[2] };
    let cur = null, text = [];
    const end = () => { if (cur) { if (REF_FIELDS[cur]) ref[REF_FIELDS[cur]] = joinText(text); else (ref.other = ref.other || []).push([cur, joinText(text)]); } cur = null; text = []; };
    for (const l of b.rest) {
      const s = /^ {1,3}([A-Z]+)\s*(.*)$/.exec(l);
      if (s && /^ {1,3}[A-Z]/.test(l) && !/^ {4,}/.test(l)) { end(); cur = s[1]; text = [s[2]]; } else text.push(l);
    }
    end();
    return ref;
  }
  function applyGenbankBlocks(blocks, meta) {
    const extra = [];
    for (const b of blocks) {
      const all = [b.head].concat(b.rest);
      switch (b.tag) {
        case 'DEFINITION': meta.definition = joinText(all); break;
        case 'ACCESSION': meta.accession = joinText(all); break;
        case 'VERSION': meta.version = joinText(all); break;
        case 'KEYWORDS': meta.keywords = joinText(all); break;
        case 'DBLINK': meta.dblink = all.map(x => x.trim()).filter(Boolean); break;
        case 'COMMENT': meta.comment = [b.head].concat(b.rest.map(x => x.replace(/^ {1,12}/, ''))).join('\n').trim(); break;
        case 'SOURCE': {
          const org = { source: b.head.trim() };
          const i = b.rest.findIndex(x => /^ {1,3}ORGANISM\b/.test(x));
          if (i >= 0) { org.name = b.rest[i].replace(/^ {1,3}ORGANISM\s*/, '').trim(); org.lineage = joinText(b.rest.slice(i + 1)); }
          meta.organism = org; break;
        }
        case 'REFERENCE': (meta.references = meta.references || []).push(genbankReference(b)); break;
        default: extra.push({ tag: b.tag, lines: [b.head].concat(b.rest.map(x => x.replace(/^ {1,12}/, ''))) });
      }
    }
    if (extra.length) meta.extra = { format: 'genbank', blocks: extra };
  }

  // Puts what the feature table gave into the record's meta: the sources (the first is also meta.source), and the features that
  // have no part on this record.
  function applyTable(meta, table) {
    if (table.sources.length) { meta.sources = table.sources; meta.source = table.sources[0]; }
    if (table.unplaced.length) meta.unplaced = table.unplaced;
  }

  function parseGenBank(text) {
    const docs = [];
    for (const block of stripBom(String(text)).replace(/\r\n?/g, '\n').split(/^\/\/[ \t]*$/m)) {
      const lines = block.split('\n').map(l => (l.length > CAPS.line ? l.slice(0, CAPS.line) : l));
      const iLocus = lines.findIndex(l => /^LOCUS\s/.test(l));
      if (iLocus < 0) continue;
      const W = makeWarn();
      const locus = parseLocusLine(lines[iLocus], W.warn);
      if (!locus) continue;
      const iFeat = lines.findIndex(l => /^FEATURES\b/.test(l));
      const iOrig = lines.findIndex(l => /^ORIGIN\b/.test(l));
      const iEnd = [iOrig, lines.findIndex((l, i) => i > iFeat && /^(CONTIG|BASE COUNT)\b/.test(l))].filter(i => i >= 0).sort((a, b) => a - b)[0];
      const featureLines = iFeat < 0 ? [] : lines.slice(iFeat + 1, iEnd >= 0 ? iEnd : lines.length);
      const iHeadEnd = [iFeat, iOrig].filter(i => i >= 0).sort((a, b) => a - b)[0];
      const protein = locus.unit === 'aa';
      const rawSeq = iOrig < 0 ? '' : lines.slice(iOrig + 1).join('\n');
      const sq = readSequence(rawSeq, protein, W.warn);
      const seq = sq.seq;
      const meta = {};
      const headerLines = lines.slice(iLocus + 1, iHeadEnd >= 0 ? iHeadEnd : lines.length);
      const blocks = genbankBlocks(headerLines, W.warn);
      // a CONTIG block sits after the features in a file; it is kept with the others
      if (iFeat >= 0) { const iC = lines.findIndex((l, i) => i > iFeat && /^CONTIG\b/.test(l)); if (iC >= 0) blocks.push(...genbankBlocks(lines.slice(iC, iOrig >= 0 && iOrig > iC ? iOrig : lines.length).filter(l => !/^BASE COUNT\b/.test(l)), W.warn)); }
      applyGenbankBlocks(blocks, meta);
      meta.locus = { name: locus.name };
      for (const k of ['moleculeType', 'topology', 'division', 'date']) if (locus[k]) meta.locus[k] = locus[k];
      const circular = !protein && locus.topology === 'circular';
      const table = parseFeatureTable(featureLines, { n: seq.length, circular, warn: W.warn });
      applyTable(meta, table);
      applySequenceMeta(meta, sq);
      pullHistory(meta);
      meta.declaredLength = locus.length;
      if (!protein && locus.length !== seq.length) W.warn('SEQ_LENGTH_MISMATCH', 'The header says ' + locus.length + ' bases but ' + seq.length + ' were read.');
      const kept = protein ? { features: table.features, dropped: [] } : dropUnpairedPrimers(table.features, seq, W.warn);
      if (kept.dropped.length) meta.extra = Object.assign(meta.extra || { format: 'genbank', blocks: [] }, { droppedFeatures: kept.dropped });
      attachWarnings(meta, W);
      docs.push(makeDoc({ name: locus.name, molecule: protein ? 'protein' : 'DNA', seq, circular, features: kept.features, meta }));
    }
    return docs;
  }

  // Hard cut every `width` characters (location text and anything that has no spaces to break at).
  function wrapText(text, width) {
    const out = [];
    for (let i = 0; i < text.length; i += width) out.push(text.slice(i, i + width));
    return out.length ? out : [''];
  }

  // DNA when every letter is a nucleotide code and nearly all are plain A, C, G, T, U or N; a short protein such as MKV
  // uses only letters that are also ambiguity codes, but it is mostly not A, C, G, T.
  function looksLikeDna(letters) {
    if (!/^[ACGTUNRYSWKMBDHV]*$/.test(letters)) return false;
    if (!letters.length) return true;
    let plain = 0;
    for (const c of letters) if ('ACGTUN'.includes(c)) plain++;
    return plain / letters.length >= 0.9;
  }

  // Wraps text for a column of `width` characters. A break goes at a space that has a non-space before it (the space is dropped, and
  // the reader puts exactly one back), never so that the next line starts with "/", and always so that the line is at most width - 1
  // long, so that a line of `width` characters can only be a cut one. Text with no such space is cut at exactly `width`.
  // `noBreak` text (translations and the like) is always cut.
  function wrapValue(text, width, noBreak) {
    const out = [];
    let rest = text;
    while (rest.length > width) {
      let cut = -1;
      // a continuation starting with "/" is avoided where another space allows; otherwise it is taken, since a cut line must hold no space
      if (!noBreak) for (const strict of [true, false]) {
        for (let i = width - 1; i > 0; i--) if (rest.charCodeAt(i) === 32 && rest.charCodeAt(i - 1) !== 32 && (!strict || rest[i + 1] !== '/')) { cut = i; break; }
        if (cut >= 0) break;
      }
      if (cut < 0) { out.push(rest.slice(0, width)); rest = rest.slice(width); } else { out.push(rest.slice(0, cut)); rest = rest.slice(cut + 1); }
    }
    out.push(rest);
    return out;
  }
  const wrapQualifier = (text, key, width) => wrapValue(text, width, GLUE_KEYS.has(key));

  // A warning collector for one record: at most 200 are kept, all are counted.
  function makeWarn() {
    const list = []; let count = 0;
    return { list, warn(code, message, line) { count++; if (list.length < 200) list.push(line ? { code, line, message } : { code, message }); }, count: () => count };
  }
  const warnTo = o => (o && o.warnings ? (code, message) => o.warnings.push({ code, message }) : null);
  const attachWarnings = (meta, W) => { if (W.count()) { meta.warnings = W.list; meta.warningCount = W.count(); } };
  const featureLocation = (f, doc, o) => loc.formatInsdc(f, doc.seq.length, { circular: doc.circular, warnings: o && o.warnings });

  // One qualifier as text. Keys the feature table defines as literal are written without quotes when the value allows it, and so is any
  // value that was read without quotes; everything else is quoted, with " doubled.
  function qualifierText(key, value, bare, emptyQuoted) {
    const v = String(value);
    if (v === '') return emptyQuoted ? '/' + key + '=""' : '/' + key;
    if ((LITERAL_KEYS.has(key) || bare) && /^[^\s"]{1,50}$/.test(v)) return '/' + key + '=' + v;
    return '/' + key + '="' + v.replace(/"/g, '""') + '"';
  }
  // A feature's qualifiers in the order they were read (qOrder), then any added since in object order, as [{ k, v, bare, emptyQuoted }].
  function orderedQualifiers(q, qOrder) {
    const out = [], used = new Set();
    for (const [k, i, flags] of qOrder || []) {
      if (!q[k] || q[k][i] === undefined) continue;
      used.add(k + '\u0000' + i);
      out.push({ k, v: q[k][i], bare: !!(flags & 1), emptyQuoted: !!(flags & 2) });
    }
    for (const k of Object.keys(q)) q[k].forEach((v, i) => { if (!used.has(k + '\u0000' + i)) out.push({ k, v, bare: false, emptyQuoted: false }); });
    return out;
  }
  // The text lines (without the left margin) of qualifiers. A newline in a value becomes one space and a name that is not a valid
  // qualifier name is not written; both are reported through `warn`.
  function qualifierLines(list, warn) {
    const lines = [];
    for (const { k, v, bare, emptyQuoted } of list) {
      if (!QUAL_KEY.test(k)) { if (warn) warn('QUAL_KEY', 'The qualifier name "' + String(k).slice(0, 30) + '" is not allowed in a feature table and was not written.'); continue; }
      let val = String(v);
      if (/[\r\n]/.test(val)) { val = val.replace(/[\r\n]+/g, ' '); if (warn) warn('QUAL_NEWLINE', 'A line break in the value of /' + k + ' was written as a space.'); }
      for (const l of wrapQualifier(qualifierText(k, val, bare, emptyQuoted), k, 58)) lines.push(l);
    }
    return lines;
  }
  // Private colour qualifiers (Wave 1 spec 03, S7). Other programs keep a feature's colour in a pair of qualifiers named like
  // <prefix>_fwdcolor and <prefix>_revcolor. They are opaque here: held and written like any other qualifier, in the order read.
  // The colour shown for a feature is read from the first pair (the reverse one for a minus-strand feature). Only when the colour
  // was changed in CloneBio are the values of the pairs present set to the new colour, in place; with no pair present, one is added.
  const COLOUR_KEY = /_(fwd|rev)colou?r$/i;
  // The names written for a colour chosen in CloneBio on a feature that had none; interchange qualifier names, not a reference.
  const DEFAULT_COLOUR_KEYS = ['ApEinfo_fwdcolor', 'ApEinfo_revcolor'];
  const colourKeys = q => Object.keys(q).filter(k => COLOUR_KEY.test(k) && q[k].length);
  function colourOf(q, strand) {
    const ks = colourKeys(q);
    const pick = which => ks.find(k => COLOUR_KEY.exec(k)[1].toLowerCase() === which);
    const k = strand < 0 ? (pick('rev') || pick('fwd')) : (pick('fwd') || pick('rev'));
    return k ? q[k][0] : null;
  }
  function withColour(q, f) {
    const def = colorForType(f.type), fromFile = colourOf(q, f.strand);
    if ((f.color || def) === (fromFile === null ? def : fromFile)) return;
    const ks = colourKeys(q), want = f.color && f.color !== def ? f.color : null;
    if (ks.length) {
      // set in place: the same names and positions; a colour that is back to the type's own removes the pairs
      for (const k of ks) { if (want) q[k] = q[k].map((v, i) => (i === 0 ? want : v)); else delete q[k]; }
    } else if (want) for (const k of DEFAULT_COLOUR_KEYS) q[k] = [want];
  }
  // Everything a flat file writes for one feature: its key, location text and qualifier list. Nothing is invented for a feature that was
  // read from a file; one made in the program gets /label from its name so the name survives.
  function featureEntry(f, doc, o) {
    const q = {};
    for (const k of Object.keys(f.qualifiers || {})) q[k] = f.qualifiers[k].slice();
    withColour(q, f);
    if ((!f.qOrder || f.nameSetByUser) && !q.label && !q.gene && !q.product && f.name && f.name !== f.type) q.label = [f.name];
    if (f.strand === 0) q.clonebio_direction = ['none'];
    if (featureKey(f) !== f.type) q.clonebio_type = [f.type];
    return { key: featureKey(f), location: featureLocation(f, doc, o), quals: orderedQualifiers(q, f.qOrder) };
  }
  // The feature table of a document as entries: the source, then the features, then those that could not be placed.
  function featureEntries(doc, o) {
    const n = doc.seq.length, meta = doc.meta || {}, entries = [];
    const srcOut = sourceWithHistory(meta);
    if (srcOut) {
      const first = meta.source || {};
      entries.push({ key: 'source', location: first.location && !first.whole ? first.location : '1..' + n, quals: orderedQualifiers(srcOut.qualifiers, srcOut.qOrder) });
      for (const s of (meta.sources || []).slice(1)) {
        const q = {}; for (const k of Object.keys(s.qualifiers || {})) q[k] = s.qualifiers[k].slice();
        entries.push({ key: 'source', location: s.location && !s.whole ? s.location : '1..' + n, quals: orderedQualifiers(q, s.qOrder) });
      }
    }
    for (const f of doc.features) entries.push(featureEntry(f, doc, o));
    for (const g of (meta.extra && meta.extra.droppedFeatures) || []) entries.push(featureEntry(g, doc, o));
    for (const u of meta.unplaced || []) {
      const q = {}; for (const k of Object.keys(u.qualifiers || {})) q[k] = u.qualifiers[k].slice();
      entries.push({ key: String(u.type), location: u.location, quals: orderedQualifiers(q, u.qOrder) });
    }
    return entries;
  }
  // Entries as feature-table lines: `lead` + key padded to 16 + location, continuation lines `cont` + text.
  function entryLines(entries, lead, cont, warn) {
    const out = [];
    for (const e of entries) {
      const locLines = wrapText(e.location, 58);
      out.push(lead + e.key.padEnd(16) + locLines[0]);
      for (const l of locLines.slice(1)) out.push(cont + l);
      for (const l of qualifierLines(e.quals, warn)) out.push(cont + l);
    }
    return out;
  }

  // A header block: TAG padded to 12 columns, the text wrapped to the rest of the line, continuation lines indented 12.
  function headerBlock(tag, text, out, indent) {
    const ind = indent || 12;
    const lines = wrapValue(String(text).replace(/[\r\n]+/g, ' '), 79 - ind, false);
    out.push(tag.padEnd(ind) + lines[0]);
    for (const l of lines.slice(1)) out.push(' '.repeat(ind) + l);
  }
  const rangeToGenbank = r => { const m = /^(\d+)\s*-\s*(\d+)$/.exec(String(r || '').trim()); return m ? '(bases ' + m[1] + ' to ' + m[2] + ')' : String(r || ''); };
  const rangeToEmbl = r => { const m = /^\(bases (\d+) to (\d+)\)$/.exec(String(r || '').trim()); return m ? m[1] + '-' + m[2] : String(r || ''); };

  function writeGenBank(doc, opts) {
    const o = opts || {}, warn = warnTo(o);
    const n = doc.seq.length, isProt = doc.molecule === 'protein';
    const meta = doc.meta || {}, lc = meta.locus || {};
    const name = cleanName(doc.name);
    const d = o.date || new Date();
    const today = String(d.getDate()).padStart(2, '0') + '-' + MONTHS[d.getMonth()] + '-' + d.getFullYear();
    const mol = lc.moleculeType || (meta.rna ? 'RNA' : 'DNA');
    const out = [];
    out.push('LOCUS       ' + name.padEnd(16) + ' ' + String(n).padStart(11) + (isProt ? ' aa            ' : ' bp    ' + mol.padEnd(8) + (doc.circular ? 'circular' : 'linear  ')) + ' ' + (lc.division || 'SYN') + ' ' + (lc.date || today));
    headerBlock('DEFINITION', meta.definition || '.', out);
    headerBlock('ACCESSION', meta.accession || '.', out);
    if (meta.version) headerBlock('VERSION', meta.version, out);
    if (meta.dblink && meta.dblink.length) { out.push('DBLINK      ' + meta.dblink[0]); for (const l of meta.dblink.slice(1)) out.push(' '.repeat(12) + l); }
    if (meta.keywords || o.ddbj) headerBlock('KEYWORDS', meta.keywords || '.', out);
    if (meta.organism) {
      const org = meta.organism;
      headerBlock('SOURCE', org.source || org.name || '.', out);
      if (org.name) { headerBlock('  ORGANISM', org.name, out); if (org.lineage) for (const l of wrapValue(org.lineage, 67, false)) out.push(' '.repeat(12) + l); }
    }
    for (const r of meta.references || []) {
      out.push('REFERENCE   ' + (r.n == null ? '' : r.n) + (r.range ? '  ' + rangeToGenbank(r.range) : ''));
      for (const [tag, key] of [['AUTHORS', 'authors'], ['CONSRTM', 'consrtm'], ['TITLE', 'title'], ['JOURNAL', 'journal'], ['MEDLINE', 'medline'], ['PUBMED', 'pubmed'], ['REMARK', 'remark']]) if (r[key]) headerBlock('  ' + tag, r[key], out);
      for (const [tag, v] of r.other || []) headerBlock('  ' + tag, v, out);
    }
    if (meta.comment) out.push('COMMENT     ' + meta.comment.replace(/[\r]/g, '').split('\n').join('\n            '));
    const sameFamily = meta.extra && meta.extra.format === 'genbank';
    if (meta.extra && meta.extra.blocks && meta.extra.blocks.length) {
      if (sameFamily) for (const b of meta.extra.blocks) { out.push(String(b.tag).padEnd(12) + (b.lines[0] || '')); for (const l of b.lines.slice(1)) out.push(' '.repeat(12) + l); }
      else if (warn) warn('HDR_DROPPED', meta.extra.blocks.length + ' header block(s) of another format were not written.');
    }
    out.push('FEATURES             Location/Qualifiers');
    for (const l of entryLines(featureEntries(doc, o), '     ', ' '.repeat(21), warn)) out.push(l);
    out.push('ORIGIN');
    const letters = sequenceText(doc, 'lower');
    for (let i = 0; i < n; i += 60) {
      const groups = letters.slice(i, i + 60).match(/.{1,10}/g) || [];
      out.push(String(i + 1).padStart(9) + ' ' + groups.join(' '));
    }
    out.push('//');
    return out.join('\n') + '\n';
  }

  // ── FASTA ────────────────────────────────────────────────
  // Is a string of letters DNA or protein? A RefSeq-style accession prefix in the header decides first. Any letter that only a protein
  // uses (E F I J L O P Q Z) means protein. All letters in ACGTUN and 12 or more of them is DNA. A string that is mostly nucleotide
  // letters but is short, holds X or an ambiguity code, is called DNA with low confidence ({ guess: 'low' }) so the program can ask.
  function guessMolecule(letters, header) {
    const first = String(header || '').split(/\s+/)[0];
    if (/^(NP_|XP_|YP_|WP_)/.test(first)) return { molecule: 'protein' };
    if (/^(NC_|NM_|NR_|XM_|XR_|NG_)/.test(first)) return { molecule: 'DNA' };
    if (!letters.length) return { molecule: 'DNA' };
    if (/[EFIJLOPQZ*]/.test(letters)) return { molecule: 'protein' };
    let plain = 0;
    for (let i = 0; i < letters.length; i++) if ('ACGTUN'.includes(letters[i])) plain++;
    const frac = plain / letters.length;
    if (frac < 0.7) return { molecule: 'protein' };
    if (frac === 1 && letters.length >= 12) return { molecule: 'DNA' };
    return { molecule: 'DNA', guess: 'low' };
  }
  const guessWarning = 'The sequence is short or has unusual letters, so it is not certain that it is DNA. Check whether it is DNA or protein.';

  // One record's sequence text → { seq, molecule, meta pieces }. Used by FASTA and plain text.
  // `force` ('DNA' or 'protein') is the person's answer for a sequence too short to tell: it replaces the guess and no note is raised.
  function readPlainSequence(body, header, W, force) {
    const letters = body.replace(/[^A-Za-z*]/g, '').toUpperCase();
    const g = force === 'protein' ? { molecule: 'protein' } : force === 'DNA' ? { molecule: 'DNA' } : guessMolecule(letters, header);
    if (g.molecule === 'protein') return { molecule: 'protein', seq: letters };
    const sq = readSequence(body, false, W.warn, { gaps: 'drop' });
    if (g.guess) W.warn('GUESS_MOLECULE', guessWarning);
    return { molecule: 'DNA', seq: sq.seq, sq, guess: g.guess };
  }

  function parseFasta(text, opts) {
    const docs = [], force = opts && opts.molecule;
    for (const block of stripBom(String(text)).replace(/\r\n?/g, '\n').split(/^>/m).slice(1)) {
      const nl = block.indexOf('\n');
      const header = (nl < 0 ? block : block.slice(0, nl)).trim();
      // lines starting with ; inside a record are comments
      const body = nl < 0 ? '' : block.slice(nl + 1).split('\n').filter(l => l[0] !== ';').join('\n');
      const W = makeWarn();
      const r = readPlainSequence(body, header, W, force);
      const meta = { definition: header };
      if (r.sq) applySequenceMeta(meta, r.sq);
      if (r.guess) meta.guess = r.guess;
      attachWarnings(meta, W);
      const circular = /\bcircular\b/i.test(header);
      docs.push(makeDoc({ name: header.split(/\s+/)[0] || 'Untitled', molecule: r.molecule, seq: r.seq, circular: r.molecule === 'DNA' && circular, meta }));
    }
    return docs;
  }

  // A format that holds no annotations says so when the record has some.
  function warnLossy(doc, o, what) {
    const w = warnTo(o), meta = doc.meta || {};
    if (!w) return;
    if (doc.features.length || (meta.references && meta.references.length) || meta.comment) w('FMT_UNSUPPORTED_BY_TARGET', what + ' holds only the sequence; the features, references and comments were not written.');
  }

  function writeFasta(doc, opts) {
    warnLossy(doc, opts, 'FASTA');
    const name = (doc.name || 'Untitled').replace(/\s+/g, '_');
    const def = doc.meta && doc.meta.definition && doc.meta.definition !== '.' ? String(doc.meta.definition).replace(/[\r\n]+/g, ' ') : '';
    let header = def ? (def === name || def.startsWith(name + ' ') ? def : name + ' ' + def) : name;
    if (doc.circular && !/\bcircular\b/i.test(header)) header += ' circular';
    const lines = ['>' + header];
    const letters = sequenceText(doc, 'upper');
    for (let i = 0; i < letters.length; i += 70) lines.push(letters.slice(i, i + 70));
    return lines.join('\n') + '\n';
  }

  // ── DDBJ ─────────────────────────────────────────────────
  // DDBJ publishes its records in the same INSDC flat-file layout as GenBank (LOCUS, FEATURES, ORIGIN, the same location
  // syntax and qualifiers), so a DDBJ file is the GenBank layout with the header fields DDBJ always fills in (here KEYWORDS).
  // Nothing in the layout differs beyond that, and any GenBank reader reads it back.
  function writeDdbj(doc, opts) { return writeGenBank(doc, Object.assign({}, opts, { ddbj: true })); }

  // ── EMBL ─────────────────────────────────────────────────
  // Flat file: two-letter line codes, XX spacer lines, FT feature table (same locations and qualifiers as GenBank, with an FT
  // prefix) and an SQ sequence block of lines 80 wide: six groups of ten, then the running base count. Nucleotides only.
  function emblLines(tag, text, out, width) {
    for (const l of wrapValue(String(text).replace(/[\r\n]+/g, ' '), width || 75, false)) out.push(tag + '   ' + l);
  }
  function writeEmbl(doc, opts) {
    const o = opts || {}, warn = warnTo(o);
    if (doc.molecule === 'protein') throw new Error('EMBL files hold nucleotide sequences. Save a protein as GenBank, FASTA or plain text.');
    const n = doc.seq.length, meta = doc.meta || {}, lc = meta.locus || {};
    const fromEmbl = meta.extra && meta.extra.format === 'embl';
    const name = cleanName(doc.name);
    const mol = fromEmbl && lc.moleculeType ? lc.moleculeType : (meta.rna ? 'genomic RNA' : 'genomic DNA');
    const sv = fromEmbl && lc.sv ? lc.sv : (meta.version && /\.(\d+)/.exec(meta.version) ? /\.(\d+)/.exec(meta.version)[1] : '1');
    const out = [];
    out.push('ID   ' + name + '; SV ' + sv + '; ' + (doc.circular ? 'circular' : 'linear') + '; ' + mol + '; ' + (fromEmbl && lc.dataClass ? lc.dataClass : 'STD') + '; ' + (lc.division || 'SYN') + '; ' + n + ' BP.');
    out.push('XX');
    out.push('AC   ' + (meta.accession && meta.accession !== '.' ? meta.accession.replace(/;?\s*$/, ';') : 'unknown;'));
    out.push('XX');
    if (fromEmbl && meta.extra.blocks) for (const b of meta.extra.blocks) if (b.tag === 'DT') { for (const l of b.lines) out.push('DT   ' + l); out.push('XX'); }
    emblLines('DE', meta.definition || '.', out);
    out.push('XX');
    if (meta.keywords) { emblLines('KW', meta.keywords, out); out.push('XX'); }
    if (meta.organism && meta.organism.name) {
      emblLines('OS', meta.organism.name, out);
      if (meta.organism.lineage) emblLines('OC', meta.organism.lineage, out);
      out.push('XX');
    }
    for (const r of meta.references || []) {
      out.push('RN   [' + (r.n == null ? 1 : r.n) + ']');
      if (r.remark) emblLines('RC', r.remark, out);
      if (r.range) out.push('RP   ' + rangeToEmbl(r.range));
      if (r.pubmed) out.push('RX   PUBMED; ' + r.pubmed + '.');
      if (r.consrtm) emblLines('RG', r.consrtm, out);
      if (r.authors) emblLines('RA', r.authors.replace(/;?$/, ';'), out);
      if (r.title) emblLines('RT', '"' + r.title + '";', out);
      if (r.journal) emblLines('RL', r.journal, out);
      for (const [tag, v] of r.other || []) emblLines('RL', tag + ': ' + v, out);
      out.push('XX');
    }
    for (const x of meta.dblink || []) { const m = /^([^:]+):\s*(.*)$/.exec(x); emblLines('DR', m ? m[1] + '; ' + m[2] + '.' : x, out); }
    if (meta.dblink && meta.dblink.length) out.push('XX');
    if (meta.comment) { for (const c of meta.comment.replace(/\r/g, '').split('\n')) out.push('CC   ' + c); out.push('XX'); }
    if (meta.extra && meta.extra.blocks && meta.extra.blocks.length) {
      if (fromEmbl) {
        for (const b of meta.extra.blocks) if (b.tag !== 'DT') { for (const l of b.lines) out.push(String(b.tag).slice(0, 2) + '   ' + l); out.push('XX'); }
      } else if (warn) warn('HDR_DROPPED', meta.extra.blocks.length + ' header block(s) of another format were not written.');
    }
    out.push('FH   Key             Location/Qualifiers');
    out.push('FH');
    for (const l of entryLines(featureEntries(doc, o), 'FT   ', 'FT' + ' '.repeat(19), warn)) out.push(l);
    out.push('XX');
    const letters = sequenceText(doc, 'lower'), lower = letters.toLowerCase(), count = ch => (lower.match(new RegExp(ch, 'g')) || []).length;
    const a = count('a'), c = count('c'), g = count('g'), t = count('t') + count('u');
    out.push('SQ   Sequence ' + n + ' BP; ' + a + ' A; ' + c + ' C; ' + g + ' G; ' + t + ' T; ' + (n - a - c - g - t) + ' other;');
    for (let i = 0; i < n; i += 60) {
      const groups = letters.slice(i, i + 60).match(/.{1,10}/g) || [];
      const body = '     ' + groups.map(x => x.padEnd(10)).join(' ');
      out.push(body.padEnd(71) + String(Math.min(n, i + 60)).padStart(9));
    }
    out.push('//');
    return out.join('\n') + '\n';
  }

  // ID line, new form (name; SV 1; circular; genomic DNA; STD; SYN; 400 BP.) and old form (name  standard; circular DNA; SYN; 40 BP.).
  function parseEmblId(rest) {
    const f = rest.split(';').map(x => x.trim());
    const out = { name: (f[0].split(/\s+/)[0] || '').slice(0, 255) };
    if (/^SV\s+\S+/i.test(f[1] || '')) {
      out.sv = f[1].replace(/^SV\s+/i, '');
      if (/^(linear|circular)$/i.test(f[2] || '')) out.topology = f[2].toLowerCase();
      if (f[3]) out.moleculeType = f[3];
      if (f[4]) out.dataClass = f[4];
      if (f[5]) out.division = f[5];
    } else {
      const m = /(circular|linear)/i.exec(f[1] || '');
      if (m) out.topology = m[1].toLowerCase();
      const mt = (f[1] || '').replace(/(circular|linear)/i, '').trim();
      if (mt) out.moleculeType = mt;
      const cls = f[0].split(/\s+/).slice(1).join(' ');
      if (cls) out.dataClass = cls;
      if (/^[A-Z]{3}$/.test(f[2] || '')) out.division = f[2];
    }
    const len = /(\d+)\s*(BP|AA)\b/i.exec(rest);
    if (len) out.length = Number(len[1]);
    return out;
  }

  function parseEmbl(text) {
    const docs = [];
    for (const block of stripBom(String(text)).replace(/\r\n?/g, '\n').split(/^\/\/[ \t]*$/m)) {
      const lines = block.split('\n').map(l => (l.length > CAPS.line ? l.slice(0, CAPS.line) : l));
      const idLine = lines.find(l => /^ID {3}\S/.test(l));
      if (!idLine) continue;
      const W = makeWarn();
      const id = parseEmblId(idLine.slice(5));
      const meta = {};
      const text = tag => lines.filter(l => l.startsWith(tag + ' ') || l === tag).map(l => l.slice(5));
      const de = joinText(text('DE'), 75);
      if (de && de !== '.') meta.definition = de;
      const ac = joinText(text('AC')).replace(/;\s*$/, '');
      if (ac && ac !== 'unknown') meta.accession = ac;
      if (id.sv && meta.accession) meta.version = meta.accession.split(/[;\s]/)[0] + '.' + id.sv;
      const kw = joinText(text('KW'), 75);
      if (kw) meta.keywords = kw;
      const os = joinText(text('OS'), 75);
      if (os) meta.organism = { name: os, lineage: joinText(text('OC'), 75) };
      const dr = text('DR').map(x => x.trim()).filter(Boolean);
      if (dr.length) meta.dblink = dr.map(x => { const m = /^([^;]+);\s*(.*?)\.?$/.exec(x); return m ? m[1] + ': ' + m[2] : x; });
      const cc = lines.filter(l => /^CC( |$)/.test(l)).map(l => l.slice(5)).join('\n').trim();
      if (cc) meta.comment = cc;
      // references: RN opens one, the other R lines belong to it
      let ref = null;
      const extra = [];
      let lastTag = null, lastBlock = null;
      for (const l of lines) {
        const tag = l.slice(0, 2);
        if (!/^[A-Z]{2}( |$)/.test(l)) continue;
        const body = l.slice(5);
        if (tag === 'RN') { ref = { n: Number((/\d+/.exec(body) || [0])[0]) || null }; (meta.references = meta.references || []).push(ref); continue; }
        if (ref && /^R[CPXGATL]$/.test(tag)) {
          const add = (k, v) => { ref[k] = ref[k] ? ref[k] + ' ' + v.trim() : v.trim(); };
          if (tag === 'RP') ref.range = body.trim();
          else if (tag === 'RX') { const m = /PUBMED;\s*(\d+)/i.exec(body); if (m) ref.pubmed = m[1]; }
          else if (tag === 'RA') add('authors', body.replace(/;\s*$/, ''));
          else if (tag === 'RT') add('title', body.replace(/^"/, '').replace(/";?\s*$/, ''));
          else if (tag === 'RL') add('journal', body);
          else if (tag === 'RG') add('consrtm', body);
          else if (tag === 'RC') add('remark', body);
          continue;
        }
        if (['ID', 'AC', 'DE', 'KW', 'OS', 'OC', 'DR', 'CC', 'XX', 'FH', 'FT', 'SQ', 'SV'].includes(tag)) { lastTag = null; continue; }
        if (tag === lastTag && lastBlock) lastBlock.lines.push(body); else { lastBlock = { tag, lines: [body] }; extra.push(lastBlock); lastTag = tag; }
      }
      if (extra.length) meta.extra = { format: 'embl', blocks: extra };
      meta.locus = { name: id.name };
      for (const k of ['moleculeType', 'topology', 'division', 'dataClass', 'sv']) if (id[k]) meta.locus[k] = id[k];
      if (!meta.extra) meta.extra = { format: 'embl', blocks: [] };
      const iSq = lines.findIndex(l => /^SQ\s/.test(l));
      const sq = readSequence(iSq < 0 ? '' : lines.slice(iSq + 1).join('\n'), false, W.warn);
      const seq = sq.seq, circular = id.topology === 'circular';
      const table = parseFeatureTable(lines.filter(l => /^FT/.test(l)).map(l => '  ' + l.slice(2)), { n: seq.length, circular, warn: W.warn });
      applyTable(meta, table);
      applySequenceMeta(meta, sq);
      pullHistory(meta);
      if (id.length !== undefined && id.length !== seq.length) W.warn('SEQ_LENGTH_MISMATCH', 'The header says ' + id.length + ' bases but ' + seq.length + ' were read.');
      const kept = dropUnpairedPrimers(table.features, seq, W.warn);
      if (kept.dropped.length) meta.extra.droppedFeatures = kept.dropped;
      attachWarnings(meta, W);
      docs.push(makeDoc({ name: id.name, molecule: 'DNA', seq, circular, features: kept.features, meta }));
    }
    return docs;
  }

  // ── GFF3 ─────────────────────────────────────────────────
  // Annotation lines (seqid, source, type, start, end, score, strand, phase, attributes) followed by the sequence in a ##FASTA
  // section (specification: GFF3 version 1.26, https://github.com/The-Sequence-Ontology/Specifications/blob/master/gff3.md).
  // A feature of several parts is several lines sharing an ID; a part over the origin is split at the origin (as the GenBank
  // reader also gives it back, as two parts). The type column is a Sequence Ontology term (so.js).
  const hex2 = c => '%' + c.toString(16).toUpperCase().padStart(2, '0');
  // Column 9 values and tag names: tab, newline, carriage return, every control character, % ; = & , are written as %XX.
  const gffEsc = v => { let out = ''; for (const ch of String(v)) { const c = ch.codePointAt(0); out += (c < 0x20 || c === 0x7f || ch === '%' || ch === ';' || ch === '=' || ch === '&' || ch === ',') ? hex2(c) : ch; } return out; };
  // Column 1 (the sequence id): everything outside [a-zA-Z0-9.:^*$@!+_?-|] is written as %XX per UTF-8 byte.
  const gffSeqid = v => { let out = ''; const enc = new TextEncoder(); for (const ch of String(v)) { if (/[a-zA-Z0-9.:^*$@!+_?|-]/.test(ch)) out += ch; else for (const b of enc.encode(ch)) out += hex2(b); } return out; };
  // %XX runs are decoded as UTF-8; a run that is not valid UTF-8 stays as written (only that run, not the whole value).
  const gffUnesc = v => String(v).replace(/(?:%[0-9A-Fa-f]{2})+/g, run => { try { return decodeURIComponent(run); } catch (_) { return run; } });
  // The defined tags of the specification keep their capital letter; CloneBio's /note and /db_xref are written under them.
  const GFF_TAG_OF = { note: 'Note', db_xref: 'Dbxref' }, QUAL_OF_TAG = { Note: 'note', Dbxref: 'db_xref' };
  const GFF_CHILD_OF_GENE = new Set(['exon', 'mRNA', 'CDS', 'tRNA', 'rRNA', 'ncRNA', 'misc_RNA']);

  // Phase of part i of a CDS read in `parts` order: the bases to skip at its start so that it begins on a codon boundary.
  const gffPhase = (consumed, codonStart) => (3 - ((((consumed - (codonStart - 1)) % 3) + 3) % 3)) % 3;

  // The tag that ties a transcript or coding part to its gene in a flat file.
  const geneTag = f => { const q = f.qualifiers || {}; return (q.locus_tag && q.locus_tag[0]) || (q.gene && q.gene[0]) || ''; };
  const insidePieces = (inner, outer, n) => {
    const a = loc.physicalParts(inner.locations, n), b = loc.physicalParts(outer.locations, n);
    return a.length > 0 && a.every(p => b.some(r => p.from >= r.from && p.to <= r.to));
  };

  // One record: its comment lines, ##sequence-region, feature lines and its FASTA lines. `ctx` holds what a file shares between records:
  // the seqids and feature IDs already used (a GFF3 ID is unique in the whole file) and the pragmas already written.
  function gffRecord(doc, warn, ctx) {
    if (doc.molecule === 'protein') throw new Error('GFF3 describes nucleotide sequences. Save a protein as GenBank, FASTA or plain text.');
    const meta = doc.meta || {};
    const n = doc.seq.length, name = doc.name || 'Untitled';
    let id = gffSeqid(name);
    if (ctx.seqids.has(id)) {
      let k = 2; while (ctx.seqids.has(id + '_' + k)) k++;
      if (warn) warn('GFF_SEQID_RENAMED', 'Two records are named "' + name + '"; the second was written as ' + id + '_' + k + ' so that the file keeps them apart.');
      id += '_' + k;
    }
    ctx.seqids.add(id);
    if (warn && ((meta.references && meta.references.length) || (meta.extra && meta.extra.blocks && meta.extra.blocks.length) || meta.comment || meta.keywords)) warn('HDR_DROPPED', 'GFF3 holds no header blocks (references, keywords, comments); they were not written.');
    // the identifier travels as a plain comment line (every reader ignores it) and as an attribute of the region line
    const gq = (meta.source && meta.source.qualifiers) || {}, gffIdent = k => { const v = gq[k] && gq[k][0]; return typeof v === 'string' && /^[0-9a-fA-F-]{36}$/.test(v) ? v : null; };
    const gffId = gffIdent('clonebio_id'), gffParent = gffIdent('clonebio_parent');
    const out = [];
    if (gffId) out.push('# clonebio_id=' + gffId);
    if (gffParent) out.push('# clonebio_parent=' + gffParent);
    out.push('##sequence-region ' + id + ' ' + coords.toGff({ from: 0, to: n }).start + ' ' + n);
    for (const pr of meta.gffPragmas || []) if (!ctx.pragmas.has(pr)) { ctx.pragmas.add(pr); out.push(pr); }
    const used = ctx.used;
    let regionId = name + '_region', rk = 2;
    while (used.has(regionId)) regionId = name + '_region_' + rk++;
    used.add(regionId);
    out.push([id, 'CloneBio', 'region', 1, n, '.', '+', '.', 'ID=' + gffEsc(regionId) + ';Name=' + gffEsc(name) + (doc.circular ? ';Is_circular=true' : '') + (gffId ? ';clonebio_id=' + gffId : '')].join('\t'));

    // one ID per feature, never two the same (a copied feature would otherwise merge with its original on reading)
    const finalId = [], firstOf = new Map();
    doc.features.forEach((f, i) => {
      const want = (f.gff && f.gff.id) || 'feature' + (i + 1);
      let idv = want, k = 2;
      while (used.has(idv)) idv = want + '_' + k++;
      used.add(idv); finalId.push(idv);
      if (!firstOf.has(want)) firstOf.set(want, idv);
    });
    // a feature with no parent of its own, from a flat file: the mRNA or gene that has its tag and holds its span
    const parentOf = (f, i) => {
      const g = f.gff || {};
      if (g.parent) return (Array.isArray(g.parent) ? g.parent : [g.parent]).map(p => firstOf.get(p) || p);
      if (!GFF_CHILD_OF_GENE.has(f.type)) return null;
      const tag = geneTag(f); if (!tag) return null;
      const want = f.type === 'CDS' || f.type === 'exon' ? ['mRNA', 'gene'] : ['gene'];
      for (const t of want) {
        const j = doc.features.findIndex((h, k) => k !== i && h.type === t && geneTag(h) === tag && insidePieces(f, h, n));
        if (j >= 0) return [finalId[j]];
      }
      return null;
    };
    const unmapped = new Set();
    doc.features.forEach((f, i) => {
      const q = Object.assign({}, f.qualifiers);
      delete q.label;
      const g = f.gff || {};
      const codonStart = parseInt((q.codon_start || ['1'])[0], 10) || 1;
      const attrs = ['ID=' + gffEsc(finalId[i]), 'Name=' + gffEsc(f.name || f.type)];
      const parents = parentOf(f, i);
      if (parents && parents.length) attrs.push('Parent=' + parents.map(gffEsc).join(','));
      if (f.color && f.color !== colorForType(f.type)) attrs.push('color=' + gffEsc(f.color));
      for (const k of Object.keys(q)) attrs.push(gffEsc(GFF_TAG_OF[k] || k) + '=' + q[k].map(gffEsc).join(','));
      if (f.strand === 0) attrs.push('clonebio_direction=none');
      if (warn && f.remote) warn('LOC_REMOTE', 'The ' + f.type + ' "' + f.name + '" has parts on another record or gaps; only the parts on this record were written.');
      if (warn && f.locations.some(p => p.fromMax !== undefined || p.toMin !== undefined || p.pick)) warn('FMT_UNSUPPORTED_BY_TARGET', 'An uncertain position of "' + f.name + '" was written as its outer span.');
      const soTerm = so.termForKey(f.type);
      if (!soTerm && !unmapped.has(f.type)) { unmapped.add(f.type); if (warn) warn('SO_UNMAPPED', 'The feature type "' + f.type + '" has no Sequence Ontology term in the built-in table; it was written as it is.'); }
      const typeCol = gffEsc(soTerm || f.type);
      const parts = loc.physicalParts(f.locations, n);
      let consumed = 0;
      parts.forEach((p, k) => {
        const strand = f.strand === 0 ? '.' : (p.strand < 0 ? '-' : '+');
        const own = attrs.slice();
        if (parts.length > 1) own.push('clonebio_part=' + (k + 1));
        let r;
        if (loc.isSite(p)) { r = coords.siteToGff(p.from); own.push('clonebio_site=' + p.from); } else r = coords.toGff(p);
        const open = [p.openFrom ? 'from' : '', p.openTo ? 'to' : ''].filter(Boolean).join(',');
        if (open) own.push('clonebio_open=' + open);
        const phase = f.type === 'CDS' ? String(gffPhase(consumed, codonStart)) : '.';
        consumed += loc.isSite(p) ? 0 : p.to - p.from;
        out.push([id, gffEsc(g.source || 'CloneBio'), typeCol, r.start, r.end, g.score || '.', strand, phase, own.join(';')].join('\t'));
      });
    });
    const fasta = ['>' + id + (doc.circular ? ' circular' : '')];
    const letters = sequenceText(doc, 'upper');
    for (let i = 0; i < n; i += 70) fasta.push(letters.slice(i, i + 70));
    return { lines: out, fasta };
  }

  // The writer of one document (what the app's Save does for one tab).
  function writeGff3(doc, opts) { return writeGff3Records([doc], opts); }

  // Several documents in one file: one ##gff-version line, then for each record its ##sequence-region, region line and features, then a
  // single ##FASTA section with every sequence (the form of the GFF3 specification for a file of several sequences). Records keep their
  // own seqid; a repeated name or feature ID gets a numeric suffix because an ID is unique in the whole file.
  function writeGff3Records(docs, opts) {
    const o = opts || {}, warn = warnTo(o);
    if (!Array.isArray(docs) || !docs.length) throw new Error('There is no record to write.');
    const ctx = { seqids: new Set(), used: new Set(), pragmas: new Set() };
    const out = ['##gff-version 3'], fasta = [];
    for (const d of docs) {
      const r = gffRecord(d, warn, ctx);
      out.push(...r.lines); fasta.push(...r.fasta);
    }
    out.push('##FASTA', ...fasta);
    return out.join('\n') + '\n';
  }

  const GFF_OWN = new Set(['ID', 'Name', 'color', 'Parent', 'clonebio_direction', 'clonebio_part', 'clonebio_site', 'clonebio_open']);
  // the stated phases of a CDS (in reading order, from the first) against the part lengths: the phase after a part is fixed by its length
  const phasesAgree = (stated, lengths) => {
    let ph = +stated[0];
    for (let i = 0; i < lengths.length; i++) {
      if (+stated[i] !== ph) return false;
      ph = (3 - ((((lengths[i] - ph) % 3) + 3) % 3)) % 3;
    }
    return true;
  };

  function parseGff3(text) {
    const lines = stripBom(String(text)).replace(/\r\n?/g, '\n').split('\n');
    const iFa = lines.findIndex(l => /^##FASTA\s*$/.test(l));
    const isFeatureLine = l => { const c = l.split('\t'); return c.length >= 9 && /^\d+$/.test(c[3]) && /^\d+$/.test(c[4]); };
    const fasta = iFa < 0 ? [] : parseFasta(lines.slice(iFa + 1).filter(l => !isFeatureLine(l)).join('\n'));
    const head = iFa < 0 ? lines : lines.slice(0, iFa);
    const pragmas = head.filter(l => l.startsWith('##') && !/^##(gff-version|sequence-region|FASTA)\b/.test(l));
    const regions = new Map();
    for (const l of head) { const m = /^##sequence-region\s+(\S+)\s+(\d+)\s+(\d+)/.exec(l); if (m) regions.set(m[1], { start: +m[2], end: +m[3] }); }
    const rows = head.map((l, i) => ({ c: l.split('\t'), line: i + 1 })).filter(r => r.c[0] && !r.c[0].startsWith('#') && r.c.length >= 8);
    const afterFasta = iFa < 0 ? 0 : lines.slice(iFa + 1).filter(isFeatureLine).length;
    // every ID in the file, to check each Parent against
    const attrsOf = c => { const a = {}; for (const kv of (c[8] || '').split(';')) { const e = kv.indexOf('='); if (e > 0) a[gffUnesc(kv.slice(0, e))] = kv.slice(e + 1).split(',').map(gffUnesc); } return a; };
    const allIds = new Set();
    for (const { c } of rows) { const a = attrsOf(c); if (a.ID) allIds.add(a.ID[0]); }
    // the identifier: a comment line near the top, or the attribute of the region line (a file with several sequences names none)
    const commentOf = key => { for (const l of head) { const m = new RegExp('^#[ \\t]*' + key + '=(\\S+)').exec(l); if (m) return m[1]; } return null; };
    return fasta.map(doc => {
      const W = makeWarn();
      for (const w of (doc.meta.warnings || [])) W.warn(w.code, w.message);
      const n = doc.seq.length, rawName = doc.name;
      if (afterFasta) W.warn('GFF_AFTER_FASTA', afterFasta + ' feature line' + (afterFasta === 1 ? '' : 's') + ' after the ##FASTA line ' + (afterFasta === 1 ? 'was' : 'were') + ' not used (annotations come before the sequence).');
      const reg = regions.get(rawName);
      if (reg && (reg.start !== 1 || reg.end !== n)) W.warn('GFF_REGION', 'The ##sequence-region line says ' + reg.start + '..' + reg.end + ' but the sequence has ' + n + ' bases.');
      let regionId = null, regionName = null;
      const byId = new Map(), features = [];
      for (const { c, line } of rows.filter(r => r.c[0] === rawName)) {
        const attrs = attrsOf(c);
        const typeName = gffUnesc(c[2]);
        if (typeName === 'region' && attrs.ID && /_region$/.test(attrs.ID[0]) && +c[3] === 1 && +c[4] === n) { if (attrs.Is_circular) doc.circular = /true/i.test(attrs.Is_circular[0]); if (attrs.clonebio_id) regionId = attrs.clonebio_id[0]; if (attrs.Name) regionName = attrs.Name[0]; continue; }
        const strand = c[6] === '-' ? -1 : c[6] === '+' ? 1 : 0;
        let part;
        try {
          const siteAt = coords.siteFromGff(+c[3], +c[4], attrs.clonebio_site && attrs.clonebio_site[0]);
          if (siteAt !== null) { if (siteAt > n) throw new RangeError('The site is past the end of the sequence.'); part = { from: siteAt, to: siteAt, strand, site: true }; }
          else {
            if (!/^\d+$/.test(c[3]) || !/^\d+$/.test(c[4])) throw new RangeError('The start and end must be whole numbers.');
            const r = coords.fromGff(+c[3], +c[4]);
            if (r.to > n) throw new RangeError('The end ' + r.to + ' is past the end of the sequence (' + n + ' bases).');
            part = { from: r.from, to: r.to, strand };
          }
        } catch (e) {
          if (!(e instanceof RangeError)) throw e;
          W.warn('LOC_RANGE', 'Line ' + line + ' (' + typeName + ' ' + c[3] + '..' + c[4] + ') was not used: ' + e.message, line);
          continue;
        }
        if (attrs.clonebio_open) { const o = attrs.clonebio_open.join(','); if (/from/.test(o)) part.openFrom = true; if (/to/.test(o)) part.openTo = true; }
        const k = attrs.clonebio_part ? Number(attrs.clonebio_part[0]) : null;
        const key = (attrs.ID && attrs.ID[0]) + '|' + c[2];
        let f = attrs.ID ? byId.get(key) : null;
        if (!f) {
          const q = {};
          for (const a of Object.keys(attrs)) if (!GFF_OWN.has(a)) { const qa = QUAL_OF_TAG[a] || a; q[qa] = (q[qa] || []).concat(attrs[a]); }
          if (attrs.Name) q.label = [attrs.Name[0]];
          const type = so.keyForTerm(typeName);
          f = { type, name: featureName(type, q), strand, locations: [], qualifiers: q, color: attrs.color ? attrs.color[0] : null, none: !!attrs.clonebio_direction, rows: [] };
          const g = { source: c[1] !== '.' && c[1] !== 'CloneBio' ? gffUnesc(c[1]) : undefined, score: c[5] !== '.' ? c[5] : undefined, id: attrs.ID && attrs.ID[0], parent: attrs.Parent && (attrs.Parent.length > 1 ? attrs.Parent : attrs.Parent[0]) };
          for (const x of Object.keys(g)) if (g[x] === undefined) delete g[x];
          if (Object.keys(g).length) f.gff = g;
          features.push(f); if (attrs.ID) byId.set(key, f);
        }
        f.locations.push(part);
        f.rows.push({ k, phase: c[7] });
      }
      for (const f of features) {
        // parts in reading order: by clonebio_part when every line has it; otherwise by position (the far end first for the minus strand),
        // with a pair of parts meeting at the origin of a circular record read across it
        const idx = f.locations.map((p, i) => i);
        if (f.rows.every(r => r.k !== null && r.k >= 1)) idx.sort((a, b) => f.rows[a].k - f.rows[b].k);
        else if (f.locations.length > 1) {
          idx.sort((a, b) => f.locations[a].from - f.locations[b].from || f.locations[a].to - f.locations[b].to);
          const hasEnd = f.locations.some(p => p.to === n && !loc.isSite(p)), lo = idx.find(i => f.locations[i].from === 0 && f.locations[i].to > 0);
          if (doc.circular && hasEnd && lo !== undefined) { idx.splice(idx.indexOf(lo), 1); idx.push(lo); }
          if (f.strand < 0) idx.reverse();
        }
        const firstPhase = f.rows[idx[0]].phase;
        const stated = idx.map(i => f.rows[i].phase);
        f.locations = idx.map(i => f.locations[i]);
        if (f.type === 'CDS' && stated.every(p => /^[012]$/.test(p)) && !phasesAgree(stated, f.locations.map(p => p.to - p.from))) W.warn('GFF_PHASE', 'The phases of the CDS "' + (f.gff && f.gff.id || f.name) + '" do not fit the lengths of its parts.');
        if (f.type === 'CDS' && /^[012]$/.test(firstPhase) && +firstPhase > 0 && !f.qualifiers.codon_start) f.qualifiers.codon_start = [String(+firstPhase + 1)];
        f.strand = f.locations[0].strand;
        if (f.none || f.strand === 0) { f.strand = 0; f.locations.forEach(p => { p.strand = 0; }); }
        delete f.none; delete f.rows;
      }
      // the Parent links: each must name an ID in the file, and none may lead back to itself
      const parentsOf = f => (f.gff && f.gff.parent ? (Array.isArray(f.gff.parent) ? f.gff.parent : [f.gff.parent]) : []);
      const graph = new Map();
      for (const f of features) if (f.gff && f.gff.id) graph.set(f.gff.id, parentsOf(f));
      for (const f of features) for (const p of parentsOf(f)) if (!allIds.has(p)) W.warn('GFF_PARENT', 'The ' + f.type + ' "' + (f.gff.id || f.name) + '" names the parent "' + p + '", which is not in the file.');
      const loopSeen = new Set();
      for (const start of graph.keys()) {
        const seen = new Set([start]); let at = [start];
        while (at.length) {
          const next = [];
          for (const x of at) for (const p of graph.get(x) || []) {
            if (p === start) { if (!loopSeen.has(start)) { loopSeen.add(start); W.warn('GFF_PARENT_LOOP', 'The parent links of "' + start + '" lead back to itself.'); } continue; }
            if (!seen.has(p)) { seen.add(p); next.push(p); }
          }
          at = next;
        }
      }
      doc.features = features;
      doc.features.forEach((f, i) => { f.id = i + 1; if (!f.color) f.color = colorForType(f.type); });
      // the record's own name: the region line has it exactly; otherwise the id with its escapes decoded
      doc.name = regionName !== null && gffSeqid(regionName) === rawName ? regionName : gffUnesc(rawName);
      if (pragmas.length) doc.meta.gffPragmas = pragmas;
      const ident = fasta.length === 1 ? { clonebio_id: commentOf('clonebio_id') || regionId, clonebio_parent: commentOf('clonebio_parent') } : {};
      for (const k of Object.keys(ident)) if (ident[k]) { doc.meta.source = doc.meta.source || { qualifiers: {} }; doc.meta.source.qualifiers[k] = [ident[k]]; }
      attachWarnings(doc.meta, W);
      return doc;
    });
  }

  // ── plain text ───────────────────────────────────────────
  // Only the letters of the sequence, in blocks of ten with sixty to a line, and nothing else (no name, numbers or annotations).
  function writePlain(doc, opts) {
    warnLossy(doc, opts, 'Plain text');
    const lines = [], letters = sequenceText(doc, 'upper');
    for (let i = 0; i < letters.length; i += 60) lines.push((letters.slice(i, i + 60).match(/.{1,10}/g) || []).join(' '));
    return lines.join('\n') + '\n';
  }
  function parsePlain(text, name, opts) {
    const raw = stripBom(String(text));
    const letters = raw.replace(/[\s\d]/g, '');
    if (!letters || !/^[A-Za-z*-]+$/.test(letters)) return [];
    const W = makeWarn();
    const r = readPlainSequence(raw, '', W, opts && opts.molecule);
    const meta = {};
    if (r.sq) applySequenceMeta(meta, r.sq);
    if (r.guess) meta.guess = r.guess;
    attachWarnings(meta, W);
    return [makeDoc({ name: name || 'Untitled', molecule: r.molecule, seq: r.seq, meta })];
  }

  // The formats a document can be saved as. A protein cannot go into the nucleotide-only ones.
  const SAVE_FORMATS = [
    { id: 'gbk', label: 'GenBank (keeps annotations)', exts: ['gb', 'gbk'], write: writeGenBank, dnaOnly: true },
    // GenBank's own layout for protein records is called GenPept; the extension is .gp
    { id: 'gp', label: 'GenPept (protein, keeps annotations)', exts: ['gp'], write: writeGenBank, proteinOnly: true },
    { id: 'embl', label: 'EMBL flat file', exts: ['embl'], write: writeEmbl, dnaOnly: true },
    { id: 'ddbj', label: 'DDBJ flat file', exts: ['ddbj'], write: writeDdbj, dnaOnly: true },
    { id: 'gff3', label: 'GFF3 (annotations and sequence)', exts: ['gff3', 'gff'], write: writeGff3, dnaOnly: true },
    { id: 'fa', label: 'FASTA (sequence only)', exts: ['fa', 'fasta'], write: writeFasta },
    { id: 'txt', label: 'Plain text (sequence only)', exts: ['txt'], write: writePlain }
  ];
  const saveFormatsFor = doc => SAVE_FORMATS.filter(f => !(f.dnaOnly && doc.molecule === 'protein') && !(f.proteinOnly && doc.molecule !== 'protein'));
  function writeAs(id, doc, opts) {
    const f = SAVE_FORMATS.find(x => x.id === id);
    if (!f) throw new Error('Unknown file format ' + id);
    return f.write(doc, opts);
  }


  // ── legacy binary .dna (read only) ───────────────────────
  // A file is a run of packets: [1 byte type][4 byte big-endian length][content]. The first packet is a header (type 9).
  // CloneBio only ever reads this format. A file is taken to be one when its packets, followed one after another, fit the
  // file exactly and include a sequence.
  const PACKET = { HEADER: 0x09, SEQUENCE: 0x00, PRIMERS: 0x05, FEATURES: 0x0a, PROTEIN: 0x15 };

  function isLegacyDna(bytes) {
    if (bytes.length < 19 || bytes[0] !== PACKET.HEADER) return false;
    const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const first = dv.getUint32(1);
    if (first < 8 || first > 256) return false;
    let pos = 0, found = false;
    while (pos < bytes.length) {
      if (pos + 5 > bytes.length) return false;
      const end = pos + 5 + dv.getUint32(pos + 1);
      if (end > bytes.length) return false;
      if (bytes[pos] === PACKET.SEQUENCE || bytes[pos] === PACKET.PROTEIN) found = true;
      pos = end;
    }
    return found;
  }

  const XML_ENTITIES = { '&quot;': '"', '&apos;': "'", '&lt;': '<', '&gt;': '>', '&amp;': '&' };
  const unxml = s => s.replace(/&(quot|apos|lt|gt|amp|#\d+|#x[0-9a-fA-F]+);/g, m => {
    if (XML_ENTITIES[m]) return XML_ENTITIES[m];
    const code = m[2] === 'x' ? parseInt(m.slice(3, -1), 16) : parseInt(m.slice(2, -1), 10);
    return Number.isFinite(code) ? String.fromCodePoint(code) : m;
  });
  function attrs(text) {
    const a = {};
    const re = /([\w:.-]+)\s*=\s*"([^"]*)"/g;
    let m;
    while ((m = re.exec(text))) a[m[1]] = unxml(m[2]);
    return a;
  }

  // Notes in .dna files are often small rich-text (HTML) documents. Keep only their words.
  const HTML_ENTITIES = { nbsp: ' ', amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };
  function plainText(v) {
    if (!/^\s*<(html|body|p|span|div)\b/i.test(v)) return v;
    return v.replace(/<head[\s\S]*?<\/head>/gi, '').replace(/<style[\s\S]*?<\/style>/gi, '').replace(/<br\s*\/?>/gi, ' ').replace(/<[^>]*>/g, '')
      .replace(/&(nbsp|amp|lt|gt|quot|apos);/g, (m, k) => HTML_ENTITIES[k]).replace(/\s+/g, ' ').trim();
  }

  function parseDnaFeatures(xml, n) {
    const features = [];
    const re = /<Feature\b([^>]*?)(?:\/>|>([\s\S]*?)<\/Feature>)/g;
    let m;
    while ((m = re.exec(xml))) {
      const a = attrs(m[1]), body = m[2] || '';
      const locations = [];
      const color = null;   // colours stored in the file are not used; features get CloneBio's own palette by type
      const segRe = /<Segment\b([^>]*?)\/?>/g;
      let s;
      while ((s = segRe.exec(body))) {
        const sa = attrs(s[1]);
        if (sa.type && sa.type !== 'standard') continue;
        const r = /^(\d+)-(\d+)$/.exec(sa.range || '');
        if (!r) continue;
        let range;
        try { range = coords.fromOneBased(Number(r[1]), Number(r[2])); } catch (e) { continue; }
        if (range.to > n) continue;
        locations.push({ from: range.from, to: range.to });
      }
      if (!locations.length) continue;
      const strand = a.directionality === '2' ? -1 : a.directionality === '1' ? 1 : 0;
      locations.forEach(l => { l.strand = strand; });
      const q = {};
      const qRe = /<Q\b([^>]*?)>([\s\S]*?)<\/Q>/g;
      let qm;
      while ((qm = qRe.exec(body))) {
        const qn = attrs(qm[1]).name;
        if (!qn) continue;
        const vRe = /<V\b([^>]*?)\/?>/g;
        let v;
        while ((v = vRe.exec(qm[2]))) {
          const va = attrs(v[1]);
          const val = va.text !== undefined ? va.text : va.int !== undefined ? va.int : va.predef;
          if (val !== undefined) (q[qn] = q[qn] || []).push(plainText(String(val)));
        }
      }
      const type = a.type || 'misc_feature';
      const name = a.name || featureName(type, q);
      // The name shown in the source program is the one people know the feature by, so the label follows it.
      if (a.name) q.label = [a.name];
      features.push({ type, name, strand, locations, qualifiers: q, color });
    }
    return features;
  }

  // Primer records list every place the primer could bind, including weak partial matches. Only sites where
  // most of the primer pairs are kept. A site's `location` counts from 0 and includes its last base, unlike
  // a feature's range, which counts from 1.
  // Does the 3′ end of `primer` pair with the DNA where it sits? The site is [from, to) on the top strand; for a primer on the top strand its 3′
  // end is the site's last bases, for one on the bottom strand the site's first bases. Positions wrap round the origin (a site from 2650 to 20 on a
  // 2700 bp circle), which only matters for circular DNA.
  function threePrimePairs(primer, template, from, to, strand) {
    const n = template.length, K = Math.min(4, primer.length), tail = primer.slice(primer.length - K).toUpperCase();
    if (!n || K < 1) return false;
    const at = i => ((i % n) + n) % n;
    // primers may carry ambiguity codes (N, R, Y ...), so a letter pairs when the template base is one the code allows
    for (let i = 0; i < K; i++) {
      const code = strand > 0 ? tail[i] : tail[K - 1 - i];
      const raw = template[at(strand > 0 ? to - K + i : from + i)].toUpperCase();
      const base = strand > 0 ? raw : (dna.COMPLEMENT[raw] || 'N');
      if (!dna.matchesCode(base, code)) return false;
    }
    return true;
  }
  // A primer feature in a GenBank or EMBL file whose own letters are in its note: when its 3′ end does not pair with the DNA there it is
  // not a place the primer can be extended from, so it is not kept as a primer site. A feature with no direction is read as forward, as GenBank
  // does (only a complement() location is on the bottom strand). A feature in several parts, or one that runs over the origin, is judged at its
  // real 3′ end: the end of its last part for a top-strand primer, the start of its first part for a bottom-strand one.
  // The stretch of the top strand a feature covers, whatever order its parts are read in: a part ending at the last base joined to one
  // starting at the first base is one stretch over the origin (from the first to the second); otherwise lowest start to highest end.
  function topSpan(locations, n) {
    const pieces = loc.physicalParts(locations, n);
    if (locations.length === 1 && locations[0].from > locations[0].to) return { from: locations[0].from, to: locations[0].to };
    const hi = pieces.find(p => p.to === n && p.from < n), lo = pieces.find(p => p.from === 0 && p.to > 0);
    if (hi && lo && hi !== lo && pieces.length === 2) return { from: hi.from, to: lo.to };
    return { from: Math.min(...pieces.map(p => p.from)), to: Math.max(...pieces.map(p => p.to)) };
  }
  function dropUnpairedPrimers(features, template, warn) {
    const kept = [], dropped = [];
    for (const f of features) {
      let ok = true;
      if (f.type === 'primer_bind' && f.locations.length) {
        const m = /primer\s+([ACGTRYSWKMBDHVN]+)(?![A-Za-z])/i.exec(((f.qualifiers && f.qualifiers.note) || [''])[0] || '');
        if (m && m[1].length >= 8) {
          const span = topSpan(f.locations, template.length), strand = f.strand < 0 ? -1 : 1;
          ok = threePrimePairs(m[1], template, span.from, span.to, strand);
        }
      }
      if (ok) kept.push(f);
      else {
        dropped.push(f);
        if (warn) warn('LOC_DROPPED', 'The primer site "' + f.name + '" was not used because its 3′ end does not pair with the DNA there; it is kept in the file.');
      }
    }
    return { features: kept, dropped };
  }
  function parseDnaPrimers(xml, n, template) {
    const primers = [];
    const re = /<Primer\b([^>]*?)(?:\/>|>([\s\S]*?)<\/Primer>)/g;
    let m;
    while ((m = re.exec(xml))) {
      const a = attrs(m[1]);
      const seq = dna.cleanDna(a.sequence || '').seq;
      const binding = [];
      const bRe = /<BindingSite\b([^>]*?)(?:\/>|>[\s\S]*?<\/BindingSite>)/g;
      let b;
      while ((b = bRe.exec(m[2] || ''))) {
        const ba = attrs(b[1]);
        const r = /^(\d+)-(\d+)$/.exec(ba.location || '');
        if (!r) continue;
        let site;
        try { site = coords.fromZeroBasedInclusive(Number(r[1]), Number(r[2])); } catch (e) { continue; }
        const from = site.from, to = site.to;
        const annealed = ba.annealedBases ? ba.annealedBases.length : to - from;
        if (to > n || annealed < Math.max(12, 0.6 * seq.length)) continue;     // a weak partial match, not a binding site
        const strand = ba.boundStrand === '1' ? -1 : 1;
        // a primer is extended from its 3′ end, so a site where the 3′ end does not pair is not a place it can prime
        if (template && !threePrimePairs(seq, template, from, to, strand)) continue;
        binding.push({ from, to, strand });
      }
      primers.push({ name: a.name || 'primer', seq, binding });
    }
    return primers;
  }

  function readLegacyDna(bytes) {
    if (!isLegacyDna(bytes)) {
      const plausible = bytes.length >= 19 && bytes[0] === PACKET.HEADER && new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(1) <= 256;
      throw new Error(plausible ? 'This file is incomplete or damaged.' : 'This is not a readable .dna or .prot file.');
    }
    const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const text = new TextDecoder('utf-8');
    let pos = 0, seq = null, circular = false, featuresXml = '', primersXml = '', protein = null;
    while (pos + 5 <= bytes.length) {
      const type = bytes[pos], len = dv.getUint32(pos + 1);
      const start = pos + 5, end = start + len;
      if (end > bytes.length) throw new Error('This file is incomplete or damaged.');
      if (type === PACKET.SEQUENCE && seq === null) {
        circular = (bytes[start] & 1) === 1;
        seq = dna.cleanDna(text.decode(bytes.subarray(start + 1, end))).seq;
      } else if (type === PACKET.PROTEIN && protein === null) {
        // a protein file: a flag byte, then one letter per residue
        protein = dna.cleanProtein(text.decode(bytes.subarray(start + 1, end)));
      } else if (type === PACKET.FEATURES) featuresXml += text.decode(bytes.subarray(start, end));
      else if (type === PACKET.PRIMERS) primersXml += text.decode(bytes.subarray(start, end));
      pos = end;
    }
    if (seq === null && protein === null) throw new Error('No sequence was found in this file.');
    if (seq === null) {
      const feats = parseDnaFeatures(featuresXml, protein.length);
      const metaP = {};
      const srcP = feats.find(f => f.type === 'source');
      if (srcP) metaP.source = { qualifiers: srcP.qualifiers };
      return makeDoc({ seq: protein, molecule: 'protein', circular: false, features: feats.filter(f => f.type !== 'source'), meta: metaP });
    }
    const all = parseDnaFeatures(featuresXml, seq.length);
    const meta = {};
    const src = all.find(f => f.type === 'source');
    if (src) meta.source = { qualifiers: src.qualifiers };
    const primers = parseDnaPrimers(primersXml, seq.length, seq);
    const features = all.filter(f => f.type !== 'source');
    // a primer's binding sites are drawn as primer_bind features, which GenBank also understands
    for (const p of primers) for (const b of p.binding) {
      if (features.some(f => f.type === 'primer_bind' && f.name === p.name && f.locations[0].from === b.from && f.locations[0].to === b.to)) continue;
      features.push({ type: 'primer_bind', name: p.name, strand: b.strand, locations: [{ from: b.from, to: b.to, strand: b.strand }], qualifiers: { label: [p.name], note: ['primer ' + p.seq] }, color: TYPE_COLORS.primer_bind });
    }
    return makeDoc({ seq, circular, features, primers, meta });
  }

  // ── entry point ──────────────────────────────────────────
  // Works out the format from the content (the extension only breaks ties) and returns
  // { format, docs[] }. Traces are reported but not turned into documents yet.
  // opts.molecule ('DNA' or 'protein') settles a FASTA or plain-text sequence that is too short to tell (see needsMoleculeAnswer).
  function parse(fileName, bytes, opts) {
    const base = String(fileName || '').replace(/\.[^.]+$/, '');
    const withName = docs => { if (docs.length === 1 && (!docs[0].name || docs[0].name === 'Untitled')) docs[0].name = base || 'Untitled'; return docs; };
    if (bytes.length >= 4 && String.fromCharCode(bytes[0], bytes[1], bytes[2], bytes[3]) === 'ABIF') return { format: 'trace', docs: [] };
    if (isLegacyDna(bytes)) { const d = readLegacyDna(bytes); d.name = base || 'Untitled'; return { format: 'dna', docs: [d] }; }
    const text = new TextDecoder('utf-8').decode(bytes);
    if (/^\s*LOCUS\b/m.test(text.slice(0, 5000))) {
      const docs = parseGenBank(text);
      if (docs.length) return { format: 'genbank', docs };
    }
    if (/^ID {3}\S/m.test(text.slice(0, 3000))) {
      const docs = parseEmbl(text);
      if (docs.length) return { format: 'embl', docs };
    }
    if (/^##gff-version\s+3/m.test(text.slice(0, 2000))) {
      const docs = parseGff3(text);
      if (docs.length) return { format: 'gff3', docs };
      throw new Error('This GFF3 file has no sequence (no ##FASTA section), so there is nothing to open. Open the sequence first and add the annotations to it.');
    }
    if (/^\s*>/.test(text)) {
      const docs = parseFasta(text, opts);
      if (docs.length) return { format: 'fasta', docs: withName(docs) };
    }
    if (/\.(txt|seq|text)$/i.test(String(fileName || ''))) {
      const docs = withName(parsePlain(text, base, opts));
      if (docs.length) return { format: 'text', docs };
    }
    throw new Error('CloneBio could not tell what kind of sequence file this is.');
  }

  // True for a document whose DNA-or-protein reading was only a guess (very short, or unusual letters), so the program can ask.
  const needsMoleculeAnswer = doc => !!(doc && doc.meta && doc.meta.guess === 'low');
  // The same document read again as the person said ('DNA' or 'protein'); only FASTA and plain text have a choice to make.
  function reparseAs(fileName, bytes, molecule) {
    if (molecule !== 'DNA' && molecule !== 'protein') throw new Error('The molecule must be DNA or protein.');
    return parse(fileName, bytes, { molecule });
  }

  return { needsMoleculeAnswer, reparseAs, guessMolecule, threePrimePairs, TYPE_COLORS, colorForType, makeDoc, parseLocation, parseGenBank, writeGenBank, writeDdbj, parseEmbl, writeEmbl, parseGff3, writeGff3, writeGff3Records, writePlain, parsePlain, SAVE_FORMATS, saveFormatsFor, writeAs, parseFasta, writeFasta, isLegacyDna, readLegacyDna, parse };
});
