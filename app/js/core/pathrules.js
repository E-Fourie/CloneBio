// Name and path rules for the two desktop systems, as pure functions (the platform is a parameter, so both can be tested anywhere).
//
//   sanitiseName(text, { platform, max })    a safe file name (without folder) for a file the app creates; never empty
//   checkRel(rel)                            is this a relative, '/'-separated path from the page that stays inside its folder?
//   pathKey(path, platform)                  one text for "the same file" on a volume that ignores case and Unicode form
//   isAppName(name)                          the app's own hidden folder and temporary files, never listed or watched
//   listable(name, isDir)                    should a folder listing show this name at all?
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).pathrules = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const SIDECAR = '.clonebio', TEMP_PREFIX = '.~clonebio-';
  const SKIP_DIRS = new Set(['node_modules', '.git']);
  const RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\..*)?$/i;

  const isAppName = name => name === SIDECAR || String(name).startsWith(TEMP_PREFIX);
  // hidden names (a leading dot), the app's own names, and version-control or package folders are not sequence files
  const listable = (name, isDir) => !!name && !name.startsWith('.') && !isAppName(name) && !(isDir && SKIP_DIRS.has(name));

  function sanitiseName(text, opts) {
    const o = Object.assign({ platform: 'darwin', max: 120 }, opts || {});
    let s = String(text == null ? '' : text).normalize('NFC');
    s = s.replace(/[\u0000-\u001f\u007f]/g, ' ');
    s = o.platform === 'win32' ? s.replace(/[<>:"/\\|?*]/g, '_') : s.replace(/[/:]/g, '_');
    s = s.replace(/\s+/g, ' ').trim();
    if (o.platform === 'win32') s = s.replace(/[. ]+$/, '');
    s = s.replace(/^\.+/, '');                                                   // never a hidden name
    if (s.length > o.max) s = Array.from(s).slice(0, o.max).join('').trim();
    if (o.platform === 'win32' && RESERVED.test(s)) s = '_' + s;
    return s || 'Untitled';
  }

  function checkRel(rel) {
    if (typeof rel !== 'string') return false;
    if (rel === '') return true;                                                  // the folder itself
    if (/[\u0000\\:]/.test(rel) || rel.startsWith('/')) return false;
    return rel.split('/').every(seg => seg !== '' && seg !== '.' && seg !== '..');
  }

  function pathKey(p, platform) {
    let s = String(p).normalize('NFC');
    if (platform === 'win32') s = s.replace(/\//g, '\\').replace(/[. ]+$/, '');
    return s.toLowerCase();
  }

  return { SIDECAR, TEMP_PREFIX, SKIP_DIRS, isAppName, listable, sanitiseName, checkRel, pathKey };
});
