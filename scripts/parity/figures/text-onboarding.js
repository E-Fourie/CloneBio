'use strict';
// onboarding and examples: the checklist, the variant, the benches.
module.exports = function ({ write, makeRng, load, hash }) {
  const O = load('onboarding'), X = load('examples'), fmt = load('formats');
  const { int, pick } = makeRng(0xf16a12);
  const j = x => JSON.parse(JSON.stringify(x));
  const plasmid = fmt.parse('example-plasmid.gb', new TextEncoder().encode(X.PLASMID_GB)).docs[0];
  const stored = [undefined, null, {}, { done: [] }, { done: 'open' }, { done: ['open', 'open', 'nope', 3, null, 'map'] }, { done: ['open', 'map', 'digest', 'gel', 'save', 'note'] }, { done: ['note'], extra: 1 }, 'str', 5, []];
  const ids = ['open', 'map', 'digest', 'gel', 'save', 'note', 'nope', '', 'OPEN'];
  for (let i = 0; i < 20; i++) stored.push({ done: Array.from({ length: int(0, 5) }, () => pick(ids)) });
  const out = { steps: O.STEPS, progress: [], marks: [], variant: j(O.variant(plasmid)), benches: j(O.benches()), plasmidGb: hash(X.PLASMID_GB), plasmidLen: X.PLASMID_GB.length };
  const s = v => v === undefined ? null : j(v);
  for (const st of stored) {
    out.progress.push({ stored: s(st), progress: O.progress(st), remaining: O.remaining(st).map(x => x.id), finished: O.finished(st), undef: st === undefined });
    for (const id of ids) out.marks.push({ stored: s(st), undef: st === undefined, id, out: O.mark(st, id) });
  }
  out.marks = out.marks.filter((_, i) => i % 5 === 0);
  write('tests/fixtures/parity-figures-onboarding.json', out);
};
