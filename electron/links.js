// Which web links the app opens without asking. Only https addresses are ever opened; the hosts below open at once,
// any other host needs the person's confirmation (main.js asks). Pure functions, so they can be tested without Electron.
const ALLOWED_HOSTS = ['github.com', 'ncbi.nlm.nih.gov'];

function parseHttps(url) {
  if (typeof url !== 'string' || !/^https:\/\//i.test(url)) return null;
  try { const u = new URL(url); return u.protocol === 'https:' && !u.username && !u.password ? u : null; } catch (_) { return null; }
}
// true for a listed host or a sub-domain of one (www.ncbi.nlm.nih.gov, blast.ncbi.nlm.nih.gov)
function hostAllowed(host) {
  const h = String(host || '').toLowerCase();
  return ALLOWED_HOSTS.some(a => h === a || h.endsWith('.' + a));
}
// 'open' (listed host), 'ask' (other https host) or 'refuse' (not https, or not a clean address)
function classify(url) {
  const u = parseHttps(url);
  if (!u) return 'refuse';
  return hostAllowed(u.hostname) ? 'open' : 'ask';
}
module.exports = { ALLOWED_HOSTS, classify, hostAllowed };
