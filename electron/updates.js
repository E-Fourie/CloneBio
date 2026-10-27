// Looks for a newer CloneBio on GitHub Releases. It only looks: it tells the person a newer version exists and where
// to get it. (Installing silently needs a code-signed app on Mac, and CloneBio is not signed.)
const REPO = 'E-Fourie/CloneBio';
const API = 'https://api.github.com/repos/' + REPO + '/releases/latest';
const PAGE_PREFIX = 'https://github.com/' + REPO + '/';

// -1, 0 or 1 comparing dotted versions such as 0.9.1 and 0.10.0 (a leading v and any -suffix are ignored).
function compare(a, b) {
  const parts = v => String(v).replace(/^v/i, '').split('-')[0].split('.').map(x => parseInt(x, 10) || 0);
  const x = parts(a), y = parts(b);
  for (let i = 0; i < Math.max(x.length, y.length); i++) { const d = (x[i] || 0) - (y[i] || 0); if (d) return d < 0 ? -1 : 1; }
  return 0;
}

async function check(current, doFetch) {
  const f = doFetch || globalThis.fetch;
  let res;
  try { res = await f(API, { headers: { Accept: 'application/vnd.github+json', 'User-Agent': 'CloneBio-update-check' } }); }
  catch (_) { return { state: 'error', message: 'Could not reach GitHub. Check your internet connection.' }; }
  if (res.status === 404) return { state: 'error', message: 'No public release was found yet.' };
  if (!res.ok) return { state: 'error', message: 'GitHub answered with an error (' + res.status + ').' };
  let r;
  try { r = await res.json(); } catch (_) { return { state: 'error', message: 'GitHub sent something unreadable.' }; }
  const version = String(r.tag_name || '').replace(/^v/i, '');
  if (!version) return { state: 'error', message: 'The latest release has no version number.' };
  const url = typeof r.html_url === 'string' && r.html_url.startsWith(PAGE_PREFIX) ? r.html_url : PAGE_PREFIX + 'releases/latest';
  if (compare(current, version) < 0) return { state: 'available', version, url, notes: String(r.body || '').slice(0, 1500) };
  return { state: 'latest', version };
}

module.exports = { check, compare, PAGE_PREFIX };
