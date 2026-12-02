// @ts-check
// Recombinase-type cloning planners (Wave 3 slice D, C10): Cre-lox and FLP-FRT (the products are written out), Gateway-style att recombination (a plan of
// which sites react and what each product holds, never the att site sequences that recombination forms) and topoisomerase-type ends (TA, blunt, directional).
//
//   const R = CloneBio.recombinase;
//   R.SITES, R.siteStatus(id)             the recognition sequences with `verified` and the source (data/recombinase-data.js)
//   R.findSites(seq, siteId, { circular }) -> [{ site, from, to, strand, text, wraps }]   strand +1 when the site reads as defined on the top strand
//   R.recombinePlan(seq, { system: 'cre' | 'flp', circular }) -> { sites, events: [{ type: 'excision' | 'inversion', a, b, products: [{ name, seq, circular }] }], notes }
//   R.integrate(target, donor, { system })  target { seq, circular }, donor { seq } a circle with one site each -> { products, notes }
//   R.exchange(target, donor, { system })   a cassette between two sites of each swapped (the two sites of a molecule must differ in a real exchange) -> { products, notes }
//   R.gatewayPlan({ reaction: 'BP' | 'LR', a, b })   a, b: { name, seq, circular, sites: [{ name: 'attL1', from, to }] } -> { ok, errors, products: [{ name, layout, parts }], notes }
//   R.attbPrimers({ fwd, rev, sites: [1, 2] })   gene-specific primers with attB tails -> { fwd, rev, notes }
//   R.topoPlan({ kind: 'ta' | 'blunt' | 'directional', seq, fwd, rev, polymerase }) -> { ok, steps, warnings, insertForward, insertReverse, primers }
//
// //   R.sitesFromFeatures(doc)  att, lox and FRT sites read from the feature annotations of a document { seq, circular, features: [{ name, from, to, strand }] } -> { att: [{ name, from, to, strand, matches }], lox: [...], frt: [...], skipped: [...] }
//   R.gatewayMolecule(doc)    the same document as a gatewayPlan molecule { name, seq, circular, sites } (att sites taken from its features)
//
// Sources: Cre and loxP: Hoess et al. 1982; Flp and FRT: Senecoff et al. 1985; Gateway: Hartley et al. 2000; topoisomerase cloning: Shuman 1991 (see data file for what was read and when).
// What recombination does, from the general mechanism: two sites in the same direction on one molecule excise what lies between them (a circle with one
// site is made, one site stays behind); two sites in opposite directions invert what lies between them; a circle with one site joins a molecule with one
// site into a single molecule that holds a site at each end of the joined circle (cointegrate). Crossover happens inside the spacer, and in each planner both
// sites carry the same spacer, so a site in a product has the same text as the site it came from. Sites with different spacers do not recombine.
// Gateway-style sites react only with the same number (1 with 1, 2 with 2). The sequence formed at an att junction is NOT written: the planner gives the
// insert and the backbone, each as it is in the molecule given, and says where the sites are, since the full att sequences are not stated here.
// Everything is deterministic. A site that spans the origin of a circular sequence is reported and not used: rotate the sequence first.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const data = (typeof module === 'object' && module.exports) ? require('../data/recombinase-data.js') : root.CloneBioData.recombinase;
  const api = factory(load('dna'), data);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).recombinase = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ dna, /** @type {any} */ data) {
  'use strict';
  /** @type {any} */
  const R = {};
  const rc = (/** @type {string} */ s) => dna.reverseComplement(s);
  R.SITES = data.sites;
  R.TOPO = data.topo;
  R.siteStatus = function (/** @type {string} */ id) { const s = data.sites.find((/** @type {any} */ x) => x.id === id); return s ? { id, verified: s.verified, source: s.source, checkedAgainst: s.checkedAgainst, dateChecked: s.dateChecked, label: s.verified ? 'checked against ' + s.checkedAgainst + ' on ' + s.dateChecked : 'not checked against a source' } : null; };
  /** problems in a data table: a site marked verified needs a source, what it was compared with and a date (the test uses this on a tampered copy too) */
  R.checkData = function (/** @type {any} */ d) {
    const problems = [];
    const need = (/** @type {string} */ what, /** @type {any} */ e) => { if (e.verified === true && !(e.source && e.checkedAgainst && /^\d{4}-\d{2}-\d{2}$/.test(String(e.dateChecked || '')))) problems.push(what + ' is marked verified without a source, what it was checked against and a date'); if (e.verified !== true && e.verified !== false) problems.push(what + ' does not say whether it is verified'); };
    for (const s of d.sites) need(s.id, s);
    for (const k of Object.keys(d.topo)) need(k, d.topo[k]);
    return problems;
  };
  const siteDef = (/** @type {string} */ id) => { const s = data.sites.find((/** @type {any} */ x) => x.id === id); if (!s) throw new Error('Unknown site ' + id); return s; };

  /** @returns {any[]} */
  R.findSites = function (/** @type {string} */ seq, /** @type {string} */ siteId, /** @type {any} */ opts) {
    const def = siteDef(siteId), s = String(seq).toUpperCase(), n = s.length, L = def.seq.length, circ = !!(opts && opts.circular), out = [];
    const text = circ ? s + s.slice(0, L - 1) : s, fwd = def.seq, rev = rc(def.seq), palin = fwd === rev;
    for (let i = 0; i + L <= text.length && i < n; i++) {
      const w = text.slice(i, i + L), wraps = i + L > n;
      if (w === fwd) out.push({ site: siteId, from: i, to: (i + L) % n || n, strand: 1, text: w, wraps });
      else if (!palin && w === rev) out.push({ site: siteId, from: i, to: (i + L) % n || n, strand: -1, text: w, wraps });
    }
    return out;
  };

  const SYSTEMS = { cre: 'loxP', flp: 'FRT' };
  const SYSTEM_NAME = { cre: 'Cre', flp: 'Flp' };
  const siteIdOf = (/** @type {string} */ system) => { const id = SYSTEMS[/** @type {'cre'|'flp'} */ (system)]; if (!id) throw new Error('The system is cre or flp.'); return id; };
  const unverifiedNote = (/** @type {string} */ id) => { const s = data.sites.find((/** @type {any} */ x) => x.id === id); return s.verified ? null : id + ' has not been checked: its sequence was written from memory and not compared with its source.'; };

  /** @returns {any} */
  R.recombinePlan = function (/** @type {string} */ seq, /** @type {any} */ opts) {
    const system = (opts && opts.system) || 'cre', id = siteIdOf(system), circ = !!(opts && opts.circular), s = String(seq).toUpperCase();
    const all = R.findSites(s, id, { circular: circ }), notes = [], sites = all.filter((/** @type {any} */ x) => !x.wraps);
    const uv = unverifiedNote(id); if (uv) notes.push(uv);
    if (all.length !== sites.length) notes.push((all.length - sites.length) + ' ' + id + ' site(s) span the origin and are not used: rotate the sequence so that no site crosses the start.');
    const events = [];
    for (let i = 0; i < sites.length; i++) for (let j = i + 1; j < sites.length; j++) {
      const a = sites[i], b = sites[j], site = s.slice(a.from, a.to);
      if (a.strand === b.strand) {
        const between = s.slice(a.to, b.from) + site;
        const kept = circ ? s.slice(b.to) + s.slice(0, a.from) + site : s.slice(0, a.from) + site + s.slice(b.to);
        events.push({ type: 'excision', a: i, b: j, products: [
          { name: 'excised circle', seq: between, circular: true, note: 'what lay between the two sites, closed on one ' + id + ' site' },
          { name: circ ? 'remaining circle' : 'remaining molecule', seq: kept, circular: circ, note: 'one ' + id + ' site is left where the two were' }] });
      } else {
        const inverted = s.slice(0, a.from) + s.slice(a.from, a.to) + rc(s.slice(a.to, b.from)) + s.slice(b.from, b.to) + s.slice(b.to);
        events.push({ type: 'inversion', a: i, b: j, products: [{ name: 'inverted', seq: inverted, circular: circ, note: 'the stretch between the two sites is reversed (and complemented); both sites stay' }] });
        if (circ) notes.push('On a circle with two opposite sites the stretch between them and the stretch outside are both inverted by the same event; the product shown inverts the one between.');
      }
    }
    if (!sites.length) notes.push('No ' + id + ' site was found on either strand.');
    else if (sites.length === 1) notes.push('One ' + id + ' site: ' + SYSTEM_NAME[/** @type {'cre'|'flp'} */ (system)] + ' alone does nothing to it; with a second molecule that has a site, use integrate.');
    if (sites.length > 2) notes.push(sites.length + ' sites give ' + events.length + ' possible events; the enzyme can do any of them and the ones between closer sites are usually favoured (a general observation, not a rule).');
    notes.push('Excision and inversion are reversible in the cell: the reaction can run back, so a mixture is expected unless the sites differ.');
    return { system, site: id, sites, events, notes };
  };

  /** @returns {any} */
  R.integrate = function (/** @type {any} */ target, /** @type {any} */ donor, /** @type {any} */ opts) {
    const system = (opts && opts.system) || 'cre', id = siteIdOf(system), notes = [];
    const t = R.findSites(target.seq, id, { circular: !!target.circular }).filter((/** @type {any} */ x) => !x.wraps), d = R.findSites(donor.seq, id, { circular: true }).filter((/** @type {any} */ x) => !x.wraps);
    if (t.length !== 1 || d.length !== 1) return { error: 'Integration needs exactly one ' + id + ' site in the target (found ' + t.length + ') and exactly one in the donor circle (found ' + d.length + ').' };
    const ts = String(target.seq).toUpperCase(), ds = String(donor.seq).toUpperCase(), a = t[0], c = d[0], site = ts.slice(a.from, a.to);
    let body = ds.slice(c.to) + ds.slice(0, c.from);
    const same = a.strand === c.strand; if (!same) body = rc(body);
    const seq = target.circular ? site + body + site + ts.slice(a.to) + ts.slice(0, a.from) : ts.slice(0, a.from) + site + body + site + ts.slice(a.to);
    const uv = unverifiedNote(id); if (uv) notes.push(uv);
    notes.push(same ? 'The two sites point the same way, so the donor enters in the direction it is written.' : 'The sites point opposite ways, so the donor enters reversed (reverse complement).');
    notes.push('The product has a site at each end of the inserted circle, so the same enzyme can take it out again; integration is the unfavoured direction unless the sites are changed or the enzyme is removed.');
    return { products: [{ name: 'cointegrate', seq, circular: !!target.circular }], notes };
  };

  /** @returns {any} */
  R.exchange = function (/** @type {any} */ target, /** @type {any} */ donor, /** @type {any} */ opts) {
    const system = (opts && opts.system) || 'cre', id = siteIdOf(system), notes = [];
    const t = R.findSites(target.seq, id, { circular: !!target.circular }).filter((/** @type {any} */ x) => !x.wraps), d = R.findSites(donor.seq, id, { circular: !!donor.circular }).filter((/** @type {any} */ x) => !x.wraps);
    if (t.length !== 2 || d.length !== 2) return { error: 'An exchange needs exactly two ' + id + ' sites in each molecule (target ' + t.length + ', donor ' + d.length + ').' };
    if (t[0].strand !== t[1].strand || d[0].strand !== d[1].strand) return { error: 'The two sites of a molecule must point the same way for an exchange; opposite sites would invert the cassette instead.' };
    const ts = String(target.seq).toUpperCase(), ds = String(donor.seq).toUpperCase();
    let mid = ds.slice(d[0].to, d[1].from); if (t[0].strand !== d[0].strand) mid = rc(mid);
    const s1 = ts.slice(t[0].from, t[0].to), s2 = ts.slice(t[1].from, t[1].to);
    const seq = ts.slice(0, t[0].from) + s1 + mid + s2 + ts.slice(t[1].to);
    let mid2 = ts.slice(t[0].to, t[1].from); if (t[0].strand !== d[0].strand) mid2 = rc(mid2);
    const e1 = ds.slice(d[0].from, d[0].to), e2 = ds.slice(d[1].from, d[1].to), seq2 = ds.slice(0, d[0].from) + e1 + mid2 + e2 + ds.slice(d[1].to);
    notes.push('Both molecules carry the same site twice, so an exchange competes with excision of each cassette. In practice the two sites of a molecule are made different (variants with a different spacer, which do not react with each other); this planner assumes that has been done and does not check it.');
    const uv = unverifiedNote(id); if (uv) notes.push(uv);
    return { products: [{ name: 'target with the donor cassette', seq, circular: !!target.circular }, { name: 'donor with the target cassette', seq: seq2, circular: !!donor.circular }], notes };
  };

  /* ---- Gateway-style ---- */
  const attInfo = (/** @type {string} */ name) => { const m = /^att([BPLR])(\d+)$/.exec(name); return m ? { cls: m[1], number: Number(m[2]) } : null; };
  /** @returns {any} */
  R.gatewayPlan = function (/** @type {any} */ o) {
    const errors = [], notes = [], rx = data.gateway.reactions[o && o.reaction];
    if (!rx) return { ok: false, errors: ['The reaction is BP or LR.'], products: [], notes };
    const classesOf = (/** @type {any} */ m) => [...new Set((m.sites || []).map((/** @type {any} */ x) => (attInfo(x.name) || { cls: '?' }).cls))];
    const need = { BP: ['B', 'P'], LR: ['L', 'R'] }[/** @type {'BP'|'LR'} */ (o.reaction)];
    const ac = classesOf(o.a), bc = classesOf(o.b);
    let a = o.a, b = o.b;
    if (ac.length === 1 && ac[0] === need[1] && bc.length === 1 && bc[0] === need[0]) { a = o.b; b = o.a; }
    else if (!(classesOf(a).length === 1 && classesOf(a)[0] === need[0] && classesOf(b).length === 1 && classesOf(b)[0] === need[1])) errors.push('A ' + o.reaction + ' reaction needs one molecule with only att' + need[0] + ' sites and one with only att' + need[1] + ' sites.');
    for (const m of [a, b]) for (const x of m.sites || []) if (!attInfo(x.name)) errors.push('"' + x.name + '" is not an att site name (attB1, attP2, attL1, attR2 ...).');
    if (errors.length) return { ok: false, errors, products: [], notes };
    const num = (/** @type {any} */ m) => (m.sites || []).map((/** @type {any} */ x) => /** @type {any} */ (attInfo(x.name)).number);
    const na = num(a), nb = num(b);
    if (na.length !== 2 || nb.length !== 2) errors.push('Each molecule needs two sites (found ' + na.length + ' and ' + nb.length + '); one-site reactions are not planned here.');
    else {
      if (new Set(na).size !== 2 || new Set(nb).size !== 2) errors.push('The two sites on a molecule must have different numbers (1 and 2), or the insert cannot be kept in one direction.');
      if (!(na.every((/** @type {number} */ n) => nb.includes(n)))) errors.push('Sites react only with the same number: ' + a.name + ' has ' + na.join(' and ') + ' but ' + b.name + ' has ' + nb.join(' and ') + '.');
    }
    if (errors.length) return { ok: false, errors, products: [], notes };
    const sa = a.sites.slice().sort((/** @type {any} */ p, /** @type {any} */ q) => p.from - q.from), sb = b.sites.slice().sort((/** @type {any} */ p, /** @type {any} */ q) => p.from - q.from);
    const seqA = String(a.seq || '').toUpperCase(), seqB = String(b.seq || '').toUpperCase();
    const insert = seqA.slice(sa[0].to, sa[1].from), insertName = a.name + ' between ' + sa[0].name + ' and ' + sa[1].name;
    const numOf = (/** @type {any} */ x) => /** @type {any} */ (attInfo(x.name)).number, flipped = numOf(sa[0]) !== numOf(sb[0]);
    const made = rx.makes, products = [];
    const lay = (/** @type {string} */ cls, /** @type {any[]} */ ss) => ss.map(x => cls + /** @type {any} */ (attInfo(x.name)).number);
    // the product that carries the insert goes into the backbone of molecule b (BP: the donor vector; LR: the destination vector)
    const keep = seqB.slice(0, sb[0].from), keepEnd = seqB.slice(sb[1].to), dropped = seqB.slice(sb[0].to, sb[1].from);
    const ins = flipped ? dna.reverseComplement(insert) : insert;
    products.push({
      name: (o.reaction === 'BP' ? 'entry clone' : 'expression clone'), layout: ['backbone of ' + b.name, made[0] + numOf(sb[0]), 'insert (' + insertName + (flipped ? ', reversed' : '') + ')', made[0] + numOf(sb[1]), 'backbone'].join(' | '),
      parts: { backbone: { molecule: b.name, before: keep, after: keepEnd, circular: !!b.circular }, insert: { molecule: a.name, seq: ins, reversed: flipped, label: insertName }, sites: lay(made[0], sb) },
      sequence: null, note: 'The sequence at the two ' + made[0] + ' junctions is formed by the reaction and is not written here; the backbone and the insert are exactly as given.'
    });
    products.push({ name: 'by-product', layout: 'backbone of ' + a.name + ' | ' + lay(made[1], sa).join(' | '), parts: { removed: { molecule: b.name, seq: dropped, label: 'the stretch of ' + b.name + ' between its sites (for example a counter-selection gene)' } }, sequence: null, note: 'Carries what lay between the sites of ' + b.name + '; it is lost when the right selection is used.' });
    if (flipped) notes.push('The site numbers pair in the opposite order along the two molecules, so the insert enters reversed relative to how it is written.');
    notes.push(data.gateway.note, rx.note + '.', 'Site sequences: attB1 and attB2 are in the data file with their source; attP, attL and attR are not stated anywhere in CloneBio (the copies read differed), so no product sequence that contains one is written.');
    return { ok: true, errors: [], reaction: o.reaction, products, notes };
  };

  /** @returns {any} */
  R.attbPrimers = function (/** @type {any} */ o) {
    const f = String(o.fwd || '').toUpperCase().replace(/[^ACGT]/g, ''), r = String(o.rev || '').toUpperCase().replace(/[^ACGT]/g, ''), notes = [];
    const nums = (o && o.sites) || [1, 2], b1 = siteDef('attB' + nums[0]), b2 = siteDef('attB' + nums[1]);
    if (!f || !r) return { error: 'Give the gene-specific forward and reverse primer sequences.' };
    for (const b of [b1, b2]) notes.push(b.verified ? b.id + ' was compared with ' + b.source + ' and the supplier primer table on ' + b.dateChecked + '.' : b.id + ' has not been checked against its source.');
    notes.push('The reading frame across an attB junction is not worked out here: count the bases between the site and the start codon and check the frame yourself.');
    const junction = (/** @type {string} */ s) => s.length % 3;
    return { fwd: b1.seq + f, rev: b2.seq + r, fwdTail: b1.seq, revTail: b2.seq, junction: { fwdTailLengthMod3: junction(b1.seq), revTailLengthMod3: junction(b2.seq) }, notes };
  };

  /* ---- topoisomerase-type ends ---- */
  /** @returns {any} */
  R.topoPlan = function (/** @type {any} */ o) {
    const kind = o && o.kind, steps = [], warnings = [], seq = String(o.seq || '').toUpperCase().replace(/[^ACGT]/g, '');
    if (!['ta', 'blunt', 'directional'].includes(kind)) return { ok: false, error: 'The kind is ta, blunt or directional.' };
    if (!seq) return { ok: false, error: 'Give the insert (PCR product) sequence.' };
    const pol = o.polymerase === 'proofreading' ? 'proofreading' : 'taq';
    const fwd = String(o.fwd || '').toUpperCase().replace(/[^ACGT]/g, ''), rev = String(o.rev || '').toUpperCase().replace(/[^ACGT]/g, '');
    const ov = data.topo.directionalOverhang;
    const primers = { fwd, rev };
    if (kind === 'ta') {
      if (pol === 'proofreading') warnings.push('A proofreading polymerase leaves blunt ends, which a TA vector cannot take. Add a single A to the 3′ ends first (a short incubation with a non-proofreading polymerase and dATP), or use a blunt vector.');
      else steps.push('A non-proofreading polymerase usually leaves a single A at each 3′ end, which pairs with the T overhang of a TA vector. Use the product soon after the reaction: the A is lost with time and with some purification steps.');
      steps.push('The product can enter in either direction. Screen the clones by PCR with one vector primer and one insert primer, or by a digest, to find the direction you want.');
    } else if (kind === 'blunt') {
      if (pol === 'taq') warnings.push('A non-proofreading polymerase adds a 3′ A to many ends; a blunt vector wants blunt ends. Use a proofreading polymerase or trim the A.');
      else steps.push('A proofreading polymerase leaves blunt ends, which is what a blunt vector takes.');
      steps.push('Blunt ends enter in either direction; screen for direction as above. Primers need no 5′ phosphate for a topoisomerase vector.');
    } else {
      if (pol === 'taq') warnings.push('Directional cloning wants blunt ends: use a proofreading polymerase.');
      if (!fwd) warnings.push('No forward primer was given, so the CACC overhang cannot be checked.');
      else if (fwd.startsWith(ov.seq)) steps.push('The forward primer already starts with ' + ov.seq + '.');
      else { primers.fwd = ov.seq + fwd; steps.push('Add ' + ov.seq + ' to the 5′ end of the forward primer: ' + primers.fwd + '. ' + ov.id + ' pairs with the vector overhang ' + ov.pairsWith + '.'); }
      if (rev && rev.startsWith(ov.seq)) warnings.push('The reverse primer starts with ' + ov.seq + ' too, which would let the insert enter backwards.');
      if (seq.slice(-ov.seq.length) === ov.seq || rc(seq).slice(-ov.seq.length) === ov.seq) warnings.push('The insert ends in ' + ov.seq + ' at its 3′ end, which can also pair with the vector overhang and let it enter backwards.');
      steps.push(ov.verified ? 'The overhang ' + ov.seq + ' is the one in the supplier manual (checked ' + ov.dateChecked + '); confirm it against the documentation of the vector you use.' : 'The overhang ' + ov.seq + ' has not been checked against a source; confirm it against the vector\'s own documentation.');
    }
    return { ok: true, kind, polymerase: pol, steps, warnings, insertForward: (kind === 'directional' && !seq.startsWith(ov.seq) ? ov.seq + seq : seq), insertReverse: rc(seq), primers, sites: { topoisomerase: data.topo.topoisomeraseSite.seq + (data.topo.topoisomeraseSite.verified ? '' : ' (not checked against a source)') } };
  };
  /* ---- sites taken from feature annotations ---- */
  const FEATURE_RULES = [
    { key: 'att', rx: /^att([BPLR])(\d+)$/i, canon: (/** @type {RegExpExecArray} */ m) => 'att' + m[1].toUpperCase() + m[2], dataId: (/** @type {string} */ n) => (data.sites.some((/** @type {any} */ x) => x.id === n) ? n : null) },
    { key: 'lox', rx: /^lox\s*-?p$/i, canon: () => 'loxP', dataId: () => 'loxP' },
    { key: 'frt', rx: /^frt$/i, canon: () => 'FRT', dataId: () => 'FRT' }
  ];
  /**
   * att, lox and FRT sites named in the feature annotations of a document. The name (or label) must be the site name on its own
   * (attB1, attL2, loxP, FRT; any case); a feature with a longer name is not read as a site. A site that has a sequence in the data file
   * is compared with the bases under the feature (`matches` true or false, either strand); a feature that disagrees is still returned so the
   * person sees it, and gets a note. A site without a stored sequence (attP, attL, attR) has `matches: null`.
   * @returns {{ att: any[], lox: any[], frt: any[], skipped: string[], notes: string[] }}
   */
  R.sitesFromFeatures = function (/** @type {any} */ doc) {
    const out = { att: [], lox: [], frt: [], skipped: [], notes: [] }, seq = String((doc && doc.seq) || '').toUpperCase(), n = seq.length;
    for (const f of (doc && doc.features) || []) {
      const label = String(f.name || f.label || '').trim();
      for (const rule of FEATURE_RULES) {
        const m = rule.rx.exec(label); if (!m) continue;
        const name = rule.canon(m), from = f.from, to = f.to;
        if (!(Number.isInteger(from) && Number.isInteger(to)) || from < 0 || to > n || from >= to) { out.skipped.push(label + ': its location is not a plain range inside the sequence'); break; }
        const id = rule.dataId(name), def = id && data.sites.find((/** @type {any} */ x) => x.id === id);
        let matches = null, strand = f.strand === -1 ? -1 : 1;
        if (def) {
          const text = seq.slice(from, to); matches = text === def.seq || text === rc(def.seq);
          if (matches) strand = text === def.seq ? 1 : -1;
          else out.notes.push(label + ' (' + (from + 1) + '..' + to + ') does not read as ' + def.id + ' on either strand: the bases under it differ from the stored sequence.');
        }
        out[/** @type {'att'|'lox'|'frt'} */ (rule.key)].push({ name, from, to, strand, matches });
        break;
      }
    }
    for (const k of /** @type {const} */ (['att', 'lox', 'frt'])) out[k].sort((/** @type {any} */ a, /** @type {any} */ b) => a.from - b.from);
    return out;
  };
  /** a document as a gatewayPlan molecule: its att sites come from its feature annotations @returns {any} */
  R.gatewayMolecule = function (/** @type {any} */ doc) {
    const f = R.sitesFromFeatures(doc);
    return { name: String((doc && doc.name) || 'molecule'), seq: String((doc && doc.seq) || ''), circular: !!(doc && doc.circular), sites: f.att.map((/** @type {any} */ x) => ({ name: x.name, from: x.from, to: x.to })), notes: f.notes, skipped: f.skipped };
  };
  return R;
});
