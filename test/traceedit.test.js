// Editing base calls with a recorded change log (Wave 2 slice C, Q6).
const test = require('node:test');
const assert = require('node:assert');
const Q = require('../app/js/core/trace-qc.js');
const { make } = require('./helpers/synthtrace.js');

const SEQ = 'ACGTACGTAC';             // 10 bases at scan positions 10, 20 ... 100
const fresh = () => make(SEQ, {});

test('Q6.1 the trace given is never changed; the log is numbered, frozen and append-only', () => {
  const t = fresh(), before = JSON.stringify([t.bases, t.quality, t.peaks, t.traces]);
  const ed = Q.createEditor(t);
  const e1 = ed.set(2, 'T', 'miscall', '2026-11-17T09:00:00Z'), e2 = ed.set(4, 'n');
  assert.strictEqual(JSON.stringify([t.bases, t.quality, t.peaks, t.traces]), before);
  assert.deepStrictEqual([e1.n, e2.n], [1, 2]); assert.ok(Object.isFrozen(e1));
  assert.deepStrictEqual({ op: e1.op, index: e1.index, was: e1.was, now: e1.now, reason: e1.reason, at: e1.at }, { op: 'set', index: 3, was: 'G', now: 'T', reason: 'miscall', at: '2026-11-17T09:00:00Z' });
  assert.strictEqual(e1.qualityBefore, 40); assert.strictEqual(e2.now, 'N'); assert.strictEqual(e2.at, null);
  const log = ed.log(); log.pop(); log.push({ fake: true }); assert.strictEqual(ed.log().length, 2, 'the copy handed out cannot change the log');
  assert.strictEqual(typeof ed.clear, 'undefined'); assert.strictEqual(typeof ed.removeLogEntry, 'undefined');
});
test('Q6.2 an edited base has quality 0 and is marked; the channels are untouched; an insert sits between its neighbours', () => {
  const t = fresh(), ed = Q.createEditor(t);
  ed.set(2, 'T'); let c = ed.current();
  assert.strictEqual(c.bases, 'ACTTACGTAC'); assert.strictEqual(c.quality[2], 0); assert.strictEqual(c.edited[2], true); assert.strictEqual(c.quality[3], 40); assert.strictEqual(c.traces, t.traces);
  ed.insert(5, 'G', 'missed base'); c = ed.current();
  // base 5 (index 4) is at 50 and base 6 (index 5) at 60: the new one goes to 55
  assert.strictEqual(c.bases, 'ACTTAGCGTAC'); assert.strictEqual(c.peaks[5], 55); assert.strictEqual(c.quality[5], 0); assert.strictEqual(c.edited[5], true); assert.strictEqual(c.origIndex[5], -1); assert.strictEqual(c.origIndex[6], 5);
  ed.insert(0, 'A'); assert.strictEqual(ed.current().peaks[0], 0, 'before the first base, one spacing earlier but not below 0'); // first peak is at 10 and the spacing 10
  ed.insert(ed.current().bases.length, 'C'); const end = ed.current(); assert.strictEqual(end.peaks[end.peaks.length - 1], end.peaks[end.peaks.length - 2] + 10);
});
test('Q6.1 remove, bad input and no change are refused with a code', () => {
  const ed = Q.createEditor(fresh());
  assert.throws(() => ed.set(0, 'A'), e => e.code === 'NO_CHANGE'); assert.throws(() => ed.set(0, 'R'), e => e.code === 'BAD_BASE'); assert.throws(() => ed.set(99, 'A'), e => e.code === 'BAD_INDEX'); assert.throws(() => ed.set(-1, 'A'), e => e.code === 'BAD_INDEX');
  assert.throws(() => ed.insert(11, 'A'), e => e.code === 'BAD_INDEX'); assert.throws(() => ed.undo(), e => e.code === 'NOTHING_TO_UNDO'); assert.throws(() => ed.remove(10), e => e.code === 'BAD_INDEX');
  assert.throws(() => Q.createEditor({}), e => e.code === 'NOT_A_TRACE'); assert.throws(() => Q.createEditor({ bases: 'AC', quality: [1], peaks: [1, 2] }), e => e.code === 'NOT_A_TRACE');
  ed.remove(3); assert.strictEqual(ed.current().bases, 'ACGACGTAC'); assert.strictEqual(ed.current().peaks.length, 9);
  assert.strictEqual(ed.log().length, 1, 'the refused edits left no entry');
});
test('Q6.3 undo takes back the last change and adds an undo entry; the original is the calls as read; diff lists the differences', () => {
  const ed = Q.createEditor(fresh());
  ed.set(1, 'G'); ed.remove(4); ed.insert(0, 'T');
  assert.deepStrictEqual(ed.diff().map(d => d.kind + ':' + d.index + ':' + d.was + ':' + d.now), ['inserted:0::T', 'changed:2:C:G', 'removed:4:A:']);
  const u = ed.undo('2026-11-17T09:05:00Z'); assert.strictEqual(u.op, 'undo'); assert.strictEqual(u.undoes, 3); assert.strictEqual(ed.log().length, 4);
  assert.strictEqual(ed.current().bases, 'AGGTCGTAC'); assert.deepStrictEqual(ed.diff().map(d => d.kind), ['changed', 'removed']);
  ed.undo(); ed.undo(); assert.strictEqual(ed.current().bases, SEQ); assert.deepStrictEqual(ed.diff(), []); assert.strictEqual(ed.canUndo, false); assert.strictEqual(ed.log().length, 6);
  assert.strictEqual(ed.original().bases, SEQ); assert.deepStrictEqual(ed.original().quality, new Array(10).fill(40));
});
test('Q6.3 the log as text states the original length, the changes and the undone ones', () => {
  const ed = Q.createEditor(fresh()); ed.set(2, 'T', 'sharp T peak under the call', '2026-11-17T09:00:00Z'); ed.insert(5, 'G'); ed.undo();
  const text = ed.logText(), lines = text.split('\n');
  assert.match(lines[1], /Read as called: 10 bases\. Now: 10 bases\. Changes recorded: 2 \(1 undone\)/); assert.match(text, /1\. base 3 G -> T \(quality was 40\); reason: sharp T peak under the call \[2026-11-17T09:00:00Z\]/);
  assert.match(text, /2\. inserted G before base 6/); assert.match(text, /3\. undo of change 2/); assert.match(text, /four trace channels are the instrument's own/);
});
test('Q6.4 the module reads no clock and the trace view wires the editor', () => {
  const fs = require('node:fs'), path = require('node:path');
  assert.ok(!/Date\.now|new Date/.test(fs.readFileSync(path.join(__dirname, '../app/js/core/trace-qc.js'), 'utf8').replace(/\/\/.*$/gm, '')));
  const view = fs.readFileSync(path.join(__dirname, '../app/js/views/trace-view.js'), 'utf8');
  for (const w of ['createEditor', 'tv-edits', 'data-edit-undo', 'Edit bases']) assert.ok(view.includes(w), w);
});
