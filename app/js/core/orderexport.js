// Order exports: generic comma-separated lists of oligos and gene fragments, and the screening notice shown beside them.
//
//   oligosCsv([{ name, seq, notes }])                      -> 'name,sequence_5to3,length_nt,gc_percent,notes' lines
//   fragmentsCsv([{ name, seq, overlapNext, notes }])      -> 'name,sequence_5to3,length_bp,gc_percent,overlap_with_next_bp,notes' lines
//   SCREENING                                              -> { notice, services: [{ name, url, about, verified }] }
//
// The columns are plain and generic: no supplier's order form is claimed or copied, so a person pastes the columns they need into the
// supplier's own form. A cell that starts with = + - or @ gets a leading apostrophe so a spreadsheet does not read a name as a formula.
//
// SCREENING (spec 02, A6): CloneBio does not screen sequences, keeps no hazard database, sends nothing anywhere and logs nothing. It only
// reminds the person, where an order file is made, to screen what they order, and names open services run by others. The addresses were
// written from memory and are marked verified: false until the owner has checked them; they open through the existing link confirmation.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).orderexport = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const gcOf = s => (s.length ? 100 * (s.match(/[GC]/g) || []).length / s.length : 0);
  function cell(v) {
    let t = v == null ? '' : String(v);
    if (/^[=+\-@\t\r]/.test(t)) t = "'" + t;
    return /[",\r\n]/.test(t) ? '"' + t.replace(/"/g, '""') + '"' : t;
  }
  const line = cells => cells.map(cell).join(',');
  const clean = s => String(s || '').replace(/\s+/g, '').toUpperCase();

  function oligosCsv(list) {
    const rows = [line(['name', 'sequence_5to3', 'length_nt', 'gc_percent', 'notes'])];
    for (const o of list || []) { const s = clean(o.seq); rows.push(line([o.name, s, s.length, gcOf(s).toFixed(1), o.notes || ''])); }
    return rows.join('\r\n') + '\r\n';
  }
  function fragmentsCsv(list) {
    const rows = [line(['name', 'sequence_5to3', 'length_bp', 'gc_percent', 'overlap_with_next_bp', 'notes'])];
    for (const f of list || []) { const s = clean(f.seq); rows.push(line([f.name, s, s.length, gcOf(s).toFixed(1), f.overlapNext || 0, f.notes || ''])); }
    return rows.join('\r\n') + '\r\n';
  }

  const SCREENING = {
    notice: 'Before you order, screen the sequence. CloneBio does not screen sequences, has no database of sequences of concern, sends your sequence nowhere and keeps no copy. You are responsible for checking what you order. These open screening services are run by other people (the addresses are not checked by CloneBio, and each opens in your browser only after you confirm):',
    services: [
      { name: 'International Gene Synthesis Consortium', url: 'https://genesynthesisconsortium.org/', about: 'industry group that publishes a harmonised screening protocol for synthesis providers', verified: false },
      { name: 'IBBIS Common Mechanism', url: 'https://ibbis.bio/', about: 'open-source sequence screening tool and information from a non-profit', verified: false },
      { name: 'SecureDNA', url: 'https://securedna.org/', about: 'free cryptographic screening service', verified: false }
    ]
  };
  return { oligosCsv, fragmentsCsv, SCREENING, cell };
});
