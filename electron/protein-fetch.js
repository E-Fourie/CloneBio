// Fetches one protein record from NCBI's public protein database (Entrez efetch). Like the existing online search this runs only in the main
// process, only after the person has pressed a button and agreed in a confirmation box (see main.js), and sends one accession and the tool name.
// NCBI asks for no more than three requests a second without a key and for the tool to be named; one request per press is far below that.
const I = require('../app/js/core/protein-import.js');

const MAX_BYTES = 2 * 1024 * 1024, TIMEOUT_MS = 20000;

// Returns { text, url, accession }. `fetchFn` is injected so tests never touch the network.
async function fetchRecord(accession, fetchFn) {
  const req = I.buildRequest(accession);
  const f = fetchFn || globalThis.fetch;
  const ctl = typeof AbortController !== 'undefined' ? new AbortController() : null;
  const timer = ctl ? setTimeout(() => ctl.abort(), TIMEOUT_MS) : null;
  try {
    const res = await f(req.url, ctl ? { signal: ctl.signal } : undefined);
    if (!res.ok) throw new Error('NCBI answered with an error (' + res.status + '). Check the accession or try again in a few minutes.');
    const text = await res.text();
    if (text.length > MAX_BYTES) throw new Error('The record is larger than 2 MB and was not read.');
    return { text, url: req.url, accession: I.checkAccession(accession).accession };
  } catch (e) {
    if (e && e.name === 'AbortError') throw new Error('NCBI did not answer within 20 seconds.');
    throw e;
  } finally { if (timer) clearTimeout(timer); }
}

module.exports = { fetchRecord, MAX_BYTES, TIMEOUT_MS };
