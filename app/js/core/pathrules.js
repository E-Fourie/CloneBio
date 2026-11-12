// Name and path rules for the two desktop systems, as pure functions (the platform is a parameter, so both can be tested anywhere).
//
//   sanitiseName(text, { platform, max })    a safe file name (without folder) for a file the app creates; never empty
//   checkRel(rel)                            is this a relative, '/'-separated path from the page that stays inside its folder?
//   pathKey(path, platform)                  one text for "the same file" on a volume that ignores case and Unicode form
//   isAppName(name)                          the app's own hidden folder and temporary files, never listed or watched
//   listable(name, isDir)                    should a folder listing show this name at all?
//   checkName(name, platform)                { ok, reason } is this a name a file or folder may have on that system?
//   safeFileName(name, platform)             a name from a record or another system made safe for this one, keeping its extension
//   checkLength(absPath, platform)           { ok, message } is the whole path short enough to write? (Windows: the classic limit of 260)
//   longPath(absPath, platform)              the same path in the form that lifts the 260 limit on Windows (\\?\ prefix), as it is elsewhere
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

  // a name as a person or another program typed it: the rules of the system it will be created on
  function checkName(name, platform) {
    const s = String(name == null ? '' : name);
    if (!s) return { ok: false, reason: 'The name is empty.' };
    if (/[\u0000-\u001f\u007f]/.test(s)) return { ok: false, reason: 'The name has a control character.' };
    if (platform === 'win32') {
      if (/[<>:"/\\|?*]/.test(s)) return { ok: false, reason: 'A name cannot contain < > : " / \\ | ? *' };
      if (/[. ]$/.test(s)) return { ok: false, reason: 'A name cannot end with a dot or a space.' };
      if (RESERVED.test(s)) return { ok: false, reason: '"' + s + '" is a name Windows keeps for itself.' };
      if (s.length > 255) return { ok: false, reason: 'The name is longer than 255 characters.' };
    } else {
      if (/[/:]/.test(s)) return { ok: false, reason: 'A name cannot contain / or :' };
      if (utf8Length(s) > 255) return { ok: false, reason: 'The name is longer than 255 bytes.' };
    }
    if (s === '.' || s === '..') return { ok: false, reason: 'That is not a name.' };
    return { ok: true };
  }
  const utf8Length = s => new TextEncoder().encode(s).length;

  // the stem is made safe and the extension (a short run of letters and digits) is kept
  function safeFileName(name, platform) {
    const s = String(name == null ? '' : name).normalize('NFC');
    const m = /^(.*?)(\.[A-Za-z0-9]{1,8})?$/.exec(s);
    const stem = sanitiseName(m[1] || 'Untitled', { platform, max: 100 });
    return stem + (m[2] || '');
  }

  const WIN_MAX_PATH = 260;
  function checkLength(abs, platform) {
    const s = String(abs);
    if (platform !== 'win32' || s.startsWith('\\\\?\\')) return { ok: true };
    if (s.length >= WIN_MAX_PATH) return { ok: false, message: 'The full path is ' + s.length + ' characters, and Windows can write at most ' + (WIN_MAX_PATH - 1) + ' in most places. Save it in a folder with a shorter path.' };
    return { ok: true };
  }
  // C:\a\b -> \\?\C:\a\b and \\server\share\x -> \\?\UNC\server\share\x ; only for long paths, only on Windows
  function longPath(abs, platform) {
    const s = String(abs);
    if (platform !== 'win32' || s.length < 240 || s.startsWith('\\\\?\\')) return s;
    if (/^[A-Za-z]:[\\/]/.test(s)) return '\\\\?\\' + s.replace(/\//g, '\\');
    if (/^\\\\[^\\?]/.test(s)) return '\\\\?\\UNC\\' + s.slice(2).replace(/\//g, '\\');
    return s;
  }

  return { SIDECAR, TEMP_PREFIX, SKIP_DIRS, isAppName, listable, sanitiseName, checkRel, pathKey, checkName, safeFileName, checkLength, longPath };
});
