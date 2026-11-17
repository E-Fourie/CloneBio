// The inventory of a folder (Wave 2 slice C, L5): reads each sequence file of an open folder once, in this process, and returns small entries made by
// core/inventory.js. It keeps nothing on disk, does not add files to the recent list, and does not change a byte of any file.
//
//   const inv = create({ folderSvc, readFile });
//   await inv.run(rootId, { limit: 3000 }) -> { entries, scanned, unreadable: [{ rel, why }], capped, limit }
const fs = require('node:fs/promises');
const formats = require('../app/js/core/formats.js');
const inventory = require('../app/js/core/inventory.js');

const DEFAULT_LIMIT = 3000, MAX_BYTES = 20 * 1024 * 1024;
const SEQ = /\.(gbk|gb|gp|gbff|genbank|fa|fas|fasta|fna|faa|prot|protein|embl|ddbj|gff3|gff)$/i;

function create(deps) {
  const folderSvc = deps.folderSvc, readFile = deps.readFile || (p => fs.readFile(p));
  // every sequence file below the folder, paged, directories first-in-first-out, up to the limit
  async function files(rootId, limit) {
    const out = [], queue = [''];
    let capped = false;
    while (queue.length && !capped) {
      const dir = queue.shift();
      let cursor = null;
      do {
        const r = await folderSvc.listDir(rootId, dir, cursor);
        if (!r || r.error) break;
        for (const e of r.entries) {
          if (e.kind === 'dir') queue.push(e.rel);
          else if (SEQ.test(e.name)) { if (out.length >= limit) { capped = true; break; } out.push(e); }
        }
        cursor = capped ? null : r.next;
      } while (cursor);
    }
    return { list: out, capped };
  }
  async function run(rootId, opts) {
    const limit = Math.max(1, Math.min(20000, Number(opts && opts.limit) || DEFAULT_LIMIT)), { list, capped } = await files(String(rootId), limit);
    const entries = [], unreadable = [];
    for (const f of list) {
      const abs = folderSvc.resolve(String(rootId), f.rel);
      if (!abs) { unreadable.push({ rel: f.rel, why: 'not inside the open folder' }); continue; }
      if (f.cloudOnly) { unreadable.push({ rel: f.rel, why: 'stored online only; not downloaded for the inventory' }); continue; }
      if (f.size > MAX_BYTES) { unreadable.push({ rel: f.rel, why: 'larger than ' + (MAX_BYTES / 1048576) + ' MB' }); continue; }
      try {
        const r = formats.parse(f.name, new Uint8Array(await readFile(abs)));
        if (!r.docs.length) { unreadable.push({ rel: f.rel, why: 'no sequence record found' }); continue; }
        const e = inventory.entry(r.docs[0], { rel: f.rel });
        if (r.docs.length > 1) e.notes = (e.notes ? e.notes + ' | ' : '') + 'file holds ' + r.docs.length + ' records; the first is listed';
        entries.push(e);
      } catch (err) { unreadable.push({ rel: f.rel, why: String(err && err.message || err).slice(0, 120) }); }
    }
    return { entries, scanned: list.length, unreadable, capped, limit };
  }
  return { run, files };
}
module.exports = { create, DEFAULT_LIMIT };
