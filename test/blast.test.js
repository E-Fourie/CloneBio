const test = require('node:test');
const assert = require('node:assert');
const blast = require('../electron/blast.js');

// A pretend NCBI that records what it is sent.
function fake(script) {
  const calls = [];
  const fetch = async (url, init) => {
    calls.push({ url: String(url), body: init && init.body ? String(init.body) : '' });
    const text = script(calls[calls.length - 1], calls.length);
    return { ok: true, status: 200, text: async () => text };
  };
  return { calls, fetch };
}
const clock = () => { let t = 0; return { now: () => t, sleep: async ms => { t += ms; } }; };

test('a search is sent, polled, and read, and respects the pacing rules', async () => {
  const c = clock();
  const f = fake((call, n) => {
    if (call.body.includes('CMD=Put')) return '<!--QBlastInfoBegin\n RID = ABC123\n RTOE = 5\nQBlastInfoEnd-->';
    if (call.url.includes('SearchInfo')) return n < 4 ? 'Status=WAITING' : 'Status=READY\nThereAreHits=yes';
    return JSON.stringify({ BlastOutput2: [{ report: { program: 'blastn', search_target: { db: 'core_nt' }, results: { search: { query_len: 10, hits: [{ len: 99, description: [{ accession: 'X1', title: 'a thing', sciname: 'Homo sapiens' }], hsps: [{ bit_score: 20, evalue: 1e-5, identity: 10, align_len: 10, query_from: 1, query_to: 10, hit_from: 3, hit_to: 12, qseq: 'ACGT', hseq: 'ACGT', midline: '||||' }] }] } } } }] });
  });
  const stamps = [];
  const client = blast.create({ fetch: async (u, i) => { stamps.push(c.now()); return f.fetch(u, i); }, now: c.now, sleep: c.sleep });
  const r = await client.run({ seq: 'ATGCATGCATGC', program: 'blastn' }, null, () => false);
  assert.strictEqual(r.rid, 'ABC123');
  assert.strictEqual(r.hits[0].accession, 'X1');
  assert.strictEqual(r.hits[0].hsps[0].identity, 10);
  assert.ok(f.calls[0].body.includes('tool=CloneBio'));
  assert.ok(!f.calls[0].body.includes('email'));
  for (let i = 1; i < stamps.length; i++) assert.ok(stamps[i] - stamps[i - 1] >= 10000, 'requests at least 10 s apart');
  const polls = stamps.slice(1, -1);
  for (let i = 1; i < polls.length; i++) assert.ok(polls[i] - polls[i - 1] >= 60000, 'polls at least a minute apart');
});

test('bad input is refused before anything is sent', async () => {
  const f = fake(() => '');
  const client = blast.create({ fetch: f.fetch });
  await assert.rejects(client.run({ seq: 'AC' }), /too short/);
  assert.strictEqual(f.calls.length, 0);
});

test('only known programs and databases are sent', () => {
  const c = blast.create({}).clean({ seq: 'ATGCATGCATGC', program: 'evil', database: '../x' });
  assert.strictEqual(c.program, 'blastn');
  assert.strictEqual(c.database, 'core_nt');
});

test('a failed search is reported', async () => {
  const c = clock();
  const f = fake(call => (call.body.includes('CMD=Put') ? 'RID = Z\nRTOE = 1' : 'Status=FAILED'));
  await assert.rejects(blast.create({ fetch: f.fetch, now: c.now, sleep: c.sleep }).run({ seq: 'ATGCATGCATGC' }), /could not run/);
});

test('a contact email is sent only when one is given', async () => {
  const c = clock();
  const f = fake(call => (call.body.includes('CMD=Put') ? 'RID = Z\nRTOE = 1' : 'Status=READY\nThereAreHits=no'));
  const r = await blast.create({ fetch: f.fetch, now: c.now, sleep: c.sleep, email: 'a@b.org' }).run({ seq: 'ATGCATGCATGC' });
  assert.ok(f.calls[0].body.includes('email=a%40b.org'));
  assert.strictEqual(r.none, true);
});
