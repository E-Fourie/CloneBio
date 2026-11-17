// @ts-check
// The scripting object: one stable, read-mostly set of functions over the same core modules the window and the command line use (Wave 2 slice C, A1).
//
//   const clonebio = CloneBio.scripting.create({ version });       from Node: require('clonebio').api  (bin/clonebio.js exports it as `api`)
//   clonebio.version, clonebio.apiVersion
//   clonebio.parse.sequence(name, textOrBytes) / .gtf / .bed / .vcf / .fastq
//   clonebio.dna.reverseComplement / .translate / .gcFraction
//   clonebio.digest.run(doc, enzymeNames, opts)       clonebio.thermo.tm(sequence, conditions)
//   clonebio.stats.*   clonebio.plate.*   clonebio.curves.*   clonebio.image.*   clonebio.reads.*   clonebio.inventory.*
//   clonebio.describe() -> { apiVersion, namespaces: { name: { fn: declaredLength } } }       the surface, as a snapshot test reads it
//
// Read-mostly means: every function returns new values and changes nothing it was given, and none of them touches a file, the clock or the network. Functions take
// text, bytes and documents, not paths (reading a file is the caller's job). Every error is an Error with a `code` (never a bare TypeError from inside); the
// documented surface is in docs/SCRIPTING.md and is checked by test/scripting.test.js against test/scripting-surface.snapshot.json. API version 1: a name or a
// declared length changes only with a new apiVersion.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(['formats', 'dna', 'digest', 'thermo', 'readers', 'cellstats', 'repstats', 'plate', 'assays', 'curves', 'imagecal', 'fastqreport', 'inventory'].reduce((/** @type {any} */ m, n) => { m[n] = load(n); return m; }, {}));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).scripting = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ M) {
  'use strict';
  /** @type {any} */
  const S = {};
  S.API_VERSION = 1;

  /** make a function that turns any failure into an Error with a code, and keeps a declared length for the snapshot */
  function wrap(/** @type {string} */ name, /** @type {Function} */ fn, /** @type {number} */ arity) {
    const w = function (/** @type {any[]} */ ...args) {
      try { return fn(...args); }
      catch (e) {
        const er = /** @type {any} */ (e);
        if (er && er.code) throw er;
        if (er instanceof TypeError) throw Object.assign(new Error(name + ': an argument is not the kind of value this function takes (' + er.message + ').'), { code: 'BAD_ARGUMENT' });
        throw Object.assign(new Error(name + ': ' + (er && er.message || er)), { code: 'ERROR' });
      }
    };
    Object.defineProperty(w, 'length', { value: arity });
    Object.defineProperty(w, 'name', { value: name });
    return Object.freeze(w);
  }
  const bytesOf = (/** @type {any} */ x) => (typeof x === 'string' ? new TextEncoder().encode(x) : x instanceof Uint8Array ? x : new Uint8Array(x));
  const notDoc = (/** @type {any} */ d) => { if (!d || typeof d.seq !== 'string') throw Object.assign(new Error('A document is expected (what parse.sequence returns in docs).'), { code: 'NOT_A_DOCUMENT' }); };

  /** the table of namespaces: [function name, implementation, declared length] */
  function table(/** @type {any} */ io) {
    const t = /** @type {any} */ ({});
    t.parse = {
      sequence: [(/** @type {string} */ name, /** @type {any} */ data) => { const r = M.formats.parse(String(name), bytesOf(data)); return { format: r.format, docs: r.docs }; }, 2],
      gtf: [(/** @type {any} */ text, /** @type {any} */ o) => M.readers.parseGtf(text, o), 2],
      bed: [(/** @type {any} */ text, /** @type {any} */ o) => M.readers.parseBed(text, o), 2],
      vcf: [(/** @type {any} */ text, /** @type {any} */ o) => M.readers.parseVcf(text, o), 2],
      fastq: [(/** @type {any} */ text, /** @type {any} */ o) => M.readers.parseFastq(text, o), 2]
    };
    t.dna = {
      reverseComplement: [(/** @type {string} */ seq) => M.dna.reverseComplement(String(seq)), 1],
      translate: [(/** @type {string} */ seq, /** @type {number} */ frame) => M.dna.translate(String(seq), frame === undefined ? 0 : frame), 2],
      gcFraction: [(/** @type {string} */ seq) => M.dna.gcFraction(String(seq)), 1]
    };
    t.digest = { run: [(/** @type {any} */ doc, /** @type {string[]} */ names, /** @type {any} */ o) => { notDoc(doc); if (!Array.isArray(names)) throw Object.assign(new Error('Enzyme names are a list of strings.'), { code: 'BAD_ARGUMENT' }); return M.digest.digest(doc, names, o); }, 3] };
    t.thermo = { tm: [(/** @type {string} */ seq, /** @type {any} */ cond) => M.thermo.tm(String(seq), cond || {}), 2] };
    t.stats = {
      summarise: [(/** @type {any} */ values, /** @type {any} */ o) => M.repstats.summarise(values, o), 2],
      replicates: [(/** @type {any} */ groups, /** @type {any} */ o) => M.repstats.replicates(groups, o), 2],
      compare: [(/** @type {any} */ a, /** @type {any} */ b) => M.repstats.compare(a, b), 2],
      tQuantile: [(/** @type {number} */ p, /** @type {number} */ df) => M.repstats.tQuantile(p, df), 2],
      poissonInterval: [(/** @type {number} */ k, /** @type {number} */ level) => M.cellstats.poissonInterval(k, level), 2],
      wilson: [(/** @type {number} */ k, /** @type {number} */ n, /** @type {number} */ level) => M.cellstats.wilson(k, n, level), 3],
      concentration: [(/** @type {any} */ input) => M.cellstats.concentration(input), 1],
      viability: [(/** @type {any} */ input) => M.cellstats.viability(input), 1],
      cfu: [(/** @type {any} */ input) => M.cellstats.cfu(input), 1],
      sizeDistribution: [(/** @type {number[]} */ d, /** @type {any} */ o) => M.cellstats.sizeDistribution(d, o), 2]
    };
    t.plate = {
      parsePlateText: [(/** @type {string} */ text, /** @type {any} */ o) => M.plate.parsePlateText(text, o), 2],
      parseQpcrText: [(/** @type {string} */ text, /** @type {any} */ o) => M.plate.parseQpcrText(text, o), 2],
      qpcrGroups: [(/** @type {any[]} */ rows) => M.plate.qpcrGroups(rows), 1],
      wells: [(/** @type {number} */ fmt) => M.plate.wells(fmt), 1],
      range: [(/** @type {string} */ spec, /** @type {number} */ fmt) => M.plate.range(spec, fmt), 2],
      templates: [() => M.assays.list(), 0]
    };
    t.curves = {
      fit: [(/** @type {string} */ model, /** @type {any[]} */ pts) => M.curves.fit(model, pts), 2],
      predict: [(/** @type {any} */ fit, /** @type {number} */ x) => M.curves.predict(fit, x), 2],
      inverse: [(/** @type {any} */ fit, /** @type {number} */ y) => M.curves.inverse(fit, y), 2],
      quantify: [(/** @type {any} */ o) => M.curves.quantify(o), 1]
    };
    t.image = {
      readCalibration: [(/** @type {any} */ bytes) => M.imagecal.readCalibration(bytes), 1],
      fromKnownLength: [(/** @type {number} */ px, /** @type {number} */ len, /** @type {string} */ unit) => M.imagecal.fromKnownLength(px, len, unit), 3],
      scaleBar: [(/** @type {number} */ umPerPixel, /** @type {number} */ maxWidthPx) => M.imagecal.scaleBar(umPerPixel, maxWidthPx), 2]
    };
    t.reads = {
      summarise: [(/** @type {any} */ text, /** @type {any} */ o) => M.fastqreport.summarise(text, o), 2],
      barcodeReport: [(/** @type {any} */ text, /** @type {any[]} */ barcodes, /** @type {any} */ o) => M.fastqreport.barcodeReport(text, barcodes, o), 3],
      parseBarcodes: [(/** @type {string} */ text) => M.fastqreport.parseBarcodes(text), 1]
    };
    t.inventory = {
      entry: [(/** @type {any} */ doc, /** @type {any} */ meta) => M.inventory.entry(doc, meta), 2],
      filter: [(/** @type {any[]} */ entries, /** @type {any} */ q) => M.inventory.filter(entries, q), 2],
      toCsv: [(/** @type {any[]} */ entries) => M.inventory.toCsv(entries), 1]
    };
    void io;
    return t;
  }

  /** @param {{ version?: string }} [io] @returns {any} */
  S.create = function (io) {
    const t = table(io), out = /** @type {any} */ ({ version: String((io && io.version) || 'unknown'), apiVersion: S.API_VERSION });
    for (const ns of Object.keys(t)) {
      const group = /** @type {any} */ ({});
      for (const fn of Object.keys(t[ns])) group[fn] = wrap(ns + '.' + fn, t[ns][fn][0], t[ns][fn][1]);
      out[ns] = Object.freeze(group);
    }
    out.describe = wrap('describe', () => {
      const namespaces = /** @type {any} */ ({});
      for (const ns of Object.keys(t)) { namespaces[ns] = {}; for (const fn of Object.keys(t[ns])) namespaces[ns][fn] = t[ns][fn][1]; }
      return { apiVersion: S.API_VERSION, namespaces };
    }, 0);
    return Object.freeze(out);
  };
  return S;
});
