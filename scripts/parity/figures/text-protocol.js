'use strict';
// protocol: the cards, contexts (with real digests) and renders with typed, missing and odd inputs.
module.exports = function ({ write, makeRng, load }) {
  const P = load('protocol');
  const { rnd, int, pick, randSeq } = makeRng(0xf16a13);
  const j = x => JSON.parse(JSON.stringify(x));
  const e = f => { try { return { ok: f() }; } catch (x) { return { err: x.message, code: x.code || null, field: x.field || null }; } };
  const sites = ['GAATTC', 'GGATCC', 'AAGCTT', 'CTGCAG'];
  const out = { cards: P.CARDS, reminder: P.REMINDER, avogadro: P.AVOGADRO, sources: P.SOURCES, cases: [] };
  const vals = [5, 0, -3, 12.5, 0.001, 1234567, 3.3e-7, 1e21, '7', '', ' 8 ', '0x10', '1e3', 'abc', null, true, '5.', '.5', [4], 'Infinity'];
  const docs = [];
  for (let i = 0; i < 14; i++) {
    let seq = randSeq(int(30, 200)); for (let k = int(0, 3); k > 0; k--) seq += pick(sites) + randSeq(int(5, 60));
    docs.push({ name: pick(['pX', '', 'ring 1', 'a{b}', undefined]), seq, circular: rnd() < 0.6, molecule: 'DNA' });
  }
  docs.push({ name: 'prot', seq: 'MKV', molecule: 'protein' }, { name: 'empty', seq: '' }, {}, { name: 'num', seq: 'ACGT'.repeat(1000), circular: true });
  const enz = [undefined, '', '  ', 'EcoRI', 'EcoRI, BamHI', ' HindIII ,PstI,', 'EcoRI,NoSuch', 'NotI', ',', 'EcoRI,EcoRI'];
  for (let i = 0; i < 90; i++) {
    const doc = j(pick(docs)), inputs = {};
    if (rnd() < 0.8) inputs.ng = pick(vals);
    if (rnd() < 0.6) inputs.vector_ng = pick(vals);
    if (rnd() < 0.6) inputs.ratio = pick(vals);
    if (rnd() < 0.6) inputs.insert_bp = pick(vals);
    const en = pick(enz); if (en !== undefined) inputs.enzymes = en;
    if (rnd() < 0.1) inputs.name = 'override';
    const input = i % 17 === 0 ? undefined : j(inputs);
    const c = { doc, inputs: input === undefined ? null : input, ctx: e(() => P.context(doc, input)), renders: [] };
    if (c.ctx.ok) {
      c.ctx.ok = j(c.ctx.ok);
      for (const card of P.CARDS) c.renders.push({ id: card.id, out: e(() => P.render(card, c.ctx.ok)) });
      // a context with a missing or empty field, and one with numbers typed as text
      const holed = Object.assign({}, c.ctx.ok, { ng: undefined, ratio: '' });
      c.holed = j(holed);
      c.holedRenders = P.CARDS.map(card => ({ id: card.id, out: e(() => P.render(card, c.holed)) }));
    }
    out.cases.push(c);
  }
  write('tests/fixtures/parity-figures-protocol.json', out);
};
