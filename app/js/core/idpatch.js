// Putting an identifier into a file that is otherwise unchanged, by adding or replacing only the lines it needs. Every other byte of the file
// (byte-order mark, encoding, line ends, header layout, unknown blocks) stays exactly as it was.
//
//   patchRecordText(bytes, { id, parent, history }) -> Uint8Array | null
//     bytes     the file as it is on disk
//     id        the identifier to carry (lower case text)
//     parent    the identifier of the sequence this one was copied from, or nothing
//     history   [{ at, label }] lines to add to the record of what was done
//   GenBank and DDBJ: qualifier lines at the end of the first source feature (the feature is made, spanning the whole sequence, when there
//   is none). EMBL: the same on the FT source feature. GFF3: a `# clonebio_id=` comment line after the version line, and the same name as an
//   attribute on the region line. An identifier that is already there with the same value changes nothing (the same bytes come back).
//   Gives null when the file cannot be patched safely (several records, no feature table, a quoted value over several lines in the way,
//   text that the file's own encoding could not hold); the caller then writes the whole file with the ordinary writer.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).idpatch = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const ID_KEY = 'clonebio_id', PARENT_KEY = 'clonebio_parent', HISTORY_KEY = 'clonebio_history';

  function toBinary(bytes) {
    let out = '';
    for (let i = 0; i < bytes.length; i += 8192) out += String.fromCharCode.apply(null, bytes.subarray(i, Math.min(bytes.length, i + 8192)));
    return out;
  }
  const encoder = new TextEncoder();
  const ascii = t => /^[\x00-\x7f]*$/.test(t);

  // the line that starts at `pos`: { s: start, e: end of its text, n: start of the next line, eol: its terminator }
  function lineAt(s, pos) {
    if (pos >= s.length) return null;
    const re = /\r\n|\n|\r/g; re.lastIndex = pos;
    const m = re.exec(s);
    return m ? { s: pos, e: m.index, n: m.index + m[0].length, eol: m[0] } : { s: pos, e: s.length, n: s.length, eol: '' };
  }
  const count = (s, re) => { let n = 0; re.lastIndex = 0; while (re.exec(s)) n++; return n; };

  // the value of a qualifier that sits on one line as /name="text", or undefined when it does not (an escaped quote, a value over several lines)
  function onelineValue(text, key) {
    const m = new RegExp('^\\/' + key + '="([^"]*)"\\s*$').exec(text.replace(/^(?:FT)?\s+/, ''));
    return m ? m[1] : undefined;
  }

  // qualifier text split into lines of at most `width` columns, broken at spaces
  function qualifierLines(key, value, indent) {
    const text = '/' + key + '="' + String(value).replace(/"/g, '""').replace(/[\r\n]+/g, ' ') + '"';
    const room = 80 - indent.length;
    const out = [];
    let rest = text;
    while (rest.length > room) {
      let cut = rest.lastIndexOf(' ', room);
      if (cut <= 0) cut = room;
      out.push(rest.slice(0, cut));
      rest = rest.slice(cut).replace(/^ /, '');
    }
    out.push(rest);
    return out.map(l => indent + l);
  }

  // ── GenBank / DDBJ and EMBL: the feature table ──
  // kind 'gb': feature lines start with five spaces, qualifier lines with 21; kind 'embl': 'FT   ' and 'FT' + 19 spaces.
  function patchTable(s, kind, want) {
    const gb = kind === 'gb';
    const isFeatureStart = l => (gb ? /^ {5}\S/.test(l) : /^FT {3}\S/.test(l));
    const isQual = l => (gb ? /^ {21}\S/.test(l) : /^FT {19}\S/.test(l));
    const lead = gb ? ' '.repeat(21) : 'FT' + ' '.repeat(19);
    const sourceLead = gb ? '     source          ' : 'FT   source          ';
    // find the table
    let pos = 0, line, tableStart = -1, tableFirst = null, length = null, lastFh = null;
    const lengthRe = gb ? /^LOCUS\s+\S+\s+(\d+)\s+(?:bp|aa)\b/ : /^ID\s.*?(\d+)\s+BP\b/;
    let eol = '\n';
    while ((line = lineAt(s, pos))) {
      const text = s.slice(line.s, line.e);
      if (line.eol && eol === '\n' && pos === 0) eol = line.eol;
      if (length === null) { const m = lengthRe.exec(text); if (m) length = Number(m[1]); }
      if (gb ? /^FEATURES\b/.test(text) : /^FT {3}\S/.test(text)) { tableStart = line.s; tableFirst = line; break; }
      if (!gb && /^FH\b/.test(text)) lastFh = line;
      if (gb ? /^ORIGIN\b/.test(text) : /^SQ\b/.test(text)) break;
      pos = line.n;
    }
    // an EMBL record with a feature table header but no features: the new source goes right after the header lines
    const emptyTable = tableStart < 0 && !gb && lastFh;
    if (tableStart < 0 && !emptyTable) return null;
    // the first source feature, and the lines that belong to it
    let src = null, last = null, cur = emptyTable ? null : gb ? lineAt(s, tableFirst.n) : tableFirst;
    const quals = [];
    while (cur) {
      const text = s.slice(cur.s, cur.e);
      if (gb ? !/^ /.test(text) && text !== '' : !/^FT/.test(text)) break;           // ORIGIN, CONTIG, the end of the table
      if (isFeatureStart(text)) {
        if (src) break;
        if ((gb ? /^ {5}source(\s|$)/ : /^FT {3}source(\s|$)/).test(text)) { src = cur; last = cur; }
      } else if (src && isQual(text)) { last = cur; quals.push(cur); }
      cur = lineAt(s, cur.n);
    }
    const edits = [];                                           // { at, to, text } byte ranges replaced, in file order
    const wantLines = [];
    const handle = (key, value) => {
      if (!value) return;
      let have = null, openValue = false;
      for (const q of quals) {
        const text = s.slice(q.s, q.e);
        const m = new RegExp('^' + (gb ? ' {21}' : 'FT {19}') + '\\/' + key + '=(.*)$').exec(text);
        if (!m) continue;
        have = q;
        const v = onelineValue(text, key);
        if (v === undefined) openValue = true;
        else if (v.toLowerCase() === String(value).toLowerCase()) return;     // already there
      }
      if (have) {
        if (openValue) { have.bad = true; return; }
        edits.push({ at: have.s, to: have.e, text: qualifierLines(key, value, lead)[0] });
        if (qualifierLines(key, value, lead).length !== 1) have.bad = true;
        return;
      }
      wantLines.push(...qualifierLines(key, value, lead));
    };
    handle(ID_KEY, want.id); handle(PARENT_KEY, want.parent);
    if (quals.some(q => q.bad)) return null;
    for (const h of want.history || []) wantLines.push(...qualifierLines(HISTORY_KEY, h.at + '|' + h.label, lead));
    if (!edits.length && !wantLines.length) return { insert: null, edits, eol };
    if (src) {
      if (wantLines.length) {
        const where = last.n;
        const needEol = last.eol === '';
        edits.push({ at: where, to: where, text: (needEol ? eol : '') + wantLines.join(eol) + (needEol ? '' : eol) });
      }
    } else {
      // no source feature: one is made for the whole sequence, at the top of the table
      if (length === null) return null;
      const where = emptyTable ? lastFh.n : gb ? tableFirst.n : tableStart;
      edits.push({ at: where, to: where, text: sourceLead + '1..' + length + eol + wantLines.join(eol) + eol });
    }
    return { insert: true, edits, eol };
  }

  // ── GFF3 ──
  function patchGff(s, want) {
    const v = lineAt(s, 0);
    let versionLine = null, pos = 0, line;
    while ((line = lineAt(s, pos))) { if (/^##gff-version\b/.test(s.slice(line.s, line.e))) { versionLine = line; break; } if (line.s > 4096) return null; pos = line.n; }
    if (!v || !versionLine) return null;
    if (count(s, /^>/gm) > 1) return null;                      // several sequences
    const eol = versionLine.eol || '\n';
    const edits = [];
    const comment = (key, value, anchor) => {
      if (!value) return anchor;
      const re = new RegExp('^#[ \\t]*' + key + '=(\\S*)[ \\t]*$', 'm');
      // an existing comment line, within the header lines only
      let p = 0, l, found = null;
      while ((l = lineAt(s, p))) {
        const t = s.slice(l.s, l.e);
        if (!t.startsWith('#')) break;
        const m = re.exec(t);
        if (m) { found = { l, v: m[1] }; break; }
        p = l.n;
      }
      if (found) {
        if (found.v.toLowerCase() !== String(value).toLowerCase()) edits.push({ at: found.l.s, to: found.l.e, text: '# ' + key + '=' + value });
        return found.l;
      }
      edits.push({ at: anchor.n, to: anchor.n, text: '# ' + key + '=' + value + eol });
      return anchor;
    };
    let anchor = versionLine;
    anchor = comment(ID_KEY, want.id, anchor);
    comment(PARENT_KEY, want.parent, anchor);
    // the region line also carries the identifier as an attribute
    if (want.id) {
      let p = versionLine.n, l;
      while ((l = lineAt(s, p))) {
        const t = s.slice(l.s, l.e);
        if (/^##FASTA/.test(t)) break;
        const c = t.split('\t');
        if (!t.startsWith('#') && c.length >= 9 && c[2] === 'region') {
          const m = new RegExp('(^|;)' + ID_KEY + '=([^;]*)').exec(c[8]);
          if (!m) edits.push({ at: l.e, to: l.e, text: (c[8].endsWith(';') ? '' : ';') + ID_KEY + '=' + want.id });
          else if (m[2].toLowerCase() !== want.id.toLowerCase()) { const at = l.s + t.indexOf(c[8]) + m.index + m[1].length; edits.push({ at, to: at + ID_KEY.length + 1 + m[2].length, text: ID_KEY + '=' + want.id }); }
          break;
        }
        p = l.n;
      }
    }
    return { insert: edits.length ? true : null, edits, eol };
  }

  function patchRecordText(bytes, want) {
    if (!want || !want.id) return null;
    const hist = want.history || [];
    // text that the file's own encoding might not hold stays out of a patch: it is written by the ordinary writer instead
    if (hist.some(h => !ascii(h.at + h.label))) {
      try { new TextDecoder('utf-8', { fatal: true }).decode(bytes); } catch (_) { return null; }
    }
    // a byte-order mark is skipped for the search and left exactly where it is
    const off = bytes.length >= 3 && bytes[0] === 0xEF && bytes[1] === 0xBB && bytes[2] === 0xBF ? 3 : 0;
    const s = toBinary(bytes.subarray(off));
    const head = s.slice(0, 4096);
    let r = null;
    if (/^\s*LOCUS\b/m.test(head)) {
      if (count(s, /^LOCUS\b/gm) !== 1) return null;
      r = patchTable(s, 'gb', want);
    } else if (/^ID {3}\S/m.test(head)) {
      if (count(s, /^ID {3}\S/gm) !== 1) return null;
      r = patchTable(s, 'embl', want);
    } else if (/^##gff-version\s+3/m.test(head)) r = patchGff(s, want);
    if (!r) return null;
    if (!r.edits.length) return bytes;
    // the pieces of the file between the edits are copied as they are
    let parts = [], from = 0;
    const edits = r.edits.slice().sort((a, b) => a.at - b.at);
    for (const e of edits) {
      parts.push(bytes.subarray(from, e.at + off));
      parts.push(encoder.encode(e.text));
      from = e.to + off;
    }
    parts.push(bytes.subarray(from));
    const total = parts.reduce((n, p) => n + p.length, 0);
    const out = new Uint8Array(total);
    let o = 0;
    for (const p of parts) { out.set(p, o); o += p.length; }
    return out;
  }

  return { patchRecordText };
});
