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
  const api = factory(load('dna'), load('coords'), load('location'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).formats = api;
})(typeof self !== 'undefined' ? self : this, function (dna, coords, loc) {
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
        const glue = GLUE_KEYS.has(key) || (prevText.length >= FORCED_CUT && !/ /.test(prevValuePart.replace(/^\s+/, '')));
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
    let source = null;
    let cur = null;
    const finish = () => {
      if (!cur) return;
      const text = cur.loc.join('');
      const r = loc.parseInsdc(text, { n: c.n, circular: c.circular });
      for (const w of r.warnings) if (c.warn) c.warn(w.code, w.message + ' (' + cur.type + ' ' + text.slice(0, 60) + ')');
      const pq = parseQualifiers(cur.q, c);
      if (cur.type === 'source') source = { qualifiers: pq.q, qOrder: pq.order, location: text };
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
        const color = (strand < 0 ? (q.ApEinfo_revcolor || q.ApEinfo_fwdcolor) : (q.ApEinfo_fwdcolor || q.ApEinfo_revcolor));
        const f = { type: cur.type, name: featureName(cur.type, q), strand, locations: parts, qualifiers: q, qOrder: pq.order, color: color ? color[0] : null };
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
    return { features, source, unplaced };
  }

  function parseGenBank(text) {
    const docs = [];
    for (const block of text.replace(/\r\n?/g, '\n').split(/^\/\/[ \t]*$/m)) {
      const locus = /^LOCUS\s+(\S+)\s+(\d+)\s+(bp|aa)\b([^\n]*)/m.exec(block);
      if (!locus) continue;
      const lines = block.split('\n');
      const iFeat = lines.findIndex(l => /^FEATURES\b/.test(l));
      const iOrig = lines.findIndex(l => /^ORIGIN\b/.test(l));
      const iEnd = [iOrig, lines.findIndex(l => /^(CONTIG|BASE COUNT)\b/.test(l))].filter(i => i >= 0).sort((a, b) => a - b)[0];
      const featureLines = iFeat < 0 ? [] : lines.slice(iFeat + 1, iEnd >= 0 ? iEnd : lines.length);
      const protein = locus[3] === 'aa';
      const raw = iOrig < 0 ? '' : lines.slice(iOrig + 1).join('\n');
      const seq = protein ? dna.cleanProtein(raw.replace(/\d/g, '')) : dna.cleanDna(raw.replace(/\d/g, '')).seq;
      const meta = {};
      const def = /^DEFINITION\s+([\s\S]*?)(?=^\S)/m.exec(block);
      if (def) meta.definition = def[1].replace(/\s*\n\s*/g, ' ').trim();
      const acc = /^ACCESSION\s+(\S.*)$/m.exec(block);
      if (acc) meta.accession = acc[1].trim();
      const com = /^COMMENT\s+([\s\S]*?)(?=^\S)/m.exec(block);
      if (com) meta.comment = com[1].replace(/^ {12}/gm, '').trim();
      const W = makeWarn();
      const circular = !protein && /\bcircular\b/i.test(locus[4]);
      const table = parseFeatureTable(featureLines, { n: seq.length, circular, warn: W.warn });
      if (table.source) meta.source = table.source;
      if (table.unplaced.length) meta.unplaced = table.unplaced;
      pullHistory(meta);
      attachWarnings(meta, W);
      const doc = makeDoc({ name: locus[1], molecule: protein ? 'protein' : 'DNA', seq, circular, features: protein ? table.features : dropUnpairedPrimers(table.features, seq), meta });
      meta.declaredLength = Number(locus[2]);
      docs.push(doc);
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
  // The type's own colour travels in two qualifiers; they are left exactly as read unless the colour was changed since.
  function withColour(q, f) {
    const def = colorForType(f.type), fromFile = (f.strand < 0 ? (q.ApEinfo_revcolor || q.ApEinfo_fwdcolor) : (q.ApEinfo_fwdcolor || q.ApEinfo_revcolor));
    if ((f.color || def) === (fromFile ? fromFile[0] : def)) return;
    delete q.ApEinfo_fwdcolor; delete q.ApEinfo_revcolor;
    if (f.color && f.color !== def) { q.ApEinfo_fwdcolor = [f.color]; q.ApEinfo_revcolor = [f.color]; }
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
    if (srcOut) entries.push({ key: 'source', location: '1..' + n, quals: orderedQualifiers(srcOut.qualifiers, srcOut.qOrder) });
    for (const f of doc.features) entries.push(featureEntry(f, doc, o));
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

  function writeGenBank(doc, opts) {
    const o = opts || {};
    const n = doc.seq.length, isProt = doc.molecule === 'protein';
    const name = (doc.name || 'Untitled').replace(/\s+/g, '_').slice(0, 24);
    const months = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];
    const d = o.date || new Date();
    const date = String(d.getDate()).padStart(2, '0') + '-' + months[d.getMonth()] + '-' + d.getFullYear();
    const out = [];
    out.push('LOCUS       ' + name.padEnd(16) + ' ' + String(n).padStart(11) + (isProt ? ' aa            ' : ' bp    DNA     ') + (isProt ? '' : (doc.circular ? 'circular' : 'linear  ')) + ' SYN ' + date);
    const meta = doc.meta || {};
    out.push('DEFINITION  ' + (meta.definition || '.'));
    out.push('ACCESSION   ' + (meta.accession || '.'));
    if (o.ddbj) out.push('KEYWORDS    .');
    if (meta.comment) out.push('COMMENT     ' + meta.comment.split('\n').join('\n            '));
    out.push('FEATURES             Location/Qualifiers');
    for (const l of entryLines(featureEntries(doc, o), '     ', ' '.repeat(21), warnTo(o))) out.push(l);
    out.push('ORIGIN');
    for (let i = 0; i < n; i += 60) {
      const chunk = doc.seq.slice(i, i + 60).toLowerCase();
      const groups = chunk.match(/.{1,10}/g) || [];
      out.push(String(i + 1).padStart(9) + ' ' + groups.join(' '));
    }
    out.push('//');
    return out.join('\n') + '\n';
  }

  // ── FASTA ────────────────────────────────────────────────
  function parseFasta(text) {
    const docs = [];
    for (const block of text.replace(/\r\n?/g, '\n').split(/^>/m).slice(1)) {
      const nl = block.indexOf('\n');
      const header = (nl < 0 ? block : block.slice(0, nl)).trim();
      const body = nl < 0 ? '' : block.slice(nl + 1);
      const letters = body.replace(/[^A-Za-z*]/g, '').toUpperCase();
      const isDna = looksLikeDna(letters);
      const seq = isDna ? dna.cleanDna(letters.replace(/U/g, /T/.test(letters) ? 'U' : 'T')).seq : letters;
      const circular = /\bcircular\b/i.test(header);
      docs.push(makeDoc({ name: header.split(/\s+/)[0] || 'Untitled', molecule: isDna ? 'DNA' : 'protein', seq, circular: isDna && circular, meta: { definition: header } }));
    }
    return docs;
  }

  function writeFasta(doc) {
    const lines = ['>' + (doc.name || 'Untitled').replace(/\s+/g, '_') + (doc.circular ? ' circular' : '')];
    for (let i = 0; i < doc.seq.length; i += 70) lines.push(doc.seq.slice(i, i + 70));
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
  function writeEmbl(doc, opts) {
    const o = opts || {};
    if (doc.molecule === 'protein') throw new Error('EMBL files hold nucleotide sequences. Save a protein as GenBank, FASTA or plain text.');
    const n = doc.seq.length, meta = doc.meta || {};
    const name = (doc.name || 'Untitled').replace(/\s+/g, '_').slice(0, 24);
    const out = [];
    out.push('ID   ' + name + '; SV 1; ' + (doc.circular ? 'circular' : 'linear') + '; genomic DNA; STD; SYN; ' + n + ' BP.');
    out.push('XX');
    out.push('AC   ' + (meta.accession && meta.accession !== '.' ? meta.accession.replace(/;?\s*$/, ';') : 'unknown;'));
    out.push('XX');
    for (const l of wrapQualifier(meta.definition || '.', 'definition', 75)) out.push('DE   ' + l);
    out.push('XX');
    if (meta.comment) { for (const c of meta.comment.split('\n')) for (const l of wrapQualifier(c, 'comment', 75)) out.push('CC   ' + l); out.push('XX'); }
    out.push('FH   Key             Location/Qualifiers');
    out.push('FH');
    for (const l of entryLines(featureEntries(doc, o), 'FT   ', 'FT' + ' '.repeat(19), warnTo(o))) out.push(l);
    out.push('XX');
    const lower = doc.seq.toLowerCase(), count = ch => (lower.match(new RegExp(ch, 'g')) || []).length;
    const a = count('a'), c = count('c'), g = count('g'), t = count('t');
    out.push('SQ   Sequence ' + n + ' BP; ' + a + ' A; ' + c + ' C; ' + g + ' G; ' + t + ' T; ' + (n - a - c - g - t) + ' other;');
    for (let i = 0; i < n; i += 60) {
      const groups = lower.slice(i, i + 60).match(/.{1,10}/g) || [];
      const body = '     ' + groups.map(x => x.padEnd(10)).join(' ');
      out.push(body.padEnd(71) + String(Math.min(n, i + 60)).padStart(9));
    }
    out.push('//');
    return out.join('\n') + '\n';
  }

  function parseEmbl(text) {
    const docs = [];
    for (const block of text.replace(/\r\n?/g, '\n').split(/^\/\/[ \t]*$/m)) {
      const id = /^ID\s+(\S+?);(?:\s*SV\s+\d+;)?\s*(linear|circular)?/m.exec(block);
      if (!id) continue;
      const lines = block.split('\n');
      const meta = {};
      const de = lines.filter(l => /^DE\s/.test(l)).map(l => l.slice(5).trim()).join(' ').trim();
      if (de && de !== '.') meta.definition = de;
      const ac = /^AC\s+(\S[^;]*);?/m.exec(block);
      if (ac && ac[1] !== 'unknown') meta.accession = ac[1].trim();
      const cc = lines.filter(l => /^CC\s/.test(l)).map(l => l.slice(5)).join('\n').trim();
      if (cc) meta.comment = cc;
      // the feature table, with the FT prefix turned to spaces, is laid out exactly as a GenBank one
      const iSq = lines.findIndex(l => /^SQ\s/.test(l));
      const seq = iSq < 0 ? '' : dna.cleanDna(lines.slice(iSq + 1).join('').replace(/[^A-Za-z]/g, '')).seq;
      const W = makeWarn(), circular = /circular/i.test(id[2] || '');
      const table = parseFeatureTable(lines.filter(l => /^FT/.test(l)).map(l => '  ' + l.slice(2)), { n: seq.length, circular, warn: W.warn });
      if (table.source) meta.source = table.source;
      if (table.unplaced.length) meta.unplaced = table.unplaced;
      pullHistory(meta);
      attachWarnings(meta, W);
      docs.push(makeDoc({ name: id[1], molecule: 'DNA', seq, circular, features: dropUnpairedPrimers(table.features, seq), meta }));
    }
    return docs;
  }

  // ── GFF3 ─────────────────────────────────────────────────
  // Annotation lines (seqid, source, type, start, end, score, strand, phase, attributes) followed by the sequence in a ##FASTA
  // section. A feature of several parts is several lines sharing an ID; a part over the origin is split at the origin (as the GenBank
  // reader also gives it back, as two parts). A few INSDC feature types are renamed to their Sequence Ontology terms and back.
  const SO_OF = { rep_origin: 'origin_of_replication', misc_feature: 'region', primer_bind: 'primer_binding_site', polyA_signal: 'polyA_signal_sequence', sig_peptide: 'signal_peptide', protein_bind: 'protein_binding_site', regulatory: 'regulatory_region', misc_recomb: 'recombination_feature', RBS: 'ribosome_entry_site' };
  const TYPE_OF = {}; for (const k of Object.keys(SO_OF)) TYPE_OF[SO_OF[k]] = k;
  const gffEsc = v => String(v).replace(/[%;=&,\t\n\r]/g, c => '%' + c.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0'));
  const gffUnesc = v => { try { return decodeURIComponent(v); } catch (_) { return v; } };

  function writeGff3(doc) {
    if (doc.molecule === 'protein') throw new Error('GFF3 describes nucleotide sequences. Save a protein as GenBank, FASTA or plain text.');
    const n = doc.seq.length, id = (doc.name || 'Untitled').replace(/\s+/g, '_').replace(/[^\w.:^*$@!+?\-|]/g, '_');
    const out = ['##gff-version 3', '##sequence-region ' + id + ' 1 ' + n];
    out.push([id, 'CloneBio', 'region', 1, n, '.', '+', '.', 'ID=' + gffEsc(id) + '_region;Name=' + gffEsc(doc.name || id) + (doc.circular ? ';Is_circular=true' : '')].join('\t'));
    doc.features.forEach((f, i) => {
      const q = Object.assign({}, f.qualifiers);
      delete q.ApEinfo_fwdcolor; delete q.ApEinfo_revcolor; delete q.label;
      const phase = f.type === 'CDS' ? String(Math.max(0, (parseInt((q.codon_start || ['1'])[0], 10) || 1) - 1)) : '.';
      const attrs = ['ID=feature' + (i + 1), 'Name=' + gffEsc(f.name || f.type)];
      if (f.color && f.color !== colorForType(f.type)) attrs.push('color=' + gffEsc(f.color));
      for (const k of Object.keys(q)) attrs.push(gffEsc(k) + '=' + q[k].map(gffEsc).join(','));
      if (f.strand === 0) attrs.push('clonebio_direction=none');
      const parts = [];
      for (const p of f.locations) { if (p.from > p.to) parts.push({ from: p.from, to: n, strand: p.strand }, { from: 0, to: p.to, strand: p.strand }); else parts.push(p); }
      for (const p of parts) {
        const strand = f.strand === 0 ? '.' : (p.strand < 0 ? '-' : '+');
        out.push([id, 'CloneBio', SO_OF[f.type] || f.type, p.from + 1, Math.max(p.to, p.from + 1), '.', strand, phase, attrs.join(';')].join('\t'));
      }
    });
    out.push('##FASTA', '>' + id + (doc.circular ? ' circular' : ''));
    for (let i = 0; i < n; i += 70) out.push(doc.seq.slice(i, i + 70));
    return out.join('\n') + '\n';
  }

  function parseGff3(text) {
    const lines = text.replace(/\r\n?/g, '\n').split('\n');
    const iFa = lines.findIndex(l => /^##FASTA/.test(l));
    const fasta = iFa < 0 ? [] : parseFasta(lines.slice(iFa + 1).join('\n'));
    const rows = (iFa < 0 ? lines : lines.slice(0, iFa)).filter(l => l && !l.startsWith('#')).map(l => l.split('\t')).filter(c => c.length >= 8);
    return fasta.map(doc => {
      const mine = rows.filter(c => c[0] === doc.name);
      const byId = new Map(), features = [];
      for (const c of mine) {
        const attrs = {};
        for (const kv of (c[8] || '').split(';')) { const e = kv.indexOf('='); if (e > 0) attrs[kv.slice(0, e)] = kv.slice(e + 1).split(',').map(gffUnesc); }
        if (c[2] === 'region' && attrs.ID && /_region$/.test(attrs.ID[0]) && +c[3] === 1 && +c[4] === doc.seq.length) { if (attrs.Is_circular) doc.circular = /true/i.test(attrs.Is_circular[0]); continue; }
        const part = { from: +c[3] - 1, to: +c[4], strand: c[6] === '-' ? -1 : c[6] === '+' ? 1 : 0 };
        const key = (attrs.ID && attrs.ID[0]) + '|' + c[2];
        let f = attrs.ID ? byId.get(key) : null;
        if (!f) {
          const q = {};
          for (const k of Object.keys(attrs)) if (!['ID', 'Name', 'color', 'Parent', 'clonebio_direction'].includes(k)) q[k] = attrs[k];
          if (attrs.Name) q.label = [attrs.Name[0]];
          const type = TYPE_OF[c[2]] || c[2];
          if (type === 'CDS' && /^[012]$/.test(c[7]) && +c[7] > 0 && !q.codon_start) q.codon_start = [String(+c[7] + 1)];
          f = { type, name: featureName(type, q), strand: part.strand, locations: [], qualifiers: q, color: attrs.color ? attrs.color[0] : null, none: !!attrs.clonebio_direction };
          features.push(f); if (attrs.ID) byId.set(key, f);
        }
        f.locations.push(part);
      }
      for (const f of features) {
        if (f.none) { f.strand = 0; f.locations.forEach(p => { p.strand = 0; }); }
        delete f.none;
      }
      doc.features = features;
      doc.features.forEach((f, i) => { f.id = i + 1; if (!f.color) f.color = colorForType(f.type); });
      return doc;
    });
  }

  // ── plain text ───────────────────────────────────────────
  // Only the letters of the sequence, in blocks of ten with sixty to a line, and nothing else (no name, numbers or annotations).
  function writePlain(doc) {
    const lines = [];
    for (let i = 0; i < doc.seq.length; i += 60) lines.push((doc.seq.slice(i, i + 60).match(/.{1,10}/g) || []).join(' '));
    return lines.join('\n') + '\n';
  }
  function parsePlain(text, name) {
    const letters = text.replace(/[\s\d]/g, '');
    if (!letters || !/^[A-Za-z*-]+$/.test(letters)) return [];
    const up = letters.replace(/-/g, '').toUpperCase();
    const isDna = looksLikeDna(up);
    const seq = isDna ? dna.cleanDna(up.replace(/U/g, /T/.test(up) ? 'U' : 'T')).seq : up;
    return [makeDoc({ name: name || 'Untitled', molecule: isDna ? 'DNA' : 'protein', seq })];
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
        const from = Number(r[1]) - 1, to = Number(r[2]);
        if (from < 0 || to > n || from === to) continue;
        locations.push({ from, to });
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
  function dropUnpairedPrimers(features, template) {
    return features.filter(f => {
      if (f.type !== 'primer_bind' || !f.locations.length) return true;
      const m = /primer\s+([ACGTRYSWKMBDHVN]+)(?![A-Za-z])/i.exec(((f.qualifiers && f.qualifiers.note) || [''])[0] || '');
      if (!m || m[1].length < 8) return true;
      const span = topSpan(f.locations, template.length), strand = f.strand < 0 ? -1 : 1;
      return threePrimePairs(m[1], template, span.from, span.to, strand);
    });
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
        const from = Number(r[1]), to = Number(r[2]) + 1;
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
  function parse(fileName, bytes) {
    const base = String(fileName || '').replace(/\.[^.]+$/, '');
    const withName = docs => { if (docs.length === 1 && (!docs[0].name || docs[0].name === 'Untitled')) docs[0].name = base || 'Untitled'; return docs; };
    if (bytes.length >= 4 && String.fromCharCode(bytes[0], bytes[1], bytes[2], bytes[3]) === 'ABIF') return { format: 'trace', docs: [] };
    if (isLegacyDna(bytes)) { const d = readLegacyDna(bytes); d.name = base || 'Untitled'; return { format: 'dna', docs: [d] }; }
    const text = new TextDecoder('utf-8').decode(bytes);
    if (/^\s*LOCUS\b/m.test(text.slice(0, 5000))) {
      const docs = parseGenBank(text);
      if (docs.length) return { format: 'genbank', docs };
    }
    if (/^\s*ID\s{3}\S+;/m.test(text.slice(0, 3000))) {
      const docs = parseEmbl(text);
      if (docs.length) return { format: 'embl', docs };
    }
    if (/^##gff-version\s+3/m.test(text.slice(0, 2000))) {
      const docs = parseGff3(text);
      if (docs.length) return { format: 'gff3', docs };
      throw new Error('This GFF3 file has no sequence (no ##FASTA section), so there is nothing to open. Open the sequence first and add the annotations to it.');
    }
    if (/^\s*>/.test(text)) {
      const docs = parseFasta(text);
      if (docs.length) return { format: 'fasta', docs: withName(docs) };
    }
    if (/\.(txt|seq|text)$/i.test(String(fileName || ''))) {
      const docs = withName(parsePlain(text, base));
      if (docs.length) return { format: 'text', docs };
    }
    throw new Error('CloneBio could not tell what kind of sequence file this is.');
  }

  return { threePrimePairs, TYPE_COLORS, colorForType, makeDoc, parseLocation, parseGenBank, writeGenBank, writeDdbj, parseEmbl, writeEmbl, parseGff3, writeGff3, writePlain, parsePlain, SAVE_FORMATS, saveFormatsFor, writeAs, parseFasta, writeFasta, isLegacyDna, readLegacyDna, parse };
});
