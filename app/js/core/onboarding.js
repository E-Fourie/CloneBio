// @ts-check
// First-run help (Wave 1 spec 07, G9): sample benches made from the project's own example plasmid, a short checklist that ticks itself off as
// things are done, and worked explanations whose numbers are checked by tests against the code. Pure; the page decides where the checklist is
// kept and what happens when a bench is opened.
//
//   onboarding.STEPS                                 [{ id, text }]            the first-run checklist
//   onboarding.progress(stored) -> { done: [id] }    reads whatever was kept, ignoring anything it does not know
//   onboarding.mark(stored, id) -> stored            a step is done (a new object; the old one is untouched)
//   onboarding.remaining(stored) -> [step]           onboarding.finished(stored) -> bool
//   onboarding.benches() -> [{ id, name, blurb, steps: [text], items: [{ name, doc }] }]       built from examples.js; the documents are new each time
//   onboarding.variant(doc) -> { doc, change }       the example plasmid with 40 bases gone at the start of its origin and one codon changed, and no annotations
(/** @param {{ CloneBio?: any }} root @param {Function} factory */ function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('examples'), load('formats'), load('rows'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).onboarding = api;
})(typeof self !== 'undefined' ? self : this, function (examples, formats, rows) {
  const STEPS = [
    { id: 'open', text: 'Open a sequence, or open an example bench from the Help menu.' },
    { id: 'map', text: 'Click an annotation on the map and see its bases selected in the sequence.' },
    { id: 'digest', text: 'Choose enzymes in the Cuts or Digest tab and look at the fragments.' },
    { id: 'gel', text: 'Simulate a gel from a digest.' },
    { id: 'save', text: 'Save a sequence as a GenBank file. Your files are your library.' },
    { id: 'note', text: 'Add a note to a sequence that has been saved.' }
  ];
  const IDS = new Set(STEPS.map(s => s.id));
  const progress = stored => ({ done: Array.isArray(stored && stored.done) ? [...new Set(stored.done.filter(x => IDS.has(x)))] : [] });
  function mark(stored, id) {
    const p = progress(stored);
    return IDS.has(id) && !p.done.includes(id) ? { done: p.done.concat([id]) } : p;
  }
  const remaining = stored => { const d = progress(stored).done; return STEPS.filter(s => !d.includes(s.id)); };
  const finished = stored => remaining(stored).length === 0;

  const plasmid = () => formats.parse('example-plasmid.gb', new TextEncoder().encode(examples.PLASMID_GB)).docs[0];

  // The example plasmid, without annotations, with the first 40 bases of the origin gone and one codon of the resistance gene changed to another amino acid.
  function variant(src) {
    const ori = src.features.find(f => f.type === 'rep_origin'), cds = src.features.find(f => f.type === 'CDS');
    let seq = src.seq;
    if (cds) {
      const cods = rows.codonsOf(src, cds), mid = cods[Math.floor(cods.length / 2)];
      const tryAt = (pos, base) => { const s = seq.slice(0, pos) + base + seq.slice(pos + 1); const d = Object.assign({}, src, { seq: s }); const c = rows.codonsOf(d, cds); return c.length === cods.length && c.every((x, i) => i === mid.index ? x.aa !== mid.aa && x.aa !== '*' : x.aa === cods[i].aa) ? s : null; };
      outer: for (let pos = mid.lo; pos <= mid.hi; pos++) for (const b of 'ACGT') { if (b === seq[pos]) continue; const s = tryAt(pos, b); if (s) { seq = s; break outer; } }
    }
    const cut = ori ? ori.locations[0].from : 0;
    const removed = 40;
    const out = ori ? seq.slice(0, cut) + seq.slice(cut + removed) : seq;
    return { doc: formats.makeDoc({ name: 'plasmid-variant', seq: out, circular: true, features: [] }), change: removed + ' bases removed at the start of the origin, and one codon of the resistance gene changed' };
  }

  function benches() {
    const base = plasmid(), v = variant(plasmid());
    return [
      {
        id: 'digest', name: 'Example: cut and run a gel', blurb: 'A small plasmid, a digest and a simulated gel.',
        steps: [
          'Open the Digest tab under the map.',
          'Type EcoRI and HindIII in the enzyme box.',
          'The plasmid is 2,657 bp and has one site for each, 51 bases apart: the digest makes a 51 bp fragment and a 2,606 bp fragment.',
          'Press Show on gel to see both bands next to a ladder in Simulate Gel.'
        ],
        items: [{ name: 'example-plasmid', doc: base }]
      },
      {
        id: 'transfer', name: 'Example: carry annotations across', blurb: 'A copy with a shortened origin and one changed codon, to carry the annotations onto.',
        steps: [
          'Open plasmid-variant and its Features tab.',
          'Open "Carry annotations from another sequence", below the list of annotations, choose example-plasmid and press Compare.',
          'The multiple cloning site arrives whole; the resistance gene arrives with changes (one base differs, and the protein is one amino acid different); the origin arrives cut short, with 40 bases missing at its 5′ end.',
          'Tick what you want and press Add.'
        ],
        items: [{ name: 'example-plasmid', doc: base }, { name: v.doc.name, doc: v.doc }]
      }
    ];
  }

  return { STEPS, progress, mark, remaining, finished, variant, benches };
});
