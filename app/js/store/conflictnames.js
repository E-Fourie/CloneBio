// Recognising the extra copies that sync tools and shared drives leave beside a file when two machines changed it at once.
// Pure: file names in, findings out. Nothing is read, moved or deleted here.
//
//   findConflicts(names) -> Map(name -> { kind, original, strong })
//     names     the file names of ONE folder (no paths)
//     kind      'conflicted-copy'  x (conflicted copy).gb, x (Ann's conflicted copy 2026-11-01).gb
//               'sync-conflict'    x.sync-conflict-20261101-120000-ABCDEFG.gb
//               'device-suffix'    x-DESKTOP-ABC123.gb   (a computer's name added to the end)
//               'numbered'         x (1).gb, x (2).gb
//               'copy'             x - Copy.gb, x copy.gb, x copy 2.gb
//     original  the name of the file it is a copy of, when that file is in the folder; null otherwise
//     strong    true for the first two kinds: the name alone says what it is. The others are only reported when the original is
//               there beside them, because a name such as "pUC (2).gb" or "pET-28a-LAB1.gb" is often just a name.
//   classify(name) -> { kind, base, strong } | null     the shape of one name, without looking at neighbours (device suffixes give null)
//
// A name is a finding, never a verdict: the person looks at both files before anything is replaced or removed.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).conflictnames = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const EXT = '(\\.[^./\\\\]+)?';
  const RULES = [
    { kind: 'conflicted-copy', strong: true, re: new RegExp('^(.+?) \\([^()]*conflicted copy[^()]*\\)' + EXT + '$', 'i') },
    { kind: 'sync-conflict', strong: true, re: new RegExp('^(.+?)\\.sync-conflict-\\d{8}-\\d{6}(?:-[A-Z0-9]{7})?' + EXT + '$') },
    { kind: 'copy', strong: false, re: new RegExp('^(.+?)(?: - Copy| copy)(?: \\(\\d{1,3}\\)| \\d{1,3})?' + EXT + '$', 'i') },
    { kind: 'numbered', strong: false, re: new RegExp('^(.+?) \\((\\d{1,3})\\)' + EXT + '$') }
  ];
  // the computer name some sync clients append: capital letters, digits and hyphens, at least one letter, four or more characters
  const DEVICE = /^[A-Z0-9][A-Z0-9-]{3,}$/;

  function classify(name) {
    const n = String(name == null ? '' : name).normalize('NFC');
    for (const r of RULES) {
      const m = r.re.exec(n);
      if (m) return { kind: r.kind, base: m[1] + (m[m.length - 1] || ''), strong: r.strong };
    }
    return null;
  }

  // the base names a device-suffixed name could be a copy of: with one, two or three trailing capital segments taken off
  function deviceBases(name) {
    const n = String(name).normalize('NFC');
    const m = /^(.+?)(\.[^./\\]+)?$/.exec(n);
    if (!m) return [];
    const stem = m[1], ext = m[2] || '';
    const parts = stem.split('-'), out = [];
    for (let take = 1; take <= 3 && take < parts.length; take++) {
      const tail = parts.slice(parts.length - take).join('-');
      if (DEVICE.test(tail) && /[A-Z]/.test(tail)) out.push(parts.slice(0, parts.length - take).join('-') + ext);
    }
    return out;
  }

  const fold = s => String(s).normalize('NFC').toLowerCase();

  function findConflicts(names) {
    const list = (Array.isArray(names) ? names : []).filter(x => typeof x === 'string');
    const have = new Map();                                              // folded name -> the name as it is spelt
    for (const n of list) have.set(fold(n), n);
    const out = new Map();
    for (const name of list) {
      const c = classify(name);
      if (c) {
        const original = have.get(fold(c.base)) || null;
        if (original === name) continue;
        if (c.strong || original) out.set(name, { kind: c.kind, original, strong: c.strong });
        continue;
      }
      for (const base of deviceBases(name)) {
        const original = have.get(fold(base));
        if (original && original !== name) { out.set(name, { kind: 'device-suffix', original, strong: false }); break; }
      }
    }
    return out;
  }

  const KIND_TEXT = {
    'conflicted-copy': 'a sync tool made this copy because two versions of the file were saved at once',
    'sync-conflict': 'a sync tool made this copy because two versions of the file were saved at once',
    'device-suffix': 'a sync tool probably made this copy: the name ends with a computer name',
    numbered: 'this looks like a numbered copy of another file',
    copy: 'this looks like a copy of another file'
  };
  const describe = (kind, original) => (KIND_TEXT[kind] || 'this looks like a copy') + (original ? ' (' + original + ')' : '');

  return { classify, findConflicts, describe, KIND_TEXT };
});
