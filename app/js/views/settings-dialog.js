// The Settings window: pages down the left (General, Enzymes, Simulate Gel, Gel images, Primers, Cloning, Codons and proteins, Alignment, BLAST,
// About), the choices for the page you are on to the right. Everything is kept in the library store (this computer's profile)
// and applied at once.
//
//   CloneBio.views.openSettings({ store, theme: { get(), set(mode) }, showLicense(), checkUpdates() })
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // [id, name, defaults group on that page (if any), one line about the page]
  const PAGES = [
    ['general', 'General', null, 'How CloneBio looks and behaves.'],
    ['enzymes', 'Enzymes', 'Enzymes', 'Which enzymes are shown, and how methylation affects them.'],
    ['gels', 'Simulate Gel', 'Simulate Gel', 'What a new simulated gel starts with.'],
    ['gelimages', 'Gel images', 'Gel images', 'What the Gel Image Editor starts with.'],
    ['primers', 'Primers', null, 'Conditions used for melting temperatures and primer checks.'],
    ['cloning', 'Cloning', 'Cloning', 'What the cloning wizards start with.'],
    ['codons', 'Codons and proteins', 'Codons and proteins', 'Host and choices for turning proteins into DNA.'],
    ['alignment', 'Alignment', 'Alignment', 'Scores used when sequences are lined up.'],
    ['blast', 'BLAST', 'BLAST', 'Searching NCBI from the BLAST tab.'],
    ['about', 'About', null, 'Licence and version.']
  ];
  let lastPage = 'general';

  function openSettings(api) {
    const dlg = document.getElementById('dlg-settings');
    if (!dlg || dlg.open) return;
    const store = api.store, L = CB.enzymelists, D = CB.defaults;
    const body = dlg.querySelector('#st-body');
    let page = PAGES.some(p => p[0] === (api.page || lastPage)) ? (api.page || lastPage) : 'general';

    const customLists = () => store.getSetting('enzymeLists', []);
    const saveLists = lists => store.setSetting('enzymeLists', lists);
    const hidden = () => store.getSetting('hiddenLists', []);
    const check = (key, label, help) => '<label class="st-check"><input type="checkbox" data-st="' + key + '"' + (store.getSetting(key, true) ? ' checked' : '') + '> ' + label + (help ? '<span class="st-help">' + help + '</span>' : '') + '</label>';

    // the privacy statement (app/js/data/privacy.js, a short form of PRIVACY.md that a test keeps in step with it)
    function privacyHtml() {
      const P = root.CloneBioData && root.CloneBioData.privacy;
      if (!P) return '';
      return '<section id="st-privacy"><h3>' + esc(P.title) + '</h3><p class="st-help">' + esc(P.summary) + '</p><ul class="st-help">' + P.points.map(x => '<li>' + esc(x.text) + '</li>').join('') + '</ul><p class="st-help">' + esc(P.full) + '</p></section>';
    }

    // the default choices that belong to a page
    function defaultsHtml(group) {
      const defs = D.list().filter(d => d.group === group);
      return '<div class="st-grid st-defs">' + defs.map(d => {
        const v = D.get(d.key), id = 'def-' + d.key;
        const control = d.kind === 'enzymes' ? CB.views.enzymeChipsHtml('id="' + id + '" data-def="' + d.key + '"', v) : d.kind === 'select'
          ? '<select id="' + id + '" data-def="' + d.key + '">' + d.options.map(o => '<option value="' + esc(o[0]) + '"' + (String(o[0]) === String(v) ? ' selected' : '') + '>' + esc(o[1]) + '</option>').join('') + '</select>'
          : '<input id="' + id + '" data-def="' + d.key + '" type="' + (d.kind === 'number' ? 'number' : 'text') + '"' + (d.min != null ? ' min="' + d.min + '"' : '') + (d.max != null ? ' max="' + d.max + '"' : '') + (d.step ? ' step="' + d.step + '"' : '') + (d.placeholder ? ' placeholder="' + esc(d.placeholder) + '"' : '') + ' value="' + esc(v) + '">';
        return '<label for="' + id + '">' + esc(d.label) + control + (d.help ? '<small>' + esc(d.help) + '</small>' : '') + '</label>';
      }).join('') + '</div><button type="button" data-act="reset-group" data-group="' + esc(group) + '">Revert Settings</button>';
    }

    // the old copy of the previous version's data (Wave 0 spec 01, step 10): the recovered files are listed first, the deletion asks again
    function oldCopyHtml() {
      const o = api.oldData;
      if (!o || !o.done || (!o.folder && !o.oldKeys)) return '';
      const list = o.recovered && o.recovered.length ? '<p class="st-help">Documents that were rescued from the old store are saved in your Documents folder:</p><ul class="st-help">' + o.recovered.slice(0, 12).map(r => '<li>' + esc(r.name) + ' <small>' + esc(r.file) + '</small></li>').join('') + (o.recovered.length > 12 ? '<li>and ' + (o.recovered.length - 12) + ' more</li>' : '') + '</ul>' : '<p class="st-help">Nothing needed rescuing from the old store.</p>';
      return '<section><h3>Previous version\u2019s data</h3>' + list + '<p class="st-help">A safety copy of the old data is still kept in the app-data folder' + (o.files ? ' (' + o.files + ' file' + (o.files === 1 ? '' : 's') + ', ' + Math.max(1, Math.round((o.bytes || 0) / 1024)) + ' KB)' : '') + '. You can delete it once you have looked at the documents above.</p><div class="st-row"><button type="button" data-act="delete-old">Delete the old copy\u2026</button><span id="st-old-done" class="st-help" role="status"></span></div></section>';
    }
    const sections = {
      general() {
        const theme = api.theme.get();
        return '<section><h3>Appearance</h3><div class="st-row">' + [['system', 'Follow my computer'], ['light', 'Light'], ['dark', 'Dark']].map(([v, label]) => '<label class="st-radio"><input type="radio" name="st-theme" value="' + v + '"' + (theme === v ? ' checked' : '') + '> ' + label + '</label>').join('') + '</div></section>' +
          '<section><h3>Updates</h3>' + check('checkUpdates', 'Look for a newer CloneBio when it starts (about once a day)', 'Asks GitHub for the latest release. Nothing about you or your files is sent, only an ordinary web request. On the Mac and in the installed Windows app, Update now downloads and installs it (the app checks the download before installing); the portable Windows file offers a download instead. Desktop app only.') + '<button type="button" data-act="check-updates">Check now</button></section>' + oldCopyHtml();
      },
      enzymes() {
        const off = new Set(hidden());
        return '<section><h3>New maps</h3>' + defaultsHtml('Enzymes') + '</section>' +
          '<section><h3>DNA methylation</h3><p class="st-help">Many restriction enzymes will not cut a site that overlaps a methylated base. Tell CloneBio how your DNA was made, and sites that would be blocked are marked with an asterisk (*). Most lab strains, such as DH5α, make both.</p>' +
          check('dam', 'Dam methylation (the A in GATC)') + check('dcm', 'Dcm methylation (the second C in CCAGG and CCTGG)') + check('skipBlocked', 'Treat blocked sites as not cut in digests and gels') + '</section>' +
          '<section><h3>Enzyme lists</h3><p class="st-help">Choose which lists appear in the enzyme menus, and make your own.</p><div class="st-row st-wrap">' +
          L.BUILTIN.map(([v, label]) => '<label class="st-check"><input type="checkbox" data-list="' + v + '"' + (off.has(v) ? '' : ' checked') + '> ' + esc(label) + '</label>').join('') + '</div>' +
          '<div class="st-lists">' + customLists().map(l => {
            const p = L.parse(l.text || (l.enzymes || []).join(' '));
            return '<div class="st-list" data-id="' + esc(l.id) + '"><div class="st-list-head"><input data-lf="name" value="' + esc(l.name) + '" aria-label="List name" placeholder="List name"><button type="button" data-act="del-list" aria-label="Delete this list">×</button></div>' +
              '<textarea class="st-text mono" data-lf="text" rows="2" placeholder="Enzyme names, e.g. EcoRI, BamHI, HindIII" spellcheck="false">' + esc(l.text || (l.enzymes || []).join(' ')) + '</textarea>' +
              '<div class="st-note' + (p.unknown.length ? ' st-bad' : '') + '">' + p.names.length + ' enzyme' + (p.names.length === 1 ? '' : 's') + (p.unknown.length ? '. Not recognised: ' + esc(p.unknown.join(', ')) : '') + '</div></div>';
          }).join('') + '</div><button type="button" data-act="add-list">+ Make a list</button></section>';
      },
      gels() { return '<section>' + defaultsHtml('Simulate Gel') + '</section>'; },
      gelimages() { return '<section>' + defaultsHtml('Gel images') + '</section>'; },
      primers() {
        const th = CB.thermo, c = th.loadConditions(store), p = th.PRESETS[c.preset] || th.PRESETS.custom;
        const ruleText = { standard: 'a few degrees below the lower primer Tm', proofreading: 'near or a little above the lower primer Tm, capped below the extension temperature', none: 'no advice' }[p.annealRule];
        const opt = (v, label, cur) => '<option value="' + v + '"' + (v === cur ? ' selected' : '') + '>' + esc(label) + '</option>';
        const strandLabels = { ct4: 'Each primer C, C/4 form (default)', primerExcess: 'Primer in excess of template', equimolar: 'Equimolar strands (2 × primer)' };
        return '<section><h3>Reaction conditions</h3><p class="st-help">Used for melting temperatures and primer checks, everywhere in the program.</p>' +
          '<div class="st-grid st-one" style="grid-template-columns:minmax(0,1fr);margin:10px 0"><label>Preset<select data-condsel="preset">' + Object.values(th.PRESETS).map(x => opt(x.id, x.label + (x.approximation ? ' (approximation)' : ''), c.preset)).join('') + '</select></label></div>' +
          '<p class="st-help st-presetnote">' + esc(p.note || '') + '</p><div class="st-grid">' +
          [['mono_mM', 'Na⁺ / K⁺ (mM)'], ['mg_mM', 'Mg²⁺ (mM)'], ['dntp_mM', 'dNTPs total (mM)'], ['primer_nM', 'Each primer (nM)']].map(([k, label]) => '<label>' + label + '<input type="number" step="any" min="0" data-cond="' + k + '" value="' + c[k] + '"></label>').join('') + '</div>' +
          '<div class="st-grid st-one" style="grid-template-columns:minmax(0,1fr);margin:10px 0"><label>Strand concentration<select data-condsel="strandModel">' + th.STRAND_MODELS.map(v => opt(v, strandLabels[v], c.strandModel)).join('') + '</select></label></div>' +
          (th.EXPERIMENTAL.owczarzy ? '<div class="st-grid st-one" style="grid-template-columns:minmax(0,1fr);margin:10px 0"><label>Salt correction<select data-condsel="saltModel">' + opt('owczarzy', 'Owczarzy 2004/2008 (default)', c.saltModel) + opt('sl98-vonahsen', 'SantaLucia 1998 with von Ahsen 2001 (the earlier default)', c.saltModel) + '</select></label></div>' : '') +
          '<h4>Additives (advisory)</h4><p class="st-help">An additive lowers the real melting temperature. The shift is stated in the note under each Tm, as advice, and is never added to it.</p><div class="st-grid">' +
          [['dmso_pct', 'DMSO (%)'], ['formamide_pct', 'Formamide (%)']].map(([k, label]) => '<label>' + label + '<input type="number" step="any" min="0" data-condadd="' + k + '" value="' + c.additives[k] + '"></label>').join('') + '</div>' +
          '<p class="st-help st-annealrule">Annealing advice for this preset: ' + ruleText + '. It is a starting point, not a prediction.</p></section>';
      },
      cloning() { return '<section>' + defaultsHtml('Cloning') + '</section>'; },
      codons() { return '<section>' + defaultsHtml('Codons and proteins') + '</section>'; },
      alignment() { return '<section>' + defaultsHtml('Alignment') + '</section>'; },
      blast() {
        return '<section><h3>Searches</h3>' + defaultsHtml('BLAST') + '</section>' +
          '<section><h3>Contact email</h3><p class="st-help">The BLAST tab sends the sequence you choose to NCBI over the internet, only when you press its button (desktop app only). NCBI asks tools to give a contact email so it can reach you if a search causes problems. This is optional, it is stored only on this computer, and it is sent to NCBI only with a search.</p>' +
          '<label class="st-grid"><span class="st-sr">Contact email</span><input type="email" data-set="blastEmail" value="' + esc(store.getSetting('blastEmail', '')) + '" placeholder="you@example.com (optional)"></label></section>';
      },
      about() {
        const cite = esc(api.cite || '');
        return '<section><div class="st-about-head"><span class="logo logo-lg" aria-hidden="true">' + (window.CloneBioIcons ? window.CloneBioIcons.logo : '') + '</span><div><h3>CloneBio ' + esc(api.version ? 'v' + api.version : '') + '</h3><p class="st-help">Free software for molecular biologists. Copyright © Elliott Fourie.</p></div></div>' +
          '<div class="st-row"><button type="button" data-act="updates">Check for updates</button></div></section>' +
          '<section><h3>Licence</h3><p class="st-help">CloneBio is free software under the Apache License, version ' + esc((window.CloneBioLicense && window.CloneBioLicense.version) || '') + '. It comes with no warranty and is for research and teaching. The notices and responsibilities are shown with the licence.</p><button type="button" data-act="license">Read the licence</button></section>' +
          privacyHtml() +
          '<section><h3>How to cite</h3><p class="st-help">If you use CloneBio in work you publish or present, please cite it:</p><p class="st-cite">' + cite + '</p><div class="st-row"><button type="button" data-act="cite">Copy citation</button><span class="st-help" id="st-cite-done"></span></div>' +
          '<p class="st-help">Please also cite the sources behind what you used: REBASE (enzymes), SantaLucia 1998 (melting temperatures), and NCBI BLAST if you used it. Open data credits and references are in the NOTICE file that comes with CloneBio.</p></section>' +
          '<section><h3>Revert settings</h3><p class="st-help">Puts every default choice (on every page) back to how CloneBio ships. Your enzyme lists, primers and files are not touched.</p><button type="button" data-act="reset-all">Revert all settings</button></section>';
      }
    };

    function render() {
      lastPage = page;
      const meta = PAGES.find(p => p[0] === page);
      body.innerHTML = '<div class="st-layout"><nav class="st-nav" role="tablist" aria-label="Settings pages">' +
        PAGES.map(p => '<button type="button" role="tab" data-page="' + p[0] + '" aria-selected="' + (p[0] === page) + '" class="' + (p[0] === page ? 'active' : '') + '">' + esc(p[1]) + '</button>').join('') +
        '</nav><div class="st-page" role="tabpanel"><h2 class="st-page-title">' + esc(meta[1]) + '</h2><p class="st-page-sub">' + esc(meta[3]) + '</p>' + sections[page]() + '</div></div>';
    }

    const onClick = e => {
      const pageBtn = e.target.closest('[data-page]');
      if (pageBtn) { page = pageBtn.dataset.page; render(); return; }
      const a = e.target.dataset && e.target.dataset.act;
      if (!a) return;
      if (a === 'add-list') { const lists = customLists(); lists.push({ id: 'l' + Date.now().toString(36), name: 'My list', text: '', enzymes: [] }); saveLists(lists); render(); const last = body.querySelectorAll('.st-list'); if (last.length) last[last.length - 1].querySelector('[data-lf=name]').select(); }
      else if (a === 'del-list') { const id = e.target.closest('.st-list').dataset.id; saveLists(customLists().filter(l => l.id !== id)); render(); }
      else if (a === 'license') api.showLicense();
      else if (a === 'updates') api.checkUpdates();
      else if (a === 'cite') { const done = body.querySelector('#st-cite-done'); (navigator.clipboard ? navigator.clipboard.writeText(api.cite || '') : Promise.reject()).then(() => { if (done) done.textContent = 'Copied.'; }, () => { if (done) done.textContent = 'Select the text above and copy it.'; }); }
      else if (a === 'reset-group') { for (const d of D.list().filter(x => x.group === e.target.dataset.group)) store.setSetting(d.key, D.DEFAULTS[d.key]); render(); }
      else if (a === 'reset-all') { for (const k of Object.keys(D.DEFAULTS)) store.setSetting(k, D.DEFAULTS[k]); render(); }
      else if (a === 'check-updates') { if (api.checkUpdates) api.checkUpdates(); }
      else if (a === 'delete-old') {
        Promise.resolve(api.cleanupOld ? api.cleanupOld() : null).then(r => {
          if (r && r.deleted) { api.oldData = null; render(); }
          else { const s = body.querySelector('#st-old-done'); if (s && r && !r.cancelled) s.textContent = r.reason || 'Nothing was deleted.'; }
        }).catch(() => { const s = body.querySelector('#st-old-done'); if (s) s.textContent = 'Nothing was deleted.'; });
      }
    };
    // typing in a list's boxes saves it without redrawing, so the cursor stays where it is
    // saves a moment after the last keystroke, so every key does not redraw every open document
    let saveT = null, pending = null;
    const flush = () => { clearTimeout(saveT); if (pending) { const f = pending; pending = null; f(); } };
    const later = fn => { clearTimeout(saveT); pending = fn; saveT = setTimeout(flush, 350); };
    const onInput = e => {
      const t = e.target;
      if (t.dataset.lf) {
        const row = t.closest('.st-list'), lists = customLists(), l = lists.find(x => x.id === row.dataset.id);
        if (!l) return;
        if (t.dataset.lf === 'name') l.name = t.value;
        else { const p = L.parse(t.value), note = row.querySelector('.st-note'); l.text = t.value; l.enzymes = p.names; note.textContent = p.names.length + ' enzyme' + (p.names.length === 1 ? '' : 's') + (p.unknown.length ? '. Not recognised: ' + p.unknown.join(', ') : ''); note.classList.toggle('st-bad', !!p.unknown.length); }
        later(() => saveLists(lists));
      } else if (t.dataset.set) { const k = t.dataset.set, v = t.value.trim(); later(() => store.setSetting(k, v)); }
      else if (t.dataset.cond || t.dataset.condadd) {
        // one place writes the conditions: thermo.saveConditions; editing a number makes the preset 'custom'
        const patch = t.dataset.cond ? { [t.dataset.cond]: CloneBio.numfmt.fromInput(t) } : { additives: { [t.dataset.condadd]: CloneBio.numfmt.fromInput(t) } };
        const next = CB.thermo.applyChange(CB.thermo.loadConditions(store), patch);
        CB.thermo.saveConditions(store, next);
        const sel = body.querySelector('[data-condsel=preset]'); if (sel) sel.value = next.preset;
      }
    };
    const onChange = e => {
      const t = e.target;
      flush();
      if (t.name === 'st-theme') api.theme.set(t.value);
      else if (t.dataset.condsel) { CB.thermo.saveConditions(store, CB.thermo.applyChange(CB.thermo.loadConditions(store), { [t.dataset.condsel]: t.value })); render(); }
      else if (t.dataset.def) {
        const key = t.dataset.def, d = D.list().find(x => x.key === key);
        if (d && d.kind === 'number') {
          // a typed number is held to the box's own limits, and the box shows what was kept
          let v = t.value.trim() === '' ? NaN : CloneBio.numfmt.fromInput(t);
          if (!Number.isFinite(v)) v = D.DEFAULTS[key];
          if (d.min != null) v = Math.max(d.min, v);
          if (d.max != null) v = Math.min(d.max, v);
          if (key === 'overlapMin') v = Math.min(v, Number(store.getSetting('overlapBases', D.DEFAULTS.overlapBases)));
          if (key === 'overlapBases') v = Math.max(v, Number(store.getSetting('overlapMin', D.DEFAULTS.overlapMin)));
          t.value = v; store.setSetting(key, v);
        } else store.setSetting(key, t.value.trim());
      }
      else if (t.dataset.st) store.setSetting(t.dataset.st, t.checked);
      else if (t.dataset.list) { const off = new Set(hidden()); if (t.checked) off.delete(t.dataset.list); else off.add(t.dataset.list); store.setSetting('hiddenLists', [...off]); }
    };
    // arrow keys move between the pages
    const onKey = e => {
      if (!e.target.dataset || !e.target.dataset.page || (e.key !== 'ArrowDown' && e.key !== 'ArrowUp')) return;
      e.preventDefault();
      const i = PAGES.findIndex(p => p[0] === page), next = PAGES[Math.max(0, Math.min(PAGES.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
      page = next[0]; render(); body.querySelector('.st-nav .active').focus();
    };
    const close = () => { flush(); dlg.removeEventListener('click', onClick); dlg.removeEventListener('input', onInput); dlg.removeEventListener('change', onChange); dlg.removeEventListener('keydown', onKey); dlg.removeEventListener('cancel', close); dlg.querySelector('#st-close').onclick = null; if (dlg.open) dlg.close(); };
    dlg.addEventListener('click', onClick); dlg.addEventListener('input', onInput); dlg.addEventListener('change', onChange); dlg.addEventListener('keydown', onKey); dlg.addEventListener('cancel', close);
    dlg.querySelector('#st-close').onclick = close;
    render();
    dlg.showModal();
  }

  V.openSettings = openSettings;
})(self);
