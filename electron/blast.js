// Online BLAST through NCBI's public BLAST URL API. This is the only place CloneBio talks to the internet, it runs only
// when the person presses the button and agrees to it, and it runs here in the main process (the page itself is not
// allowed to make network requests).
//
// NCBI's rules for this API: no more than one request every 10 seconds, no polling one search more than once a
// minute, and say which tool is calling. The pacing is enforced here, so the page cannot get it wrong.
const HOST = 'https://blast.ncbi.nlm.nih.gov/Blast.cgi';
const MIN_GAP_MS = 10000, POLL_MS = 60000, FIRST_WAIT_MS = 15000, MAX_WAIT_MS = 20 * 60000;
const PROGRAMS = new Set(['blastn', 'blastp', 'blastx', 'tblastn', 'tblastx']);
const DATABASES = new Set(['core_nt', 'nt', 'refseq_select', 'nr', 'swissprot', 'refseq_protein', 'pdbnt', 'pdbaa']);

function create(opts) {
  const o = Object.assign({ fetch: globalThis.fetch, now: () => Date.now(), sleep: ms => new Promise(r => setTimeout(r, ms)), tool: 'CloneBio', email: '', gap: MIN_GAP_MS, poll: POLL_MS, firstWait: FIRST_WAIT_MS, maxWait: MAX_WAIT_MS }, opts || {});
  const st = o.state || { last: 0 };

  async function request(method, params) {
    const wait = st.last + o.gap - o.now();
    if (wait > 0) await o.sleep(wait);
    st.last = o.now();
    const p = new URLSearchParams(Object.assign({ tool: o.tool }, o.email ? { email: o.email } : {}, params));
    const res = method === 'POST'
      ? await o.fetch(HOST, { method: 'POST', headers: { 'Content-Type': 'application/x-www-form-urlencoded' }, body: p.toString() })
      : await o.fetch(HOST + '?' + p.toString());
    if (!res.ok) throw new Error('NCBI answered with an error (' + res.status + '). Try again in a few minutes.');
    return res.text();
  }

  // What to search for, checked before anything is sent.
  function clean(q) {
    const program = PROGRAMS.has(q.program) ? q.program : 'blastn';
    const database = DATABASES.has(q.database) ? q.database : (program === 'blastn' || program === 'tblastn' || program === 'tblastx' ? 'core_nt' : 'nr');
    const seq = String(q.seq || '').replace(/[^A-Za-z*-]/g, '').toUpperCase();
    if (seq.length < 7) throw new Error('The sequence is too short to search.');
    if (seq.length > 500000) throw new Error('The sequence is too long to send (limit 500,000 bases).');
    return { program, database, seq, megablast: program === 'blastn' && q.megablast !== false, hits: Math.max(1, Math.min(100, Number(q.hits) || 20)) };
  }

  async function submit(q) {
    const c = clean(q);
    const params = { CMD: 'Put', PROGRAM: c.program, DATABASE: c.database, QUERY: c.seq, HITLIST_SIZE: String(c.hits) };
    if (c.megablast) params.MEGABLAST = 'on';
    if (c.seq.length < 30 && c.program === 'blastn') { params.WORD_SIZE = '7'; params.EXPECT = '1000'; delete params.MEGABLAST; }
    const text = await request('POST', params);
    const rid = (/RID\s*=\s*(\S+)/.exec(text) || [])[1], rtoe = Number((/RTOE\s*=\s*(\d+)/.exec(text) || [])[1]) || 0;
    if (!rid) throw new Error('NCBI did not accept the search.');
    return { rid, rtoe, query: c };
  }

  async function status(rid) {
    const text = await request('GET', { CMD: 'Get', FORMAT_OBJECT: 'SearchInfo', RID: rid });
    const st = (/Status=(\w+)/.exec(text) || [])[1] || 'UNKNOWN';
    return { status: st, hits: /ThereAreHits=yes/.test(text) };
  }

  async function fetchResults(rid) {
    const text = await request('GET', { CMD: 'Get', RID: rid, FORMAT_TYPE: 'JSON2_S' });
    let data;
    try { data = JSON.parse(text); } catch (_) { throw new Error('NCBI sent results in a form CloneBio could not read.'); }
    return parseResults(data);
  }

  // Runs a whole search: send it, wait, collect the hits. `progress({ stage, rid, seconds })` is called along the way;
  // `cancelled()` is checked between waits.
  async function run(q, progress, cancelled) {
    const say = (stage, extra) => progress && progress(Object.assign({ stage }, extra));
    say('sending');
    const job = await submit(q);
    const started = o.now();
    say('waiting', { rid: job.rid, seconds: 0 });
    await o.sleep(Math.max(o.firstWait, Math.min(job.rtoe * 1000, 120000)));
    for (;;) {
      if (cancelled && cancelled()) throw new Error('Cancelled.');
      if (o.now() - started > o.maxWait) throw new Error('NCBI took too long. Try again later; the search was ' + job.rid + '.');
      const s = await status(job.rid);
      if (s.status === 'READY') {
        if (!s.hits) return { rid: job.rid, query: job.query, hits: [], none: true };
        say('reading', { rid: job.rid });
        const r = await fetchResults(job.rid);
        return Object.assign({ rid: job.rid, query: job.query }, r);
      }
      if (s.status === 'FAILED' || s.status === 'UNKNOWN') throw new Error('NCBI could not run this search (' + s.status.toLowerCase() + ').');
      say('waiting', { rid: job.rid, seconds: Math.round((o.now() - started) / 1000) });
      await o.sleep(o.poll);
    }
  }

  return { submit, status, fetchResults, run, clean };
}

// NCBI's single-file JSON: BlastOutput2[0].report.results.search with a list of hits, each with alignments (hsps).
function parseResults(data) {
  const out2 = data && data.BlastOutput2 && data.BlastOutput2[0], report = out2 && out2.report, search = report && report.results && report.results.search;
  if (!search) throw new Error('NCBI sent results in a form CloneBio could not read.');
  const hits = (search.hits || []).map(h => {
    const d = (h.description && h.description[0]) || {};
    return {
      accession: d.accession || d.id || '', title: d.title || '', organism: d.sciname || '', taxid: d.taxid || null, length: h.len || 0,
      hsps: (h.hsps || []).map(x => ({
        bits: x.bit_score, score: x.score, evalue: x.evalue, identity: x.identity, positive: x.positive, gaps: x.gaps || 0, length: x.align_len,
        queryFrom: x.query_from, queryTo: x.query_to, hitFrom: x.hit_from, hitTo: x.hit_to,
        strand: x.hit_strand === 'Minus' || x.query_strand === 'Minus' ? '-' : '+', qseq: x.qseq || '', hseq: x.hseq || '', midline: x.midline || ''
      }))
    };
  });
  return { queryLength: search.query_len || 0, hits, program: report.program || '', database: (report.search_target && report.search_target.db) || '' };
}

module.exports = { create, parseResults, PROGRAMS, DATABASES };
