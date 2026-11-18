// The "Insert bases" window: type or paste a sequence (or ask for a run of N), optionally as its reverse complement, and see what will happen
// before it goes in at the cursor.
//
//   V.askInsert({ where, molecule, facts(text) -> 'GC 54% · Tm 70 °C' }) -> Promise<string | null>   the bases to insert, or null if cancelled
(function (root) {
  const V = (root.CloneBio.views = root.CloneBio.views || {});
  const dna = root.CloneBio.dna;
  const plain = (t, protein) => String(t || '').toUpperCase().replace(protein ? /[^A-Z*]/g : /[^ACGTBDHKMNRSVWY]/g, '');
  let busy = false;

  function askInsert(o) {
    const dlg = document.getElementById('dlg-insert');
    if (!dlg || busy) return Promise.resolve(null);
    busy = true;
    const q = s => dlg.querySelector(s), text = q('#ins-text'), rc = q('#ins-rc'), n = q('#ins-ncount'), banner = q('#ins-banner'), apply = q('#ins-apply');
    const protein = o.molecule === 'protein';
    q('#ins-where').textContent = o.where;
    text.value = ''; rc.checked = false; n.value = 100; dlg.querySelector('input[name=ins-mode][value=seq]').checked = true;
    rc.parentElement.style.display = protein ? 'none' : ''; q('.ins-modes').style.display = protein ? 'none' : '';
    q('#ins-title').textContent = protein ? 'Insert amino acids' : 'Insert bases';
    text.placeholder = protein ? 'MKTAYIAK… (one-letter amino acid codes; spaces and numbers are ignored)' : 'ATGC… (any DNA letters, spaces and numbers are ignored)';
    const mode = () => dlg.querySelector('input[name=ins-mode]:checked').value;
    const bases = () => {
      if (!protein && mode() === 'n') return 'N'.repeat(Math.max(0, Math.min(100000, Math.floor(CloneBio.numfmt.fromInput(n)) || 0)));
      let t = plain(text.value, protein);
      if (!protein && rc.checked) t = dna.reverseComplement(t);
      return t;
    };
    const refresh = () => {
      const b = bases(), unit = protein ? 'aa' : 'bp';
      text.disabled = !protein && mode() === 'n'; n.disabled = protein || mode() !== 'n';
      banner.className = 'ins-banner' + (b.length ? ' ok' : '');
      banner.textContent = b.length ? CloneBio.numfmt.format(b.length) + ' ' + unit + ' will be inserted' + (o.facts && !protein && mode() === 'seq' ? ' · ' + o.facts(b) : '') : 'Nothing to insert yet';
      apply.disabled = !b.length;
    };
    return new Promise(resolve => {
      let done = false;
      const finish = v => { if (done) return; done = true; dlg.removeEventListener('input', refresh); dlg.removeEventListener('change', refresh); dlg.removeEventListener('cancel', onCancel); dlg.removeEventListener('keydown', onKey); apply.onclick = q('#ins-cancel').onclick = null; if (dlg.open) dlg.close(); busy = false; resolve(v); };
      const onCancel = e => { e.preventDefault(); finish(null); };
      apply.onclick = () => { const b = bases(); if (b.length) finish(b); };
      q('#ins-cancel').onclick = () => finish(null);
      // Enter inserts (Shift+Enter is a new line), Esc cancels
      const onKey = e => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { const b = bases(); if (b.length) { e.preventDefault(); finish(b); } else e.preventDefault(); } else if (e.key === 'Escape') { e.preventDefault(); finish(null); } };
      dlg.addEventListener('keydown', onKey);
      dlg.addEventListener('input', refresh); dlg.addEventListener('change', refresh); dlg.addEventListener('cancel', onCancel);
      refresh(); dlg.showModal(); text.focus();
    });
  }

  V.askInsert = askInsert;
})(self);
