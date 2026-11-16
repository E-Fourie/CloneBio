// @ts-check
// Records of what was run (Wave 1 spec 07, F4): for a PCR, a cloning wizard, an assembly or a digest, the inputs, the settings, the version of the
// tool and what came out, in a form that fits the sidecar's "run" record, and a way to run it again and compare.
//
// The settings never hold sequences. Inputs are named by a fingerprint (SHA-256 of the molecule, shape and letters), the settings point at them by
// position, and the outputs are fingerprints too, so a record stays small and the person's sequences stay in the person's files. To replay a record
// the caller supplies the documents that carry the same fingerprints; if one is missing the replay says which.
//
//   provenance.METHODS                          ['pcr', 'restriction', 'golden', 'overlap-assemble', 'overlap-primers', 'ends', 'digest']
//   provenance.toolFor(method) -> 'pcr' | 'cloning' | 'assembly' | 'digest'     the sidecar tool name a method is filed under
//   provenance.fingerprint(doc) -> hex          provenance.inputRef(doc, role) -> { role, name, molecule, length, circular, sha256 }
//   provenance.execute(method, docs, settings) -> { outputs: [{ name, sha256, length? }], notes }          runs the method (the same code the wizards use)
//   provenance.makeRun({ method, inputs: [{ role, doc }], settings }, env) -> { tool, params, result }       env: { version }
//   provenance.replay(run, docs, env) -> { status, message, expected, got, missing, toolChanged }
//        status: 'same' | 'different' | 'missing-input' | 'not-replayable'
//   provenance.describe(run) -> one line saying what the run was
//
// Run records are deterministic: no random numbers, no clock and no network are used by any method here, so the same inputs and settings give the
// same outputs for the same version of the tool. A run made by another version is replayed too, and `toolChanged` says so.
(/** @param {{ CloneBio?: any }} root @param {Function} factory */ function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('sha256'), load('pcr'), load('cloning'), load('assembly'), load('digest'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).provenance = api;
})(typeof self !== 'undefined' ? self : this, function (sha, pcr, C, A, digest) {
  const SCHEMA = 1;
  const METHODS = ['pcr', 'restriction', 'golden', 'overlap-assemble', 'overlap-primers', 'ends', 'digest'];
  const TOOL = { pcr: 'pcr', restriction: 'cloning', golden: 'cloning', 'overlap-primers': 'cloning', ends: 'cloning', 'overlap-assemble': 'assembly', digest: 'digest' };
  const toolFor = m => TOOL[m] || null;
  const json = v => JSON.parse(JSON.stringify(v == null ? {} : v));

  function fingerprint(doc) { return sha.sha256Hex((doc.molecule === 'protein' ? 'protein' : 'DNA') + '|' + (doc.circular ? 'c' : 'l') + '|' + String(doc.seq || '').toUpperCase()); }
  function inputRef(doc, role) { return { role: role || 'sequence', name: String(doc.name || ''), molecule: doc.molecule === 'protein' ? 'protein' : 'DNA', length: String(doc.seq || '').length, circular: !!doc.circular, sha256: fingerprint(doc) }; }
  const outDoc = d => ({ name: String(d.name || ''), sha256: fingerprint(d), length: String(d.seq || '').length });
  const textOut = (name, lines) => ({ name, sha256: sha.sha256Hex(lines.join('\n')) });
  const need = (docs, k) => { if (!docs[k]) throw new Error('Input ' + (k + 1) + ' is missing.'); return docs[k]; };

  // Every method is one call into the core code that the wizards use, so a replay cannot drift from what the wizard did.
  function execute(method, docs, s) {
    s = s || {};
    if (method === 'pcr') {
      const t = need(docs, 0), prods = pcr.pcr(t, (s.primers || []).map(p => ({ name: p.name, seq: p.seq })), { minExact: s.minExact, maxProduct: s.maxProduct, conditions: s.conditions || null });
      return { outputs: prods.map(p => outDoc(pcr.productDoc(t, p, t.name + ' product ' + p.id))), notes: [] };
    }
    if (method === 'restriction') {
      const v = s.vector, ins = (s.inserts || []).map(x => ({ doc: need(docs, x.input), enzymes: x.enzymes, pick: x.pick }));
      const spec = { vector: { doc: need(docs, v.input), enzymes: v.enzymes, pick: v.pick, name: need(docs, v.input).name } };
      if (ins.length === 1) spec.insert = ins[0]; else spec.inserts = ins.map((x, k) => Object.assign({}, x, { name: x.doc.name }));
      const r = C.restrictionClone(spec);
      return { outputs: r.products.map(p => outDoc(p.doc)), notes: r.notes || [] };
    }
    if (method === 'golden') {
      const r = C.goldenGate({ enzyme: s.enzyme, parts: (s.parts || []).map(p => ({ doc: need(docs, p.input), name: need(docs, p.input).name, pick: p.pick, enzyme: p.enzyme })) });
      return { outputs: r.products.map(p => outDoc(p.doc)), notes: [].concat(r.errors || [], r.notes || []) };
    }
    if (method === 'overlap-assemble') {
      const frags = (s.pieces || []).map(p => { const f = A.bluntFragment(need(docs, p.input), p.from, p.to, p.name); return p.flip ? A.flip(f) : f; });
      const rings = C.overlapAssemble(frags, { minOverlap: s.minOverlap });
      return { outputs: rings.map((r, i) => outDoc(A.buildDoc(r, 'Overlap assembly' + (rings.length > 1 ? ' ' + (i + 1) : '')))), notes: [] };
    }
    if (method === 'overlap-primers') {
      const pieces = (s.pieces || []).map(p => ({ doc: need(docs, p.input), from: p.from, to: p.to, flip: !!p.flip, mode: p.mode, ring: !!p.ring, name: p.name }));
      const r = C.designOverlapPrimers(pieces, { overlap: s.overlap, conditions: s.conditions || null });
      const lines = [];
      for (const p of r.pieces) if (p.fwd) lines.push(p.fwd.name + ':' + p.fwd.seq, p.rev.name + ':' + p.rev.seq);
      return { outputs: [textOut('primers', lines)], notes: r.notes || [] };
    }
    if (method === 'ends') {
      const r = C.endClone({ vector: { doc: need(docs, s.vector.input), from: s.vector.from, to: s.vector.to }, insert: { doc: need(docs, s.insert.input) }, mode: s.mode });
      return { outputs: r.products.map(p => outDoc(p.doc)), notes: r.notes || [] };
    }
    if (method === 'digest') {
      const r = digest.digest(need(docs, 0), s.enzymes || [], { partial: !!s.partial });
      return { outputs: [textOut('fragments', r.fragments.map(f => f.from + '-' + f.to + ':' + f.length))], notes: r.notes || [] };
    }
    throw new Error('Unknown method: ' + method);
  }

  function makeRun(spec, env) {
    if (!METHODS.includes(spec.method)) throw new Error('Unknown method: ' + spec.method);
    const docs = spec.inputs.map(i => i.doc);
    const got = execute(spec.method, docs, spec.settings);
    return {
      tool: toolFor(spec.method),
      params: { schema: SCHEMA, method: spec.method, app: { name: 'CloneBio', version: String((env && env.version) || 'unknown') }, deterministic: true, inputs: spec.inputs.map(i => inputRef(i.doc, i.role)), settings: json(spec.settings) },
      result: { count: got.outputs.length, outputs: got.outputs }
    };
  }

  function replay(run, docs, env) {
    const p = run && run.params;
    if (!p || p.schema !== SCHEMA || !METHODS.includes(p.method) || !Array.isArray(p.inputs) || !run.result || !Array.isArray(run.result.outputs)) {
      return { status: 'not-replayable', message: 'This record does not hold what is needed to run it again (it was made by something other than the wizards, or by a newer version).', expected: null, got: null, missing: [], toolChanged: false };
    }
    const have = new Map();
    for (const d of docs || []) have.set(fingerprint(d), d);
    const found = p.inputs.map(i => have.get(i.sha256) || null);
    const missing = p.inputs.filter((i, k) => !found[k]).map(i => i.name || i.role);
    const toolChanged = !!(env && env.version && p.app && p.app.version !== env.version);
    if (missing.length) return { status: 'missing-input', message: 'To run this again you need ' + missing.join(', ') + ' exactly as it was (same letters and shape).', expected: run.result.outputs, got: null, missing, toolChanged };
    let got;
    try { got = execute(p.method, found, p.settings); } catch (e) { return { status: 'different', message: 'Running it again failed: ' + e.message, expected: run.result.outputs, got: [], missing: [], toolChanged }; }
    const a = run.result.outputs.map(o => o.sha256).join(','), b = got.outputs.map(o => o.sha256).join(',');
    const same = a === b;
    return { status: same ? 'same' : 'different', message: same ? 'Running it again gives the same ' + (got.outputs.length === 1 ? 'result.' : got.outputs.length + ' results.') : 'Running it again gives a different result' + (toolChanged ? '. It was made by version ' + p.app.version + ' and this is ' + env.version + ', so a change in the program may explain it.' : '.'), expected: run.result.outputs, got: got.outputs, missing: [], toolChanged };
  }

  const LABEL = { pcr: 'PCR', restriction: 'Restriction cloning', golden: 'Golden Gate', 'overlap-assemble': 'Overlap assembly', 'overlap-primers': 'Overlap primers', ends: 'TA or blunt cloning', digest: 'Digest' };
  function describe(run) {
    const p = (run && run.params) || {};
    const names = (p.inputs || []).map(i => i.name).filter(Boolean);
    const n = run && run.result && run.result.count;
    return (LABEL[p.method] || (run && run.tool) || 'Run') + (names.length ? ' of ' + names.join(', ') : '') + (n != null ? ' · ' + n + (n === 1 ? ' result' : ' results') : '') + (p.app && p.app.version ? ' · CloneBio ' + p.app.version : '');
  }

  return { SCHEMA, METHODS, toolFor, fingerprint, inputRef, execute, makeRun, replay, describe };
});
