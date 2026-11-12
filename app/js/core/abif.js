// Reads Sanger sequencing trace files in the ABIF format (.ab1): the called bases, their quality values, where each
// peak is, and the four fluorescence traces. Read only.
//
//   const t = CloneBio.abif.parse(bytes)   bytes: Uint8Array
//   t.name      sample name (or '')
//   t.bases     the base calls as a string
//   t.quality   one quality value (Phred scale) per base
//   t.peaks     one trace position per base: where that base's peak sits along the traces
//   t.traces    { A, C, G, T } arrays of fluorescence, one point per scan
//   t.length    number of scan points
//
// File layout (ABIF 1.0): the text "ABIF", a version, then a directory entry that says where the list of entries is.
// Every entry names a tag such as "PBAS", gives a type, an element size and count, and where its data is; data of 4
// bytes or fewer is held in the entry itself. All numbers are big-endian. The edited calls (PBAS2, PCON2, PLOC2) are
// used when present, otherwise the instrument's own (PBAS1, PCON1, PLOC1).
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).abif = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const TYPE = { BYTE: 1, CHAR: 2, USHORT: 3, SHORT: 4, LONG: 5, FLOAT: 7, DOUBLE: 8, PSTRING: 18, CSTRING: 19, DIR: 1023 };

  // A file cut short or damaged makes a read run past its end; that is reported in plain words, never as a raw range error.
  function parse(bytes) {
    try { return parseBytes(bytes); }
    catch (e) { if (e instanceof RangeError) throw new Error('This trace file is damaged or cut short.'); throw e; }
  }

  function parseBytes(bytes) {
    if (!(bytes instanceof Uint8Array)) throw new Error('This is not a trace file.');
    // some files have text in front of the ABIF marker
    let start = 0;
    if (!(bytes[0] === 0x41 && bytes[1] === 0x42 && bytes[2] === 0x49 && bytes[3] === 0x46)) {
      start = indexOfAbif(bytes);
      if (start < 0) throw new Error('This is not an ABIF trace file (.ab1).');
    }
    const view = new DataView(bytes.buffer, bytes.byteOffset + start, bytes.byteLength - start);
    const size = view.byteLength;
    const dirCount = view.getInt32(18), dirOffset = view.getInt32(26);
    if (!(dirCount > 0) || dirOffset < 0 || dirOffset + dirCount * 28 > size) throw new Error('This trace file is damaged: its directory is outside the file.');
    const entries = [];
    for (let i = 0; i < dirCount; i++) {
      const o = dirOffset + i * 28;
      entries.push({
        name: ascii(view, o, 4), number: view.getInt32(o + 4), type: view.getInt16(o + 8), elementSize: view.getInt16(o + 10),
        count: view.getInt32(o + 12), dataSize: view.getInt32(o + 16), dataOffset: view.getInt32(o + 20), at: o
      });
    }
    const find = (name, number) => entries.find(e => e.name === name && e.number === number);

    // where an entry's bytes start: inside the entry itself when they fit in four bytes
    function where(e) {
      const off = e.dataSize <= 4 ? e.at + 20 : e.dataOffset;
      if (off < 0 || off + e.dataSize > size) throw new Error('This trace file is damaged: ' + e.name + ' lies outside the file.');
      return off;
    }
    function read(e) {
      if (!e) return null;
      const off = where(e), n = e.count;
      switch (e.type) {
        case TYPE.BYTE: { const out = new Uint8Array(n); for (let i = 0; i < n; i++) out[i] = view.getUint8(off + i); return out; }
        case TYPE.CHAR: return ascii(view, off, n);
        case TYPE.USHORT: { const out = new Uint16Array(n); for (let i = 0; i < n; i++) out[i] = view.getUint16(off + i * 2); return out; }
        case TYPE.SHORT: { const out = new Int16Array(n); for (let i = 0; i < n; i++) out[i] = view.getInt16(off + i * 2); return out; }
        case TYPE.LONG: { const out = new Int32Array(n); for (let i = 0; i < n; i++) out[i] = view.getInt32(off + i * 4); return out; }
        case TYPE.PSTRING: return ascii(view, off + 1, view.getUint8(off));
        case TYPE.CSTRING: return ascii(view, off, Math.max(0, n - 1));
        default: return null;
      }
    }

    const first = (a, b) => find(a[0], a[1]) || find(b[0], b[1]);
    const basesEntry = first(['PBAS', 2], ['PBAS', 1]);
    if (!basesEntry) throw new Error('This trace file has no base calls.');
    const bases = String(read(basesEntry)).toUpperCase();
    // quality values are bytes, but many files store them with the text type, so text is read as character codes
    const numbers = x => (typeof x === 'string' ? Array.from(x, c => c.charCodeAt(0)) : Array.from(x));
    const qual = numbers(read(first(['PCON', 2], ['PCON', 1])) || new Uint8Array(bases.length));
    const peaks = read(first(['PLOC', 2], ['PLOC', 1])) || new Int16Array(bases.length);
    let order = String(read(find('FWO_', 1)) || 'GATC').toUpperCase();
    if (!/^[ACGT]{4}$/.test(order) || new Set(order).size !== 4) order = 'GATC';
    const traces = {};
    let length = 0;
    for (let i = 0; i < 4; i++) {
      const d = read(find('DATA', 9 + i)) || read(find('DATA', 1 + i));
      if (!d) throw new Error('This trace file has no trace data.');
      traces[order[i]] = d;
      length = Math.max(length, d.length);
    }
    const name = read(find('SMPL', 1)) || read(find('LIMS', 1)) || '';
    return {
      name: String(name).trim(), bases, quality: qual.slice(0, bases.length), peaks: Array.from(peaks).slice(0, bases.length), traces, length, order,
      instrument: String(read(find('MODL', 1)) || '').trim(), run: String(read(find('RUND', 1)) || '')
    };
  }

  function ascii(view, off, n) { let s = ''; for (let i = 0; i < n; i++) s += String.fromCharCode(view.getUint8(off + i)); return s; }
  function indexOfAbif(b) { const lim = Math.min(b.length - 4, 1024); for (let i = 0; i < lim; i++) if (b[i] === 0x41 && b[i + 1] === 0x42 && b[i + 2] === 0x49 && b[i + 3] === 0x46) return i; return -1; }

  // The part of the read worth trusting: trimmed from each end until a base that is itself at or above `minQuality`
  // and sits in a window (default 10 bases) whose average is also at or above it. Returns { from, to } as a half-open
  // range of base positions (empty when no such stretch exists).
  function goodRegion(quality, minQuality, window) {
    const q = minQuality == null ? 20 : minQuality, w = Math.max(1, window || 10), n = quality.length;
    const mean = (a, b) => { let t = 0; for (let i = a; i < b; i++) t += quality[i]; return t / (b - a); };
    let from = -1, to = -1;
    for (let i = 0; i + w <= n; i++) if (quality[i] >= q && mean(i, i + w) >= q) { from = i; break; }
    if (from < 0) return { from: 0, to: 0 };
    for (let j = n - 1; j - w + 1 >= 0; j--) if (quality[j] >= q && mean(j - w + 1, j + 1) >= q) { to = j + 1; break; }
    return to > from ? { from, to } : { from: 0, to: 0 };
  }

  return { parse, goodRegion };
});
