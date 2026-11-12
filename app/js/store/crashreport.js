// The text of a local crash report: what went wrong and on what kind of computer, and nothing about the person's work.
// Pure: facts in, text out. Writing the file and showing it is the host's job (electron/crashhost.js). Nothing here sends anything anywhere.
//
//   scrub(text, { appRoot, home }) -> text
//     removes what could carry the person's work or identity from an error message or a stack:
//       - runs of DNA or RNA letters (20 or more), runs of protein letters (30 or more) and GenBank-style numbered sequence lines
//         become "<sequence omitted>"
//       - a file path outside CloneBio's own code becomes "<path>" plus its extension; a path inside it is kept, shortened to "app/..."
//       - the person's home folder and user name never appear
//   build({ kind, time, message, stack, detail, app, versions, platform }) -> { name, text }
//     name   crash-<date>-<time>-<kind>.txt, safe on every file system
//     text   plain, readable, with a header that says it was made on this computer and has not been sent
//   Limits: a message is cut at 500 characters, a stack at 40 lines of 300 characters.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).crashreport = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const KINDS = ['uncaught-exception', 'unhandled-rejection', 'page-error', 'renderer-gone', 'child-gone'];
  const MAX_MESSAGE = 500, MAX_LINES = 40, MAX_LINE = 300;
  const OMITTED = '<sequence omitted>';

  const normSlashes = s => String(s).replace(/\\/g, '/');
  // an absolute path: a drive path, a network path, or a path starting with a slash and holding at least two names
  const PATH_RE = /(?:[A-Za-z]:[\\/]|\\\\[^\\/\s'"]+[\\/])[^\s'"`<>|?*():]*(?:\.[A-Za-z0-9]+)?|(?<![\w:.\-/])\/(?:[^\s'"`<>|?*():/]+\/)+[^\s'"`<>|?*():/]*/g;

  function scrubPath(p, o) {
    const n = normSlashes(p);
    const appRoot = o.appRoot ? normSlashes(o.appRoot).replace(/\/+$/, '') : '';
    if (appRoot && (n === appRoot || n.startsWith(appRoot + '/'))) {
      const rest = n.slice(appRoot.length).replace(/^\/+/, '');
      return 'app/' + rest;
    }
    const ext = /\.([A-Za-z0-9]{1,8})$/.exec(n);
    return '<path>' + (ext ? '.' + ext[1] : '');
  }

  function scrub(text, opts) {
    const o = opts || {};
    let t = String(text == null ? '' : text).replace(/file:\/\/\/?/g, '');
    // numbered sequence lines: "      61 gatcctctag agtcgacctg ..."
    t = t.replace(/^[ \t]*\d+(?:[ \t]+[A-Za-z]{1,10}){2,}[ \t]*$/gm, OMITTED);
    // groups of letters separated by single spaces, the way sequence is laid out
    t = t.replace(/\b[ACGTUNacgtun]{6,10}(?: [ACGTUNacgtun]{6,10}){2,}\b/g, OMITTED);
    // long runs of residue letters
    t = t.replace(/[ACGTUNRYKMSWBDHVacgtunrykmswbdhv]{20,}/g, OMITTED);
    t = t.replace(/[ACDEFGHIKLMNPQRSTVWYXacdefghiklmnpqrstvwyx*]{30,}/g, m => (/^[A-Z*]+$/.test(m) || /^[a-z*]+$/.test(m) ? OMITTED : m));
    // a quoted path may hold spaces ("/Users/ann/My Lab/x.gb"): the whole quoted text goes, so no part of a folder name is left
    t = t.replace(/(['"`])((?:[A-Za-z]:[\\/]|\\\\|\/)[^'"`\n]*)\1/g, (_m, q, p) => q + scrubPath(p, o) + q);
    t = t.replace(PATH_RE, p => scrubPath(p, o));
    if (o.home) {
      const h = normSlashes(o.home).replace(/\/+$/, '');
      const user = h.split('/').filter(Boolean).pop();
      if (h.length > 1) t = t.split(h).join('~').split(h.replace(/\//g, '\\')).join('~');
      if (user && user.length > 2) t = t.split(user).join('<user>');
    }
    return t;
  }

  const safe = s => String(s == null ? '' : s).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, '');
  const cut = (s, n) => (s.length > n ? s.slice(0, n) + '…' : s);
  const pad = n => String(n).padStart(2, '0');
  function stamp(date) {
    const d = new Date(date);
    return d.getUTCFullYear() + pad(d.getUTCMonth() + 1) + pad(d.getUTCDate()) + '-' + pad(d.getUTCHours()) + pad(d.getUTCMinutes()) + pad(d.getUTCSeconds());
  }

  // q: { kind, time (ms), message, stack, detail, app: { name, version, packaged, portable }, versions: { electron, chrome, node }, platform: { os, arch, release }, scrub: { appRoot, home } }
  function build(q) {
    const kind = KINDS.includes(q.kind) ? q.kind : 'uncaught-exception';
    const s = q.scrub || {};
    const message = cut(scrub(safe(q.message), s), MAX_MESSAGE);
    const stack = safe(q.stack).split('\n').slice(0, MAX_LINES).map(l => cut(scrub(l, s), MAX_LINE)).join('\n');
    const detail = cut(scrub(safe(q.detail), s), MAX_MESSAGE);
    const a = q.app || {}, v = q.versions || {}, p = q.platform || {};
    const iso = new Date(q.time).toISOString();
    const lines = [
      'CloneBio crash report',
      '=====================',
      '',
      'This file was written on your computer, in CloneBio\'s own folder. CloneBio has not sent it anywhere and never will.',
      'It holds no sequences and no file contents. Parts of an error message that looked like sequence letters or file paths were replaced.',
      'If you want help with the problem, you can attach this file to a message yourself. Read it first: it is plain text.',
      '',
      'When:      ' + iso,
      'What:      ' + kind.replace(/-/g, ' '),
      'CloneBio:  ' + (a.version || 'unknown') + (a.portable ? ' (portable)' : '') + (a.packaged === false ? ' (development build)' : ''),
      'System:    ' + [p.os, p.release, p.arch].filter(Boolean).join(' ') ,
      'Electron:  ' + (v.electron || 'unknown') + '   Chrome: ' + (v.chrome || 'unknown') + '   Node: ' + (v.node || 'unknown'),
      '',
      'Message:   ' + (message || '(none)')
    ];
    if (detail) lines.push('Detail:    ' + detail);
    if (stack.trim()) lines.push('', 'Stack:', stack);
    lines.push('');
    return { name: 'crash-' + stamp(q.time) + '-' + kind + '.txt', text: lines.join('\n') };
  }

  // does a file name look like one of ours? (the folder is listed and pruned by name only)
  const isReportName = n => /^crash-\d{8}-\d{6}-[a-z-]+\.txt$/.test(String(n));

  return { build, scrub, isReportName, KINDS, MAX_MESSAGE, MAX_LINES, MAX_LINE, OMITTED };
});
