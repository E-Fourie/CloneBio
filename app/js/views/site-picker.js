// Click-to-choose enzyme sites on a small map: shows the enzymes that cut a sequence once or twice, and a click on a site picks
// that enzyme (click again to drop it). At most `max` enzymes are held; a third click drops the oldest.
//
//   const p = CloneBio.views.createSitePicker(container, { getDoc() -> doc, selected: ['EcoRI'], max: 2, onChange(names) });
//   p.destroy();
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const enz = CB.enzymes;

  function createSitePicker(container, options) {
    const max = options.max || 2;
    let chosen = (options.selected || []).slice(0, max);
    container.textContent = '';
    container.classList.add('sp');
    const map = V.createMapView(container, { maxSites: 60, siteHint: 'Click to choose this enzyme; click again to drop it.', capNote: '', onSelect: (sel, info) => { if (info && info.site && info.site.enzyme) toggle(info.site.enzyme); } });
    const doc = options.getDoc();
    const base = enz.scan(doc.seq, !!doc.circular, enz.catalog.filter(e => enz.protoNames.has(e.name) && !enz.isModDependent(e.name) && e.site.length >= 6)).filter(x => x.sites.length && x.sites.length <= 2);

    // one label per site, named for its enzyme; the same enzyme cutting twice has two labels
    const sites = [];
    for (const x of base) x.sites.forEach(s => sites.push({ name: x.enzyme.name, enzyme: x.enzyme.name, pos: s.cutTop, count: x.sites.length }));
    sites.sort((a, b) => a.pos - b.pos);
    function paint() {
      map.setMarked(sites.filter(s => chosen.includes(s.enzyme)).map(s => s.pos));
    }
    function toggle(name) {
      chosen = chosen.includes(name) ? chosen.filter(n => n !== name) : chosen.concat(name).slice(-max);
      map.setSites(sites.filter(s => chosen.includes(s.enzyme)));
      paint();
      if (options.onChange) options.onChange(chosen.slice());
    }
    map.setDoc(doc);
    map.setSites(sites.filter(s => chosen.includes(s.enzyme)));       // only the enzymes picked in the box below, so the map stays clear
    paint();
    return { destroy() { container.textContent = ''; container.classList.remove('sp'); }, selected: () => chosen.slice() };
  }

  V.createSitePicker = createSitePicker;
})(self);
