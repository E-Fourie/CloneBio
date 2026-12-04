// What to do when a file about to be saved carries the same identifier as another file (a copy made in the file manager). Neither file is
// changed, renamed or removed by this: the person is asked only when nothing says which one is the original, and a copy that is saved
// then gets an identifier of its own (see store/identity.js for the rules).
//
//   const host = create({ folders, ask(message, detail, buttons) -> Promise<index>, anchorOf(id) -> { rootId, rel } | null, hasRecords(id) -> bool });
//   host.check({ path, id }) -> Promise<{ decision: 'keep' | 'new' | 'cancel', copyAttachments, others: [name] }>
const fs = require('node:fs');
const path = require('node:path');
const identity = require('../app/js/store/identity.js');

// realpathSync.native, not realpathSync: the JavaScript resolver and the operating system's disagree on Windows (the system one
// turns a short 8.3 component such as RUNNER~1 into its long name). A path resolved by one is compared with, or keyed against,
// paths resolved by the other, node:fs/promises' realpath among them, which is the system one.
const real = p => { try { return fs.realpathSync.native(p); } catch (_) { return p; } };

function create(o) {
  async function check(q) {
    const file = q && typeof q.path === 'string' ? q.path : null, id = q && typeof q.id === 'string' ? q.id : null;
    if (!file || !id) return { decision: 'keep', others: [] };
    const me = real(path.resolve(file));
    const all = o.folders.entriesWithId(id);
    const others = all.filter(x => x.real !== me);
    if (!others.length) return { decision: 'keep', others: [] };
    const self = all.find(x => x.real === me) || { rootId: null, rel: null, real: me, ft: Number.MAX_SAFE_INTEGER };     // a file nothing has listed yet came after the ones that are
    const keyOf = x => (x.rootId ? x.rootId + ':' + x.rel : 'file:' + x.real);
    const entries = [self].concat(others).map(x => ({ key: keyOf(x), ft: x.ft, x }));
    const a = o.anchorOf ? o.anchorOf(id) : null;
    const r = identity.resolveDuplicates(entries, a ? { key: a.rootId + ':' + a.rel } : null);
    const names = others.map(x => path.basename(x.real));
    const name = path.basename(me);
    const quoted = names.length === 1 ? '"' + names[0] + '"' : names.length + ' other files';
    if (r.status === 'resolved' && r.original && r.original.x === self) return { decision: 'keep', others: names };
    if (r.status === 'resolved') {
      const withRecords = !!(o.hasRecords && o.hasRecords(id));
      const buttons = ['Cancel', 'Save with a new identifier'].concat(withRecords ? ['Save with a new identifier and copy the attachments'] : []);
      const i = await o.ask('"' + name + '" has the same identifier as ' + quoted + '.', 'It looks like a copy. If you go on, it gets an identifier of its own and the two files stay separate; notes and attachments stay with the original' + (withRecords ? ', unless you choose to copy them' : '') + '. Nothing in either file has been changed so far.', buttons);
      if (i === 1 || i === 2) return { decision: 'new', copyAttachments: i === 2, others: names };
      return { decision: 'cancel', others: names };
    }
    const i = await o.ask('"' + name + '" and ' + quoted + ' carry the same identifier. Which is the original?', 'Nothing says which was made first. Nothing in either file has been changed. If this one is a copy, it gets an identifier of its own when it is saved.', ['Cancel', 'This one is the original', 'This one is a copy']);
    if (i === 1) return { decision: 'keep', others: names };
    if (i === 2) return { decision: 'new', copyAttachments: false, others: names };
    return { decision: 'cancel', others: names };
  }
  return { check };
}

module.exports = { create };
