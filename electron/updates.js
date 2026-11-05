// Looks for a newer CloneBio on GitHub Releases. It only looks: it tells the person a newer version exists and where
// to get it. (Silent installing needs a code-signed app on Mac, and CloneBio is not signed; installed Windows copies can update themselves, see main.js.)
const REPO = 'E-Fourie/CloneBio';
// the newest releases, not just "latest": CloneBio's releases are marked as betas, which "latest" skips
const API = 'https://api.github.com/repos/' + REPO + '/releases?per_page=10';
const PAGE_PREFIX = 'https://github.com/' + REPO + '/';

// -1, 0 or 1 comparing dotted versions such as 0.9.1 and 0.10.0 (a leading v is ignored; a release outranks its own -beta or -rc versions).
function compare(a, b) {
  const split = v => { const s = String(v).replace(/^v/i, '').split('+')[0], i = s.indexOf('-'); return [i < 0 ? s : s.slice(0, i), i < 0 ? '' : s.slice(i + 1)]; };
  const [na, pa] = split(a), [nb, pb] = split(b);
  const x = na.split('.').map(n => parseInt(n, 10) || 0), y = nb.split('.').map(n => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(x.length, y.length); i++) { const d = (x[i] || 0) - (y[i] || 0); if (d) return d < 0 ? -1 : 1; }
  // same number: a release outranks its own pre-releases, which compare part by part (rc.2 after rc.1)
  if (pa === pb) return 0;
  if (!pa) return 1;
  if (!pb) return -1;
  const qa = pa.split('.'), qb = pb.split('.');
  for (let i = 0; i < Math.max(qa.length, qb.length); i++) {
    if (qa[i] === undefined) return -1;
    if (qb[i] === undefined) return 1;
    const ia = /^\d+$/.test(qa[i]), ib = /^\d+$/.test(qb[i]);
    if (ia && ib) { const d = Number(qa[i]) - Number(qb[i]); if (d) return d < 0 ? -1 : 1; }
    else if (ia !== ib) return ia ? -1 : 1;
    else if (qa[i] !== qb[i]) return qa[i] < qb[i] ? -1 : 1;
  }
  return 0;
}

async function check(current, doFetch, env) {
  const f = doFetch || globalThis.fetch;
  let res;
  try { res = await f(API, { headers: { Accept: 'application/vnd.github+json', 'User-Agent': 'CloneBio-update-check' } }); }
  catch (_) { return { state: 'error', message: 'Could not reach GitHub. Check your internet connection.' }; }
  if (res.status === 404) return { state: 'error', message: 'No public release was found yet.' };
  if (!res.ok) return { state: 'error', message: 'GitHub answered with an error (' + res.status + ').' };
  let r;
  try { r = await res.json(); } catch (_) { return { state: 'error', message: 'GitHub sent something unreadable.' }; }
  // a list of releases: take the newest one that is not a draft
  if (Array.isArray(r)) {
    const real = r.filter(x => x && !x.draft && x.tag_name);
    if (!real.length) return { state: 'error', message: 'No public release was found yet.' };
    r = real.reduce((best, x) => (compare(best.tag_name, x.tag_name) < 0 ? x : best));
  }
  const version = String(r.tag_name || '').replace(/^v/i, '');
  if (!version) return { state: 'error', message: 'The latest release has no version number.' };
  const url = typeof r.html_url === 'string' && r.html_url.startsWith(PAGE_PREFIX) ? r.html_url : PAGE_PREFIX + 'releases/latest';
  const e = env || {};
  if (compare(current, version) < 0) return { state: 'available', version, url, notes: String(r.body || '').slice(0, 1500), download: pickAsset(r.assets, e.platform, e.portable), sums: pickSums(r.assets) };
  return { state: 'latest', version };
}

// The release file that suits this computer (null if there is none), so a Mac can fetch the new .dmg in one click.
// Only files on CloneBio's own release downloads are ever returned.
function pickAsset(assets, platform, portable) {
  const ok = a => a && typeof a.name === 'string' && typeof a.browser_download_url === 'string' && a.browser_download_url.startsWith(PAGE_PREFIX + 'releases/download/');
  const list = (Array.isArray(assets) ? assets : []).filter(ok);
  const want = platform === 'darwin' ? a => /\.dmg$/i.test(a.name)
    : platform === 'win32' ? a => /\.exe$/i.test(a.name) && /portable/i.test(a.name) === !!portable : () => false;
  const hit = list.find(want);
  return hit ? hit.browser_download_url : null;
}

// The checksum file of a release, which an update is checked against before it is installed.
function pickSums(assets) {
  const hit = (Array.isArray(assets) ? assets : []).find(a => a && /^SHA256SUMS(\.txt)?$/i.test(a.name) && typeof a.browser_download_url === 'string' && a.browser_download_url.startsWith(PAGE_PREFIX + 'releases/download/'));
  return hit ? hit.browser_download_url : null;
}

module.exports = { check, compare, pickAsset, pickSums, PAGE_PREFIX };
