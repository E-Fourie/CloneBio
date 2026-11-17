// @ts-check
// Plain-language explanations of a digest and of a cloning construct, by fixed rules (Wave 2 slice A, A4). No model, no network, no guessing.
//
//   const E = CloneBio.explain;
//   E.explainDigest({ doc, result })   -> { sentences: [{ text, numbers: [{ value, path }], names: [] }], text }
//   E.explainConstruct({ spec, result }) -> the same, for the result of cloning.restrictionClone(spec)
//   E.resolve(ctx, path)               -> the value at a path such as 'result.fragments[0].length'
//
// Every sentence is a fixed template filled from the computed result. Each number in a sentence is written together with the path to where it
// lives in { doc, result } (or { spec, result }); the writer reads the value from that path itself and throws if it ever disagrees, and
// test/explain.test.js re-reads the finished text for numerals and checks each one against its path. A claim the result cannot support is not
// made: a sentence about overhangs is written only when the result holds the overhang. What the rules cover is listed in RULES.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).explain = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const RULES = [
    'digest: one sentence on the sequence (length, shape); one per enzyme (how many sites); the fragments with their sizes, largest first; the kind and length of overhang each enzyme leaves; a pointer to the notes; any enzyme names not known',
    'construct: the enzymes used on the vector and on the insert; the pieces each made and which were used; whether the ends allow the insert to go in one direction or both; whether the vector can close on itself; the number and length of the products'
  ];

  /** Reads a path like 'result.fragments[2].length' from ctx. */
  function resolve(/** @type {any} */ ctx, /** @type {string} */ path) {
    let cur = ctx;
    for (const part of path.match(/[^.[\]]+/g) || []) {
      if (cur == null) return undefined;
      cur = cur[part];
    }
    return cur;
  }

  /** A sentence builder: strings are text, { n: path } is a number read from the context, { name: string } is a name copied from the input. */
  function make(/** @type {any} */ ctx) {
    return function sentence(/** @type {any[]} */ parts) {
      let text = '';
      /** @type {{value:number,path:string}[]} */ const numbers = [];
      /** @type {string[]} */ const names = [];
      for (const p of parts) {
        if (typeof p === 'string') text += p;
        else if (p.n != null) {
          const v = resolve(ctx, p.n);
          if (typeof v !== 'number' || !Number.isFinite(v) || v < 0 || !Number.isInteger(v)) throw new Error('The explanation cannot use ' + p.n + ': it is not a whole number in the result.');
          numbers.push({ value: v, path: p.n }); text += String(v);
        } else { names.push(String(p.name)); text += String(p.name); }
      }
      return { text, numbers, names };
    };
  }
  const plural = (/** @type {number} */ n, /** @type {string} */ one, /** @type {string} */ many) => (n === 1 ? one : many);
  const joinList = (/** @type {any[][]} */ items) => items.reduce((acc, it, i) => acc.concat(i === 0 ? [] : [i === items.length - 1 ? ' and ' : ', '], it), /** @type {any[]} */ ([]));

  function explainDigest(ctx) {
    const { doc, result } = ctx;
    const S = make(ctx), out = [];
    const bp = (/** @type {string} */ path) => [{ n: path }, ' bp'];
    out.push(S(['"', { name: doc.name || 'The sequence' }, '" is ', { n: 'doc.seq.length' }, ' bp long and ', result.circular ? 'circular (a ring)' : 'linear', '.']));
    result.perEnzyme.forEach((/** @type {any} */ e, /** @type {number} */ i) => {
      const k = e.sites, p = 'result.perEnzyme[' + i + '].sites';
      if (k === 0) out.push(S([{ name: e.name }, ' has no site in this sequence, so it does not cut it.']));
      else out.push(S([{ name: e.name }, ' cuts at ', { n: p }, ' ', plural(k, 'site', 'sites'), '.']));
    });
    if (result.unknown.length) out.push(S(['These enzyme names are not in the list, so they were left out: ', { name: result.unknown.join(', ') }, '.']));
    const fr = result.fragments;
    if (result.cuts.length === 0) out.push(S(['Nothing cuts, so the sequence stays whole at ', { n: 'result.fragments[0].length' }, ' bp.']));
    else {
      const order = fr.map((/** @type {any} */ f, /** @type {number} */ i) => i).sort((/** @type {number} */ a, /** @type {number} */ b) => fr[b].length - fr[a].length);
      if (result.circular && result.cuts.length === 1) out.push(S(['One cut opens the ring into a single straight piece as long as the whole ring, ', ...bp('result.fragments[0].length'), '.']));
      else {
        const items = order.slice(0, 12).map((/** @type {number} */ i) => bp('result.fragments[' + i + '].length'));
        out.push(S([{ n: 'result.fragments.length' }, ' ', plural(fr.length, 'fragment', 'fragments'), result.partial ? ' are possible if some sites are left uncut' : ' result', ': ', ...joinList(items), order.length > 12 ? ' (the largest 12 are listed)' : '', '. On a gel the largest runs slowest.']));
      }
      // the overhang each enzyme leaves, read from the first fragment end that carries it
      for (const e of result.perEnzyme) {
        if (!e.sites) continue;
        let found = null;
        fr.forEach((/** @type {any} */ f, /** @type {number} */ i) => { if (!found) for (const side of ['leftEnd', 'rightEnd']) if (f[side] && (side === 'leftEnd' ? f.leftEnzyme : f.rightEnzyme) === e.name) { found = { path: 'result.fragments[' + i + '].' + side, end: f[side] }; break; } });
        const hit = /** @type {any} */ (found);
        if (!hit) continue;
        if (hit.end.nt === 0) out.push(S([{ name: e.name }, ' cuts straight through both strands, leaving blunt ends.']));
        else out.push(S([{ name: e.name }, ' leaves a ', hit.end.kind === "5'" ? "5' overhang" : "3' overhang", ' of ', { n: hit.path + '.nt' }, ' ', plural(hit.end.nt, 'base', 'bases'), ', ', { name: hit.end.bases }, '; ends with the same overhang can be joined by ligase.']));
      }
    }
    if (result.notes.length) out.push(S(['The digest also gives ', { n: 'result.notes.length' }, ' ', plural(result.notes.length, 'note', 'notes'), ' (for example about methylation); read them with the fragments.']));
    return { sentences: out, text: out.map(s => s.text).join(' ') };
  }

  function explainConstruct(ctx) {
    const { spec, result } = ctx;
    const S = make(ctx), out = [];
    const vname = spec.vector.doc.name || 'the vector', iname = (spec.insert && spec.insert.doc && spec.insert.doc.name) || 'the insert';
    out.push(S(['The vector "', { name: vname }, '" is cut with ', { name: spec.vector.enzymes.join(' and ') }, ' and the insert "', { name: iname }, '" with ', { name: spec.insert.enzymes.join(' and ') }, '.']));
    if (result.unknown && result.unknown.length) out.push(S(['These enzyme names are not in the list, so they were left out: ', { name: result.unknown.join(', ') }, '.']));
    if (result.vectorFragments && result.vectorFragments.length) {
      out.push(S(['The vector gives ', { n: 'result.vectorFragments.length' }, ' ', plural(result.vectorFragments.length, 'piece', 'pieces'), '; the piece used is ', { n: 'result.vectorFragments[' + result.vectorPick + '].top.length' }, ' bases long.']));
    } else out.push(S(['The vector gives no pieces with these enzymes.']));
    if (result.insertFragments && result.insertFragments.length) {
      out.push(S(['The insert gives ', { n: 'result.insertFragments.length' }, ' ', plural(result.insertFragments.length, 'piece', 'pieces'), '; the piece used is ', { n: 'result.insertFragments[' + result.insertPick + '].top.length' }, ' bases long.']));
    } else out.push(S(['The insert gives no pieces with these enzymes.']));
    if (!result.products.length) { out.push(S(['These two pieces cannot be joined, because their ends do not match, so no construct is made.'])); }
    else {
      out.push(S([{ n: 'result.products.length' }, ' ', plural(result.products.length, 'construct is', 'constructs are'), ' possible: ', ...joinList(result.products.map((/** @type {any} */ p, /** @type {number} */ i) => [{ n: 'result.products[' + i + '].seq.length' }, ' bp (insert ', p.orientation === 'reverse' ? 'reversed' : 'forward', ')'])), '.']));
      out.push(S([result.directional ? 'Only one direction of the insert fits the ends of the vector, so it goes in one way.' : result.products.length > 1 ? 'The insert can go in either direction, so expect both products.' : 'Only one direction of the insert fits.']));
      if (result.selfLigation) out.push(S(['The vector\'s own two ends match, so it can close up again without the insert; treating it with phosphatase before ligation reduces this.']));
    }
    return { sentences: out, text: out.map(s => s.text).join(' ') };
  }

  return { explainDigest, explainConstruct, resolve, RULES };
});
