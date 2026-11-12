// The rules about a sequence's identifier, as pure functions: which file of several with the same identifier is the original, which
// identifier a Save writes, and when a Save may put only the identifier into the file instead of writing the whole file again.
//
//   resolveDuplicates(entries, anchor) -> { status, original, copies }
//     entries   the files that carry one identifier: [{ key, ft }]  (`key` names the file; `ft` is when the folder index first saw it with
//               that identifier, 0 meaning "at the first look", so nothing is known about the order)
//     anchor    where the sequence was last seen when something was attached to it: { key } or null
//     status    'resolved' (one file is the original) or 'unresolved' (nothing says which, so the person is asked)
//     Neither the original nor a copy is ever changed, renamed or removed because of this.
//   planId({ current, remembered, rememberedParent, decision, name, mint, nowIso }) -> { id, parent, history, minted }
//     what a Save writes: the identifier the sequence has (kept as read), a new one for a file that has none or an unreadable one, or a new
//     one with the old as `parent` for a copy.
//   planPatchOrFull({ dirty, ownFile, carries, sameFormat, multiRecord }) -> 'patch' | 'full'
//     the file is patched (only the identifier lines change) when nothing else about the document is different from the file
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).identity = api;
})(typeof self !== 'undefined' ? self : this, function () {
  function resolveDuplicates(entries, anchor) {
    const list = (entries || []).slice();
    if (list.length < 2) return { status: 'resolved', original: list[0] || null, copies: [] };
    const pick = original => ({ status: 'resolved', original, copies: list.filter(e => e !== original) });
    // 1. where the sequence was last seen when something was attached to it
    if (anchor && anchor.key) { const hit = list.find(e => e.key === anchor.key); if (hit) return pick(hit); }
    // 2. the file the folder index knew about before the others appeared
    const known = list.map(e => e.ft || 0);
    const oldest = Math.min.apply(null, known);
    const first = list.filter((e, i) => known[i] === oldest);
    if (first.length === 1 && known.some(k => k > oldest)) return pick(first[0]);
    return { status: 'unresolved', original: null, copies: list };
  }

  function planId(o) {
    const cur = o.current || { id: null, unreadable: false };
    const have = cur.id || o.remembered || null;
    if (o.decision === 'new') {
      return { id: o.mint(), parent: have, history: have ? [{ at: o.nowIso, label: 'Copied from ' + (o.name || 'another file') }] : [], minted: true };
    }
    if (have) return { id: have, parent: o.rememberedParent || null, history: [], minted: false };
    return { id: o.mint(), parent: null, history: cur.unreadable ? [{ at: o.nowIso, label: 'Replaced an unreadable identifier' }] : [], minted: true };
  }

  function planPatchOrFull(o) {
    if (!o.carries || o.dirty || !o.ownFile || !o.sameFormat || o.multiRecord) return 'full';
    return 'patch';
  }

  return { resolveDuplicates, planId, planPatchOrFull };
});
