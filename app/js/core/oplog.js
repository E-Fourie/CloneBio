// Operation log: every change to a document is an operation record, and undo, redo and "go back to step N" are worked out from the
// log (Wave 1 spec 01). A record holds the change in both directions, so a document can be rebuilt from the file as it was opened plus
// the records, and any step can be walked back without keeping a second copy of the document.
//
//   makePatch(before, after) -> patch          what changed: { seq: null | { at, del, ins }, set: { key: [old, new] } }
//   applyPatch(doc, patch, backwards) -> doc   a new document; throws when the patch does not fit the document it is applied to
//   invert(patch) -> patch
//   deepEqual(a, b)
//   restore(current, saved, selection, limit, clock) -> history     a history from saved records { ops, at } and the document as it is NOW
//       (the document at position `at`): the starting point is found by walking the records backwards, and every record is checked to fit
//       in both directions; throws 'The saved history does not fit this document.' when it does not, so a file changed in another program
//       never gets a history that belongs to something else.
//   replay(base, events, opts) -> state        the whole log folded into { doc, at, line, archive }; the reference every other path must match
//   createHistory(doc, selection, limit, clock) -> history
//       commit(next, sel, before, label) undo() redo() goto(i) canUndo() canRedo() current() list() archive()   (as the older list of states)
//       events()            the log: { t: 'op', op } | { t: 'undo' } | { t: 'redo' } | { t: 'goto', at } | { t: 'compact' }, copied
//       ops()               the operation records on the line that can still be walked, oldest first
//       dropCache()         forget the documents held for speed; they are rebuilt from the log when asked for
//       snapshot()          { ops, at }: the records on the line that can be walked and how many are in force; what is saved to disk
//       load(ops, at)       puts saved records into an empty history (one that has had no edit); see restore()
//       verify()            rebuilds every step from the log and compares it with what is held; returns [] or the problems
//
// An operation record: { id, kind, label, at (ms), selBefore, selAfter, patch }. `kind` says what sort of edit it was ('sequence',
// 'annotations', 'topology', 'rename', 'other'). The documents are never changed in place; the log never changes a record once written.
// A new edit after an undo leaves the undone records in the log (marked by the 'op' event that follows) but off the line you can redo.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).oplog = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const clone = v => (v === undefined ? undefined : JSON.parse(JSON.stringify(v)));

  function deepEqual(a, b) {
    if (a === b) return true;
    if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return false;
    if (Array.isArray(a) !== Array.isArray(b)) return false;
    if (Array.isArray(a)) {
      if (a.length !== b.length) return false;
      for (let i = 0; i < a.length; i++) if (!deepEqual(a[i], b[i])) return false;
      return true;
    }
    const ka = Object.keys(a).filter(k => a[k] !== undefined), kb = Object.keys(b).filter(k => b[k] !== undefined);
    if (ka.length !== kb.length) return false;
    for (const k of ka) if (!Object.prototype.hasOwnProperty.call(b, k) || !deepEqual(a[k], b[k])) return false;
    return true;
  }

  // ── patches ──
  // The sequence changes as one splice: what was there from `at` (del) and what is there instead (ins). Every other field is a whole value.
  function makePatch(a, b) {
    let seq = null;
    const sa = a.seq == null ? '' : a.seq, sb = b.seq == null ? '' : b.seq;
    if (sa !== sb) {
      const max = Math.min(sa.length, sb.length);
      let p = 0;
      while (p < max && sa.charCodeAt(p) === sb.charCodeAt(p)) p++;
      let s = 0;
      while (s < max - p && sa.charCodeAt(sa.length - 1 - s) === sb.charCodeAt(sb.length - 1 - s)) s++;
      seq = { at: p, del: sa.slice(p, sa.length - s), ins: sb.slice(p, sb.length - s) };
    }
    const set = {};
    const keys = new Set(Object.keys(a).concat(Object.keys(b)));
    keys.delete('seq');
    for (const k of keys) {
      if (deepEqual(a[k], b[k])) continue;
      set[k] = [clone(a[k]), clone(b[k])];
    }
    return { seq, set };
  }

  function invert(p) {
    const set = {};
    for (const k of Object.keys(p.set)) set[k] = [p.set[k][1], p.set[k][0]];
    return { seq: p.seq ? { at: p.seq.at, del: p.seq.ins, ins: p.seq.del } : null, set };
  }

  // `headerFree` (used when loading a saved history onto a file read back from disk): the header facts (meta) are not checked against the
  // record, and only the header entries the record itself changed are set, so what the Save added (identifier, date) stays.
  function applyPatch(doc, patch, backwards, headerFree) {
    const p = backwards ? invert(patch) : patch;
    const out = Object.assign({}, doc);
    if (p.seq) {
      const cur = doc.seq == null ? '' : doc.seq;
      if (cur.slice(p.seq.at, p.seq.at + p.seq.del.length) !== p.seq.del) throw new Error('The history does not fit this sequence.');
      out.seq = cur.slice(0, p.seq.at) + p.seq.ins + cur.slice(p.seq.at + p.seq.del.length);
    }
    for (const k of Object.keys(p.set)) {
      const [from, to] = p.set[k];
      if (headerFree && k === 'meta' && from && to && typeof from === 'object' && typeof to === 'object' && doc.meta && typeof doc.meta === 'object') {
        const m = Object.assign({}, doc.meta);
        for (const mk of new Set(Object.keys(from).concat(Object.keys(to)))) { if (deepEqual(from[mk], to[mk])) continue; if (to[mk] === undefined) delete m[mk]; else m[mk] = clone(to[mk]); }
        out.meta = m;
        continue;
      }
      if (!deepEqual(doc[k], from)) throw new Error('The history does not fit this document (' + k + ').');
      if (to === undefined) delete out[k]; else out[k] = clone(to);
    }
    return out;
  }

  const kindOf = patch => (patch.seq ? 'sequence' : patch.set.features || patch.set.primers ? 'annotations' : patch.set.circular ? 'topology' : patch.set.name ? 'rename' : 'other');

  // ── the log folded into a state ──
  // state: { base, baseLabel, baseAt, baseSel, line: [op], at, archive: [{ label, at }] }; `at` is how many records of `line` are in force.
  function start(doc, selection, at) {
    return { base: doc, baseLabel: 'Opened', baseAt: at, baseSel: selection || null, opened: true, line: [], at: 0, archive: [] };
  }
  function reduce(st, ev) {
    if (ev.t === 'op') return Object.assign({}, st, { line: st.line.slice(0, st.at).concat([ev.op]), at: st.at + 1 });
    if (ev.t === 'undo') return st.at > 0 ? Object.assign({}, st, { at: st.at - 1 }) : st;
    if (ev.t === 'redo') return st.at < st.line.length ? Object.assign({}, st, { at: st.at + 1 }) : st;
    if (ev.t === 'goto') return ev.at >= 0 && ev.at <= st.line.length ? Object.assign({}, st, { at: ev.at }) : st;
    if (ev.t === 'compact') {
      // the oldest record is folded into the starting point; what it was called is kept for the saved record
      if (!st.line.length || st.at < 1) return st;
      const op = st.line[0];
      const arch = st.archive.slice();
      if (!st.opened) arch.push({ label: st.baseLabel, at: st.baseAt });
      return { base: applyPatch(st.base, op.patch), baseLabel: op.label, baseAt: op.at, baseSel: op.selAfter, opened: false, line: st.line.slice(1), at: st.at - 1, archive: arch };
    }
    return st;
  }
  const docOf = st => { let d = st.base; for (let i = 0; i < st.at; i++) d = applyPatch(d, st.line[i].patch); return d; };

  // The reference: fold the events over the document the log started from. `opts.selection`/`opts.at` are the opening selection and time.
  function replay(base, events, opts) {
    let st = start(base, opts && opts.selection, opts && opts.at);
    for (const ev of events) st = reduce(st, ev);
    return { doc: docOf(st), at: st.at, line: st.line, archive: st.archive, state: st };
  }

  // ── the history ──
  function createHistory(doc, selection, limit, clock) {
    const max = limit || 300;
    const now = typeof clock === 'function' ? clock : () => 0;
    const t0 = now();
    const startDoc = doc;
    let st = start(doc, selection, t0);
    const events = [];
    let nextId = 1;
    // documents held for speed, by record id (0 is the starting point); anything not held is rebuilt by applying records
    let cache = new Map([[0, doc]]);
    const idAt = k => (k === 0 ? 0 : st.line[k - 1].id);
    const push = ev => { events.push(ev); st = reduce(st, ev); };

    function docAtIndex(k) {
      const held = cache.get(idAt(k));
      if (held) return held;
      let j = k - 1, d;
      while (j >= 0 && !(d = cache.get(idAt(j)))) j--;
      if (j < 0) { j = 0; d = st.base; }
      for (let i = j; i < k; i++) { d = applyPatch(d, st.line[i].patch); cache.set(idAt(i + 1), d); }
      return d;
    }
    const selAt = k => (k === 0 ? st.baseSel : st.line[k - 1].selAfter);
    const stateAt = k => (k === 0 ? { doc: docAtIndex(0), selection: st.baseSel, before: null, label: st.baseLabel, at: st.baseAt } : { doc: docAtIndex(k), selection: st.line[k - 1].selAfter, before: st.line[k - 1].selBefore, label: st.line[k - 1].label, at: st.line[k - 1].at });

    function compact() {
      while (st.line.length + 1 > max && st.at > 0) {
        const first = st.line[0].id, held = cache.get(first);
        push({ t: 'compact' });
        // the folded record's document is the new starting point (kept as the same object when it was held)
        cache.set(0, held || st.base);
        cache.delete(first);
      }
    }
    return {
      commit(next, sel, before, label) {
        const cur = docAtIndex(st.at);
        const patch = makePatch(cur, next);
        const op = { id: nextId++, kind: kindOf(patch), label: label || 'Edit', at: now(), selBefore: before || null, selAfter: sel || null, patch };
        // the records that could have been redone are dropped from the line; their documents are no longer held
        for (let i = st.at; i < st.line.length; i++) cache.delete(st.line[i].id);
        push({ t: 'op', op });
        cache.set(op.id, next);
        compact();
      },
      undo() {
        if (st.at === 0) return null;
        const undone = st.line[st.at - 1];
        push({ t: 'undo' });
        return { doc: docAtIndex(st.at), selection: undone.selBefore || selAt(st.at) };
      },
      redo() {
        if (st.at >= st.line.length) return null;
        push({ t: 'redo' });
        return stateAt(st.at);
      },
      goto(i) {
        if (i < 0 || i > st.line.length) return null;
        push({ t: 'goto', at: i });
        return stateAt(st.at);
      },
      canUndo: () => st.at > 0,
      canRedo: () => st.at < st.line.length,
      current: () => stateAt(st.at),
      archive: () => st.archive.slice(),
      list() {
        const out = [{ index: 0, label: st.baseLabel, at: st.baseAt, current: st.at === 0, length: (docAtIndex(0).seq || '').length, features: (docAtIndex(0).features || []).length }];
        st.line.forEach((op, i) => { const d = docAtIndex(i + 1); out.push({ index: i + 1, label: op.label, at: op.at, current: st.at === i + 1, length: (d.seq || '').length, features: (d.features || []).length }); });
        return out;
      },
      events: () => events.map(e => (e.t === 'op' ? { t: 'op', op: clone(e.op) } : Object.assign({}, e))),
      ops: () => st.line.map(o => clone(o)),
      dropCache() { cache = new Map(); cache.set(0, st.base); },
      snapshot: () => ({ ops: st.line.map(o => clone(o)), at: st.at }),
      load(ops, at) {
        if (events.length || st.line.length) throw new Error('A saved history can only be loaded before the first edit.');
        if (!Array.isArray(ops) || !Number.isInteger(at) || at < 0 || at > ops.length) throw new Error('That is not a saved history.');
        for (const op of ops) { push({ t: 'op', op: clone(op) }); nextId = Math.max(nextId, op.id + 1); }
        push({ t: 'goto', at });
        compact();
      },
      verify() {
        const problems = [];
        const r = replay(startDoc, events, { selection, at: t0 });
        if (r.at !== st.at) problems.push('the position in the log differs');
        let d = r.state.base;
        for (let i = 0; i <= st.line.length; i++) {
          if (i > 0) d = applyPatch(d, r.state.line[i - 1].patch);
          const held = cache.get(idAt(i));
          if (held && !deepEqual(held, d)) problems.push('step ' + i + ' does not match the log');
          // a record undone and redone must give back the same document
          if (i > 0) { const back = applyPatch(d, r.state.line[i - 1].patch, true); if (!deepEqual(applyPatch(back, r.state.line[i - 1].patch), d)) problems.push('step ' + i + ' does not undo cleanly'); }
        }
        return problems;
      }
    };
  }

  function restore(current, saved, selection, limit, clock) {
    const ops = saved && saved.ops, at = saved && saved.at;
    if (!Array.isArray(ops) || !Number.isInteger(at) || at < 0 || at > ops.length) throw new Error('That is not a saved history.');
    const fail = () => new Error('The saved history does not fit this document.');
    // The file read back is the sequence as saved, and a Save adds header facts the edited copy in memory never had (the identifier, the
    // date, the declared length). Those are not part of what the steps changed, so the match is on everything but the header.
    const noHeader = d => { const c = Object.assign({}, d); delete c.meta; return c; };
    const same = (a, b) => deepEqual(noHeader(a), noHeader(b));
    let base = current;
    const fixed = ops.slice();
    try {
      for (let i = at - 1; i >= 0; i--) base = applyPatch(base, ops[i].patch, true, true);
      // forwards over the whole line: the records after `at` (still to be redone) must fit too, and the way back must land on `current`
      let d = base;
      for (let i = 0; i < ops.length; i++) {
        const next = applyPatch(d, ops[i].patch, false, true);
        // a record that changed the header is written against the header as it is here, so every later check is a plain one
        if (ops[i].patch.set.meta) { fixed[i] = clone(ops[i]); fixed[i].patch.set.meta = [clone(d.meta), clone(next.meta)]; }
        d = next;
        if (i === at - 1 && !same(d, current)) throw fail();
      }
      if (at === 0 && !same(base, current)) throw fail();
    } catch (e) { throw fail(); }
    const h = createHistory(base, selection, limit, clock);
    h.load(fixed, at);
    return h;
  }

  return { makePatch, applyPatch, invert, deepEqual, replay, createHistory, restore, kindOf };
});
