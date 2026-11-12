// Reading only the start of a sequence file, enough to list it: its name, length, kind of molecule, shape, definition line and, when the
// file carries them, its identifier and the identifier of the file it was copied from. Nothing past the first record's header is parsed,
// so a folder of tens of thousands of files can be listed without opening each in full.
//
//   scanHead(bytes, fileName, { size }) -> { format, name, length, topology, molecule, definition, id, parent, truncated }
//     bytes      the first bytes of the file (as many as were read)
//     size       the whole file's size, if known; `truncated` is true when only part of the file was given
//     format     'genbank' | 'embl' | 'fasta' | 'gff3' | 'dna' | 'trace' | 'unknown'
//     length     residues, or null when it cannot be known from the start alone (FASTA longer than what was read)
//   A file whose start cannot be understood gives { format: 'unknown' } and is listed by its file name only.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).fileheader = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const ID_KEY = 'clonebio_id', PARENT_KEY = 'clonebio_parent';
  const decode = bytes => {
    let b = bytes;
    if (b.length >= 3 && b[0] === 0xEF && b[1] === 0xBB && b[2] === 0xBF) b = b.subarray(3);
    return new TextDecoder('utf-8').decode(b);
  };
  const qual = (text, key) => { const m = new RegExp('/' + key + '="([^"\\n]*)"').exec(text); return m ? m[1] : null; };

  function scanGenBank(text) {
    const locus = /^LOCUS\s+(\S+)\s+(\d+)\s+(bp|aa)\b([^\n\r]*)/m.exec(text);
    if (!locus) return null;
    const protein = locus[3] === 'aa';
    const out = { format: 'genbank', name: locus[1], length: Number(locus[2]), topology: protein ? null : (/\bcircular\b/i.test(locus[4]) ? 'circular' : 'linear'), molecule: protein ? 'protein' : 'DNA', definition: '', id: null, parent: null };
    const def = /^DEFINITION[ \t]+([^\n]*(?:\n[ \t]+[^\n]*)*)/m.exec(text.replace(/\r\n?/g, '\n'));
    if (def) out.definition = def[1].replace(/\s*\n\s*/g, ' ').trim();
    const feat = /^FEATURES[^\n]*\n/m.exec(text.replace(/\r\n?/g, '\n'));
    if (feat) {
      const rest = text.replace(/\r\n?/g, '\n').slice(feat.index + feat[0].length);
      const first = /^ {5}(\S+)[ \t]+[^\n]*\n((?: {21}[^\n]*\n?)*)/m.exec(rest);       // the first feature; the identifiers are on the source feature, which comes first
      if (first && first[1] === 'source') { out.id = qual(first[2], ID_KEY); out.parent = qual(first[2], PARENT_KEY); }
    }
    return out;
  }
  function scanEmbl(text) {
    const id = /^ID\s+(\S+?);(?:\s*SV\s+\d+;)?\s*(linear|circular)?[^\n]*?(\d+)\s+BP\b/m.exec(text) || /^ID\s+(\S+?);(?:\s*SV\s+\d+;)?\s*(linear|circular)?/m.exec(text);
    if (!id) return null;
    const norm = text.replace(/\r\n?/g, '\n');
    const out = { format: 'embl', name: id[1], length: id[3] ? Number(id[3]) : null, topology: /circular/i.test(id[2] || '') ? 'circular' : 'linear', molecule: 'DNA', definition: '', id: null, parent: null };
    const de = norm.match(/^DE {3}[^\n]*/gm);
    if (de) out.definition = de.map(l => l.slice(5).trim()).join(' ');
    const src = /^FT {3}source[ \t]+[^\n]*\n((?:FT {19}[^\n]*\n?)*)/m.exec(norm);
    if (src) { out.id = qual(src[1], ID_KEY); out.parent = qual(src[1], PARENT_KEY); }
    return out;
  }
  function scanFasta(text, truncated) {
    const m = /^>([^\n\r]*)/m.exec(text);
    if (!m) return null;
    const header = m[1].trim();
    const body = text.slice(m.index + m[0].length);
    const next = body.indexOf('\n>');
    const sole = next < 0;
    const letters = (sole ? body : body.slice(0, next)).replace(/[^A-Za-z*]/g, '');
    const nuc = /^[ACGTUNRYSWKMBDHV]*$/i.test(letters.slice(0, 200));
    return { format: 'fasta', name: header.split(/\s+/)[0] || '', length: !truncated || !sole ? letters.length : null, topology: nuc ? (/\bcircular\b/i.test(header) ? 'circular' : 'linear') : null, molecule: nuc ? 'DNA' : 'protein', definition: header, id: null, parent: null };
  }

  function scanHead(bytes, fileName, opts) {
    const size = opts && Number.isFinite(opts.size) ? opts.size : null;
    const truncated = size != null ? bytes.length < size : false;
    const ext = (/\.([A-Za-z0-9]+)$/.exec(fileName || '') || [])[1];
    const base = { format: 'unknown', name: '', length: null, topology: null, molecule: null, definition: '', id: null, parent: null, truncated };
    const e = (ext || '').toLowerCase();
    if (e === 'dna') return Object.assign(base, { format: 'dna' });
    if (e === 'ab1') return Object.assign(base, { format: 'trace' });
    let text;
    try { text = decode(bytes); } catch (_) { return base; }
    // a head cut in the middle of a character or line is harmless: only the first lines are used
    const first = text.replace(/^\s+/, '').slice(0, 1);
    let r = null;
    try {
      if (/^\s*LOCUS\b/m.test(text.slice(0, 8000))) r = scanGenBank(text);
      else if (/^ID {3}/m.test(text.slice(0, 2000)) && /^(FH|FT|SQ|DE|AC)\b/m.test(text)) r = scanEmbl(text);
      else if (first === '>') r = scanFasta(text, truncated);
      else if (/^##gff-version/m.test(text.slice(0, 200))) r = { format: 'gff3', name: '', length: null, topology: null, molecule: 'DNA', definition: '', id: (/^#\s*clonebio_id=(\S+)/m.exec(text) || [])[1] || null, parent: null };
    } catch (_) { r = null; }
    return r ? Object.assign(base, r, { truncated }) : base;
  }

  return { scanHead, ID_KEY, PARENT_KEY };
});
