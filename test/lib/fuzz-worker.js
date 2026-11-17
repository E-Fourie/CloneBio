// Worker thread for the parser fuzzer (Wave 0 spec 03, section 10). Runs one target on bytes and reports what happened.
// It has resource limits set by the parent, so a runaway allocation kills this thread and not the test run.
'use strict';
const { parentPort, isMainThread } = require('node:worker_threads');

if (!isMainThread) {
  const path = require('node:path');
  const fs = require('node:fs');
  const os = require('node:os');
  const core = n => require(path.join(__dirname, '..', '..', 'app', 'js', 'core', n));
  const targets = {
    'formats-text': b => core('formats.js').parse('fuzz.gb', b),
    'formats-fasta': b => core('formats.js').parse('fuzz.fa', b),
    'formats-embl': b => core('formats.js').parse('fuzz.embl', b),
    'formats-gff3': b => core('formats.js').parse('fuzz.gff3', b),
    'reader-gtf': b => core('readers.js').parseGtf(Buffer.from(b).toString('latin1')),
    'reader-bed': b => core('readers.js').parseBed(Buffer.from(b).toString('latin1')),
    'reader-vcf': b => core('readers.js').parseVcf(Buffer.from(b).toString('latin1')),
    'reader-fastq': b => { const R = core('readers.js'); R.parseFastq(Buffer.from(b).toString('latin1')); return R.fastqSummary(Buffer.from(b).toString('latin1')); },
    'abif': b => core('abif.js').parse(b),
    'location': b => { const t = Buffer.from(b).toString('latin1'); return core('formats.js').parseLocation(t.slice(0, 400), 1000); },
    'enzyme-list': b => core('enzymelists.js').parse(Buffer.from(b).toString('latin1')),
    'gel-sizes': b => core('gel.js').parseSizes(Buffer.from(b).toString('latin1')),
    'bam-header': b => {
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-fuzz-'));
      try { const f = path.join(dir, 'x.bam'); fs.writeFileSync(f, b); return require(path.join(__dirname, '..', '..', 'electron', 'bam.js')).header(f); }
      finally { fs.rmSync(dir, { recursive: true, force: true }); }
    },
  };
  parentPort.on('message', m => {
    try {
      targets[m.target](new Uint8Array(m.bytes));
      parentPort.postMessage({ id: m.id, ok: true });
    } catch (e) {
      const isError = e instanceof Error;
      parentPort.postMessage({ id: m.id, ok: false, isError, name: isError ? e.name : typeof e, message: isError ? String(e.message) : String(e) });
    }
  });
}
module.exports = {};
