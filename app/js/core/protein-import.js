// Bringing a protein in by accession from the public protein database (Wave 1 spec 05, P7). This file holds only the parts that need no network:
// checking an accession, describing the request, and reading the records that come back or that a person pastes.
//
//   const I = CloneBio.proteinimport;
//   I.checkAccession(text)             -> { ok, accession, kind, error }
//   I.buildRequest(accession)          -> { url, host, params }   what would be sent: one accession and the tool name, nothing else
//   I.parseRecord(text, ctx)           -> { doc, source, warnings }   ctx: { accession?, retrieved?: 'YYYY-MM-DD', via: 'efetch' | 'pasted' }
//
// The network call itself is in electron/protein-fetch.js, runs only when the person asks, and goes through a confirmation box like
// the online sequence search. Reading is tested with saved sample records in test/fixtures/protein-import/ (no network in tests).
// The record's source is kept: it is written into the document's comment, so it travels in the GenPept file the person saves.
// Formats read: GenPept (GenBank layout for proteins), FASTA, and the keyed text layout (ID, AC, DE, OS, SQ lines).
(function (root, factory) {
  const formats = (typeof module === 'object' && module.exports) ? require('./formats.js') : root.CloneBio.formats;
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(formats, dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).proteinimport = api;
})(typeof self !== 'undefined' ? self : this, function (formats, dna) {
  const HOST = 'https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi';
  const KINDS = [
    ['RefSeq protein', /^(NP|XP|YP|WP|AP)_\d{6,9}(\.\d+)?$/],
    ['GenBank protein', /^[A-Z]{3}\d{5,7}(\.\d+)?$/],
    ['Two-letter-keyed accession', /^([OPQ][0-9][A-Z0-9]{3}[0-9]|[A-NR-Z][0-9]([A-Z][A-Z0-9]{2}[0-9]){1,2})(\.\d+)?$/]
  ];

  function checkAccession(text) {
    const a = String(text == null ? '' : text).trim().toUpperCase();
    if (!a) return { ok: false, error: 'Type an accession, for example NP_000509.1.' };
    if (/\s/.test(a)) return { ok: false, error: 'An accession has no spaces. Enter one accession.' };
    for (const [kind, re] of KINDS) if (re.test(a)) return { ok: true, accession: a, kind };
    return { ok: false, error: 'That does not look like a protein accession (for example NP_000509.1, AAA12345.1 or P68871).' };
  }

  function buildRequest(accession) {
    const c = checkAccession(accession);
    if (!c.ok) throw new Error(c.error);
    const params = { db: 'protein', id: c.accession, rettype: 'gp', retmode: 'text', tool: 'CloneBio' };
    return { host: HOST, params, url: HOST + '?' + Object.keys(params).map(k => k + '=' + encodeURIComponent(params[k])).join('&') };
  }

  // keyed text layout: ID line (name, status, length), AC line (accessions), DE lines (names), OS (organism), SQ then the sequence lines until //.
  function parseKeyed(text) {
    const lines = text.split(/\r?\n/);
    const id = /^ID {3}(\S+)\s+(.*?);?\s*(\d+) AA\.?/.exec(lines.find(l => /^ID {3}/.test(l)) || '');
    if (!id) return null;
    const ac = lines.filter(l => /^AC {3}/.test(l)).map(l => l.slice(5)).join(' ').split(/[;\s]+/).filter(Boolean);
    const de = lines.filter(l => /^DE {3}/.test(l)).map(l => l.slice(5));
    const full = de.map(l => /(?:RecName|AltName|SubName):\s*Full=([^;{]+)/.exec(l)).filter(Boolean).map(m => m[1].trim())[0] || '';
    const os = lines.filter(l => /^OS {3}/.test(l)).map(l => l.slice(5).trim()).join(' ').replace(/\.$/, '');
    const sq = lines.findIndex(l => /^SQ {3}/.test(l));
    if (sq < 0) return null;
    let seq = '';
    for (let i = sq + 1; i < lines.length && !/^\/\//.test(lines[i]); i++) seq += lines[i].replace(/[^A-Za-z]/g, '');
    return { name: id[1], accession: ac[0] || '', accessions: ac, description: full, organism: os, declared: Number(id[3]), seq: dna.cleanProtein(seq) };
  }

  const dayOf = s => (/^\d{4}-\d{2}-\d{2}/.test(s || '') ? s.slice(0, 10) : '');

  function parseRecord(text, ctx) {
    const c = ctx || {}, warnings = [], s = String(text == null ? '' : text);
    if (!s.trim()) throw new Error('The record is empty.');
    if (/<\?xml|<html|<!DOCTYPE/i.test(s.slice(0, 200))) throw new Error('The server sent a web page or XML instead of a sequence record.');
    if (/^\s*(Error|ERROR)\b|Cannot process ID list|Nothing has been found/i.test(s.slice(0, 300)) && !/^\s*(LOCUS|>|ID {3})/m.test(s.slice(0, 300))) throw new Error('The database did not find that record.');
    let doc, format, accession = c.accession || '', organism = '', description = '';
    if (/^ID {3}\S+.*\d+ AA\./m.test(s.slice(0, 2000))) {
      const u = parseKeyed(s);
      if (!u || !u.seq) throw new Error('This keyed-line-style record has no sequence.');
      if (u.declared && u.declared !== u.seq.length) warnings.push('The record says ' + u.declared + ' residues but ' + u.seq.length + ' were read.');
      doc = formats.makeDoc({ name: u.name, molecule: 'protein', seq: u.seq, circular: false, features: [] });
      format = 'keyed text'; accession = accession || u.accession; organism = u.organism; description = u.description;
    } else {
      const r = formats.parse(c.fileName || 'record.txt', new TextEncoder().encode(s));
      if (!r.docs.length) throw new Error('No sequence was found in this record.');
      if (r.docs.length > 1) warnings.push('The record holds ' + r.docs.length + ' sequences; the first was used.');
      doc = r.docs[0];
      if (doc.molecule !== 'protein') throw new Error('This record is a nucleotide sequence, not a protein.');
      format = r.format === 'genbank' ? 'GenPept' : r.format === 'fasta' ? 'FASTA' : r.format;
      const m = doc.meta || {};
      accession = accession || (m.accession ? String(m.accession).split(/\s+/)[0] : '') || (m.version ? String(m.version).split(/\s+/)[0] : '');
      organism = (m.organism && (m.organism.name || (typeof m.organism === 'string' ? m.organism : ''))) || '';
      for (const w of r.warnings || []) warnings.push(typeof w === 'string' ? w : w.message || String(w));
    }
    const source = { db: c.via === 'pasted' ? 'pasted text' : 'NCBI Protein', accession, format, via: c.via || 'pasted', retrieved: dayOf(c.retrieved), organism, description };
    const line = 'Imported by CloneBio' + (c.via === 'efetch' ? ' from NCBI Protein' : ' from pasted text') + (accession ? ', accession ' + accession : '') + (source.retrieved ? ', retrieved ' + source.retrieved : '') + ' (' + format + ').' +
      (c.via === 'efetch' ? ' Source: ' + HOST + '?db=protein&id=' + accession : '');
    doc.meta = Object.assign({}, doc.meta, { comment: [doc.meta && doc.meta.comment, line].filter(Boolean).join('\n') });
    if (accession && (!doc.name || doc.name === 'Untitled')) doc.name = accession;
    return { doc, source, warnings };
  }

  return { HOST, checkAccession, buildRequest, parseRecord };
});
