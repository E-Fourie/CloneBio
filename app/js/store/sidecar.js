// The hidden .clonebio folder that sits beside a person's sequence files and holds what a sequence file cannot: attachments (gel photographs,
// sequencing traces), notes and records of runs. This file is the pure part: what the records look like, how they are written as text,
// how untrusted text is read back, and how a report of what is inside is put together. Nothing here touches a disk.
//
//   canonical(value) -> text                 sorted keys, two-space indent, LF, one final newline: the same record is always the same bytes
//   parseStrict(text) -> value               JSON that refuses duplicate keys and the names __proto__, constructor and prototype
//   readRecord(text, kind) -> { record, problem, newer }   a record read from a file, type-checked; `newer` when its schema is newer than this version
//   validate(record) -> [problem text]       what is wrong with a record (an empty list: nothing)
//   newAttachment / newNote / newRun / newAnchor(fields) -> record
//   ownerMatches(owner, who)                 does a record belong to the sequence { id, sha256 }? An identifier is compared by itself; a file
//                                            with no identifier (FASTA, plain text) is known by its content hash only
//   isRecordName(name), recordRel(kind, id), objectRel(sha256), README_TEXT, GITIGNORE_TEXT, sidecarInfo(fields)
//   buildReport(facts) -> { lines, counts, orphans, problems }
(function (root, factory) {
  const node = typeof module === 'object' && module.exports;
  const api = factory(node ? require('../core/ids.js') : root.CloneBio.ids, node ? require('../core/pathrules.js') : root.CloneBio.pathrules);
  if (node) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).sidecar = api;
})(typeof self !== 'undefined' ? self : this, function (ids, rules) {
  const SCHEMA = 1;
  const KINDS = ['attachment', 'note', 'run', 'anchor', 'version', 'history'];
  const TOOLS = ['gel', 'alignment', 'cloning', 'pcr', 'digest', 'assembly'];
  const LIMITS = { record: 1024 * 1024, note: 1024 * 1024, attachment: 256 * 1024 * 1024, label: 200, historyOps: 2000 };
  const HEX64 = /^[0-9a-f]{64}$/;
  const FORBIDDEN = new Set(['__proto__', 'constructor', 'prototype']);

  // ── text out ──
  function canonical(value) {
    const out = (v, indent) => {
      if (v === null || typeof v !== 'object') { if (v === undefined) throw new Error('A record cannot hold undefined.'); return JSON.stringify(v); }
      const pad = indent + '  ';
      if (Array.isArray(v)) return v.length ? '[\n' + v.map(x => pad + out(x, pad)).join(',\n') + '\n' + indent + ']' : '[]';
      const keys = Object.keys(v).filter(k => v[k] !== undefined).sort();
      return keys.length ? '{\n' + keys.map(k => pad + JSON.stringify(k) + ': ' + out(v[k], pad)).join(',\n') + '\n' + indent + '}' : '{}';
    };
    return out(value, '') + '\n';
  }

  // ── text in: a small JSON reader that does not accept what a hostile file could use ──
  function parseStrict(text) {
    let i = 0;
    const s = String(text);
    const fail = m => { throw new Error('Not a valid record: ' + m); };
    const ws = () => { while (i < s.length && ' \t\n\r'.includes(s[i])) i++; };
    function str() {
      if (s[i] !== '"') fail('a name or text was expected');
      let j = i + 1, out = '';
      for (;;) {
        if (j >= s.length) fail('text is not closed');
        const c = s[j];
        if (c === '"') { i = j + 1; return out; }
        if (c < ' ') fail('a control character in text');
        if (c === '\\') {
          const e = s[j + 1];
          const map = { '"': '"', '\\': '\\', '/': '/', b: '\b', f: '\f', n: '\n', r: '\r', t: '\t' };
          if (e === 'u') { const h = s.slice(j + 2, j + 6); if (!/^[0-9a-fA-F]{4}$/.test(h)) fail('a bad escape'); out += String.fromCharCode(parseInt(h, 16)); j += 6; continue; }
          if (!(e in map)) fail('a bad escape');
          out += map[e]; j += 2; continue;
        }
        out += c; j++;
      }
    }
    function value(depth) {
      if (depth > 32) fail('nested too deeply');
      ws();
      const c = s[i];
      if (c === '{') {
        i++; const o = {}; ws();
        if (s[i] === '}') { i++; return o; }
        for (;;) {
          ws(); const k = str();
          if (FORBIDDEN.has(k)) fail('the name ' + k + ' is not allowed');
          if (Object.prototype.hasOwnProperty.call(o, k)) fail('the name ' + k + ' appears twice');
          ws(); if (s[i] !== ':') fail('a colon was expected'); i++;
          o[k] = value(depth + 1); ws();
          if (s[i] === ',') { i++; continue; }
          if (s[i] === '}') { i++; return o; }
          fail('a comma or } was expected');
        }
      }
      if (c === '[') {
        i++; const a = []; ws();
        if (s[i] === ']') { i++; return a; }
        for (;;) {
          a.push(value(depth + 1)); ws();
          if (s[i] === ',') { i++; continue; }
          if (s[i] === ']') { i++; return a; }
          fail('a comma or ] was expected');
        }
      }
      if (c === '"') return str();
      const m = /^(?:true|false|null|-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?)/.exec(s.slice(i, i + 40));
      if (!m) fail('unexpected text');
      i += m[0].length;
      return JSON.parse(m[0]);
    }
    const v = value(0); ws();
    if (i < s.length) fail('text after the end');
    return v;
  }

  // ── what a record must look like ──
  const isObj = v => !!v && typeof v === 'object' && !Array.isArray(v);
  // one step of the operation log: { id, kind, label, at (ms), selBefore, selAfter, patch: { seq: null | { at, del, ins }, set: { key: [old, new] } } }.
  // The text of a step is only ever applied to the document by oplog.applyPatch, which checks that it fits; here the shape is checked.
  const STEP_KEY = /^[A-Za-z][A-Za-z0-9_]{0,40}$/;
  const historyStepOk = s => isObj(s) && Number.isInteger(s.id) && s.id > 0 && typeof s.label === 'string' && s.label.length <= 400 && typeof s.kind === 'string' && s.kind.length <= 40 &&
    Number.isFinite(s.at) && isObj(s.patch) && isObj(s.patch.set) && Object.keys(s.patch).every(k => k === 'seq' || k === 'set') &&
    (s.patch.seq === null || (isObj(s.patch.seq) && Number.isInteger(s.patch.seq.at) && s.patch.seq.at >= 0 && typeof s.patch.seq.del === 'string' && typeof s.patch.seq.ins === 'string')) &&
    Object.keys(s.patch.set).every(k => STEP_KEY.test(k) && k !== 'seq' && Array.isArray(s.patch.set[k]) && s.patch.set[k].length === 2);
  const isIso = v => typeof v === 'string' && /^\d{4}-\d{2}-\d{2}T[\d:.]+Z$/.test(v);
  const isId = v => typeof v === 'string' && !!ids.normalise(v);
  const isLabel = v => typeof v === 'string' && v.length <= LIMITS.label && !/[\u0000-\u001f]/.test(v);
  function ownerProblems(o) {
    if (!isObj(o)) return ['the owner is missing'];
    const hasId = o.id !== undefined, hasPath = o.path !== undefined || o.sha256 !== undefined;
    if (hasId && hasPath) return ['the owner is named two ways'];
    if (hasId) return isId(o.id) ? [] : ['the owner\'s identifier is not one'];
    if (hasPath) return (typeof o.path === 'string' && rules.checkRel(o.path) && o.path !== '' && typeof o.sha256 === 'string' && HEX64.test(o.sha256)) ? [] : ['the owner\'s file is not named properly'];
    return ['the owner is missing'];
  }
  function validate(r) {
    const p = [];
    if (!isObj(r)) return ['not a record'];
    if (!KINDS.includes(r.kind)) p.push('an unknown kind of record');
    if (!Number.isInteger(r.schema)) p.push('no schema number');
    if (!isId(r.id)) p.push('no identifier');
    if (r.kind === 'attachment') {
      p.push(...ownerProblems(r.owner));
      if (!isLabel(r.label)) p.push('a bad label');
      if (typeof r.fileName !== 'string' || !r.fileName || r.fileName.length > 255 || /[\\/\u0000]/.test(r.fileName)) p.push('a bad file name');
      if (typeof r.mime !== 'string') p.push('no file type');
      if (!Number.isInteger(r.size) || r.size < 0 || r.size > LIMITS.attachment) p.push('a bad size');
      if (typeof r.sha256 !== 'string' || !HEX64.test(r.sha256)) p.push('a bad content hash');
      if (!isIso(r.created)) p.push('no time');
    } else if (r.kind === 'note') {
      p.push(...ownerProblems(r.owner));
      if (!isLabel(r.label)) p.push('a bad label');
      if (typeof r.text !== 'string' || r.text.length > LIMITS.note) p.push('bad text');
      if (!isIso(r.created) || !isIso(r.modified)) p.push('no time');
    } else if (r.kind === 'run') {
      if (!TOOLS.includes(r.tool)) p.push('an unknown tool');
      if (!Array.isArray(r.inputs) || !r.inputs.every(x => isObj(x) && isId(x.id) && (x.sha256 === undefined || HEX64.test(String(x.sha256))))) p.push('bad inputs');
      if (!isObj(r.params) || !isObj(r.result)) p.push('bad parameters or result');
      if (!Array.isArray(r.attachments) || !r.attachments.every(isId)) p.push('bad attachments');
      if (!isIso(r.created)) p.push('no time');
    } else if (r.kind === 'version') {
      // a named version of a sequence: its text is stored as an object by hash, like an attachment
      p.push(...ownerProblems(r.owner));
      if (!isLabel(r.name) || !r.name.trim()) p.push('a bad name');
      if (r.note !== undefined && (typeof r.note !== 'string' || r.note.length > LIMITS.note)) p.push('a bad note');
      if (typeof r.format !== 'string') p.push('no format');
      if (!Number.isInteger(r.size) || r.size < 0 || r.size > LIMITS.attachment) p.push('a bad size');
      if (typeof r.sha256 !== 'string' || !HEX64.test(r.sha256)) p.push('a bad content hash');
      if (!isIso(r.created)) p.push('no time');
    } else if (r.kind === 'history') {
      // the operation log of a sequence (core/oplog.js): the steps that can still be walked, and how many of them are in force
      p.push(...ownerProblems(r.owner));
      const ops = r.ops;
      if (!Array.isArray(ops) || ops.length > LIMITS.historyOps) p.push('a bad list of steps');
      else if (!ops.every(historyStepOk)) p.push('a step that is not one');
      if (!Number.isInteger(r.at) || r.at < 0 || !Array.isArray(ops) || r.at > ops.length) p.push('a bad position in the history');
      if (r.seqSha256 !== undefined && !(typeof r.seqSha256 === 'string' && HEX64.test(r.seqSha256))) p.push('a bad sequence hash');
      if (!isIso(r.created) || !isIso(r.modified)) p.push('no time');
    } else if (r.kind === 'anchor') {
      if (typeof r.lastRelPath !== 'string' || !rules.checkRel(r.lastRelPath) || r.lastRelPath === '') p.push('a bad last path');
      if (typeof r.lastSha256 !== 'string' || !HEX64.test(r.lastSha256)) p.push('a bad hash');
      if (!isLabel(r.label)) p.push('a bad label');
      if (!isIso(r.firstSeen)) p.push('no time');
    }
    return p;
  }

  // text -> { record } | { problem } ; a record with a newer schema is returned as it is, marked `newer`, and must never be rewritten
  function readRecord(text, kind) {
    if (typeof text !== 'string' || text.length > LIMITS.record) return { problem: 'It is too big to be a record.' };
    let r;
    try { r = parseStrict(text); } catch (e) { return { problem: e.message }; }
    if (isObj(r) && Number.isInteger(r.schema) && r.schema > SCHEMA) return { record: r, newer: true };
    const bad = validate(r);
    if (bad.length) return { problem: 'Not a valid record: ' + bad[0] + '.' };
    if (kind && r.kind !== kind) return { problem: 'It is in the wrong folder for its kind.' };
    return { record: r };
  }

  const base = (kind, id) => ({ kind, schema: SCHEMA, id });
  const newAttachment = f => Object.assign(base('attachment', f.id), { owner: f.owner, label: f.label, fileName: f.fileName, mime: f.mime, size: f.size, sha256: f.sha256, created: f.created });
  const newNote = f => Object.assign(base('note', f.id), { owner: f.owner, label: f.label, text: f.text, created: f.created, modified: f.modified || f.created });
  const newVersion = f => Object.assign(base('version', f.id), { owner: f.owner, name: f.name, note: f.note || undefined, format: f.format || 'genbank', size: f.size, sha256: f.sha256, length: f.length, features: f.features, created: f.created });
  const newHistory = f => Object.assign(base('history', f.id), { owner: f.owner, ops: f.ops, at: f.at, seqSha256: f.seqSha256 || undefined, created: f.created, modified: f.modified || f.created });
  const newRun = f => Object.assign(base('run', f.id), { tool: f.tool, inputs: f.inputs || [], params: f.params || {}, result: f.result || {}, attachments: f.attachments || [], created: f.created });
  const newAnchor = f => Object.assign(base('anchor', f.id), { lastRelPath: f.lastRelPath, lastSha256: f.lastSha256, label: f.label, firstSeen: f.firstSeen });

  // the sequence a record belongs to: { id, sha256 } is who is asking (sha256 of the file's bytes, known for any file)
  function ownerMatches(owner, who) {
    if (!isObj(owner) || !who) return false;
    if (owner.id !== undefined) return !!who.id && String(owner.id).toLowerCase() === String(who.id).toLowerCase();
    return !who.id && typeof owner.sha256 === 'string' && owner.sha256 === who.sha256;
  }

  // ── names inside the folder: lower-case hex and dashes only, so no system's naming rules can get in the way ──
  const RECORD_NAME = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\.json$/;
  const isRecordName = name => RECORD_NAME.test(String(name));
  const recordRel = (kind, id) => 'records/' + kind + '/' + id + '.json';
  const objectRel = sha => 'objects/' + sha.slice(0, 2) + '/' + sha;

  const README_TEXT = [
    'This is CloneBio\'s hidden folder for the files beside it.',
    '',
    'Your sequence files are in the folder above, exactly as you made them. This folder holds the things a sequence file cannot hold:',
    'gel photographs and other attachments, notes, named versions of a sequence, saved histories (the steps of the History tab), and records of runs. It was made the first time you attached something,\n'  +
    'wrote a note or saved a named version.',
    '',
    'What is safe to delete',
    '  cache/ and tmp/   always. They only make CloneBio faster, and are made again when needed.',
    '  records/ and objects/   these are your notes, attachments, named versions and run records. Deleting them loses those and nothing else;',
    '                          your sequence files are never changed by it. CloneBio can list what is in here (File > Sidecar Report).',
    '',
    'Moving or copying',
    '  Copy the whole folder with your sequences and everything stays tied to the right sequences, because records point at a',
    '  sequence by its identifier (kept inside the sequence file), not by where it is stored.',
    '',
    'Sharing and version control',
    '  Each item is its own small file, so a sync program or git can merge them without trouble. cache/ and tmp/ are best left out',
    '  of syncing (a .gitignore for that is already here).',
    ''
  ].join('\n');
  const GITIGNORE_TEXT = 'cache/\ntmp/\n';
  const sidecarInfo = f => ({ kind: 'sidecar', schema: SCHEMA, sidecarId: f.sidecarId, created: f.created, minReaderSchema: 1, space: f.space || {} });

  // ── the report ──
  // facts: { records: [{ record, file }], strays: [name], problems: [{ file, text }], objects: { count, bytes }, missingObjects: [sha], isLive(owner) -> bool }
  function buildReport(f) {
    const counts = { attachment: 0, note: 0, run: 0, anchor: 0, version: 0, history: 0 };
    const orphans = [];
    for (const { record, file } of f.records) {
      if (record.newer) continue;
      counts[record.kind] = (counts[record.kind] || 0) + 1;
      if (record.kind === 'anchor') { if (f.isLive && !f.isLive({ id: record.id })) orphans.push({ file, why: 'the sequence "' + (record.label || record.id) + '" is not in any folder CloneBio knows' }); }
      else if (record.kind !== 'run' && record.owner && f.isLive && !f.isLive(record.owner)) orphans.push({ file, why: 'its sequence is not in any folder CloneBio knows' + (record.owner.path ? ' (a file with no identifier that changed or moved)' : '') });
    }
    const lines = [];
    const n = (c, one, many) => c + ' ' + (c === 1 ? one : many);
    lines.push(n(counts.attachment, 'attachment', 'attachments') + ' (' + (f.objects ? f.objects.count : 0) + ' stored ' + ((f.objects ? f.objects.count : 0) === 1 ? 'file' : 'files') + ', ' + bytesText(f.objects ? f.objects.bytes : 0) + ')');
    lines.push(n(counts.note, 'note', 'notes'));
    lines.push(n(counts.run, 'run record', 'run records'));
    if (counts.version) lines.push(n(counts.version, 'named version', 'named versions'));
    if (counts.history) lines.push(n(counts.history, 'saved history', 'saved histories') + ' (the steps of the History tab, kept so undo can come back)');
    if (counts.anchor) lines.push(n(counts.anchor, 'place marker', 'place markers') + ' (where a sequence with notes was last seen)');
    if (orphans.length) lines.push(n(orphans.length, 'item whose sequence is gone', 'items whose sequence is gone') + ' (kept; removing them is a separate step)');
    if (f.strays && f.strays.length) lines.push(n(f.strays.length, 'file that is not a record', 'files that are not records') + ' (kept and never read): ' + f.strays.slice(0, 3).join(', ') + (f.strays.length > 3 ? '…' : ''));
    const problems = (f.problems || []).slice();
    for (const sha of f.missingObjects || []) problems.push({ file: sha.slice(0, 12), text: 'an attached file is missing' });
    for (const p of problems.slice(0, 6)) lines.push('Problem: ' + p.file + ': ' + p.text);
    if (problems.length > 6) lines.push('… and ' + (problems.length - 6) + ' more problems');
    return { lines, counts, orphans, problems };
  }
  function bytesText(b) { return b < 1024 ? b + ' bytes' : b < 1048576 ? (b / 1024).toFixed(1) + ' KB' : (b / 1048576).toFixed(1) + ' MB'; }

  return { SCHEMA, KINDS, TOOLS, LIMITS, canonical, parseStrict, validate, readRecord, newAttachment, newNote, newVersion, newHistory, newRun, newAnchor, ownerMatches, isRecordName, recordRel, objectRel, README_TEXT, GITIGNORE_TEXT, sidecarInfo, buildReport, bytesText };
});
