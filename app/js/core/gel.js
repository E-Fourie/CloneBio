// @ts-check
// The numbers behind a simulated agarose gel: standard ladders, how far a fragment of a given size runs in a
// given gel, and how bright its band is. Drawing is done elsewhere (views/gel-view.js).
//
// A band's position is a fraction of the gel's length: 0 at the well, 1 at the front. Real gels depend on
// voltage, buffer and stain, so this is a guide to what to expect, not a measurement.
(/** @param {{ CloneBio?: any, CloneBioData?: any }} root @param {Function} factory */ function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).gel = api;
})(typeof self !== 'undefined' ? self : this, function () {
  // Band sizes in bp as published by the manufacturers. Check them against the datasheet for your lot, and
  // use a custom ladder if yours differs.
  // `bright` lists band sizes loaded as reference bands, which show brighter than the rest.
  const LADDERS = [
    { id: 'invitrogen-1kb-plus', name: 'Invitrogen 1 Kb Plus (10787018)', bands: [15000, 10000, 8000, 7000, 6000, 5000, 4000, 3000, 2000, 1500, 1000, 850, 650, 500, 400, 300, 200, 100], bright: [1500], source: 'Invitrogen 1 Kb Plus DNA Ladder product information sheet MAN0000898 Rev. A.0 (catalog 10787018): 18 fragments, 100 to 15,000 bp, reference band at 1,500 bp; compared on 2026-11-18' },
    { id: 'neb-1kb-plus', name: 'NEB 1 kb Plus', bands: [10002, 8001, 6001, 5001, 4001, 3001, 2017, 1517, 1200, 1000, 900, 800, 700, 600, 500, 400, 300, 200, 100], bright: [3001, 1000, 500], source: 'NEB 1 kb Plus DNA Ladder N3200 product page (neb.com, Properties & Usage, fragment table), compared on 2026-11-21: 19 fragments 10002, 8001, 6001, 5001, 4001, 3001, 2017, 1517, 1200, 1000, 900, 800, 700, 600, 500/517 (one comigrating fragment, drawn at 500), 400, 300, 200, 100; the 0.5, 1.0 and 3.0 kb bands are the brighter reference bands' },
    { id: 'neb-1kb', name: 'NEB 1 kb', bands: [10002, 8001, 6001, 5001, 4001, 3001, 2000, 1500, 1000, 500], bright: [3001], source: 'NEB 1 kb DNA Ladder N3232 product page (neb.com, Properties & Usage, fragment table), compared on 2026-11-21: 10 bands 10002, 8001, 6001, 5001, 4001, 3001, 2000, 1500, 1000, 517 and 500 (the last two run together, drawn at 500); the 3.0 kb band is the brighter reference band' },
    { id: 'neb-100bp', name: 'NEB 100 bp', bands: [1517, 1200, 1000, 900, 800, 700, 600, 500, 400, 300, 200, 100], bright: [1000, 500], source: 'NEB 100 bp DNA Ladder N3231 product page (neb.com, Properties & Usage, fragment table), compared on 2026-11-21: 12 bands 1517, 1200, 1000, 900, 800, 700, 600, 500/517 (one comigrating fragment, drawn at 500), 400, 300, 200, 100; the 500 and 1000 bp bands are the brighter reference bands' },
    { id: 'thermo-1kb-plus', name: 'Thermo GeneRuler 1 kb Plus', bands: [20000, 10000, 7000, 5000, 4000, 3000, 2000, 1500, 1000, 700, 500, 400, 300, 200, 75], bright: [5000, 1500, 500], source: 'Thermo Scientific GeneRuler 1 kb Plus DNA Ladder user guide, Pub. No. MAN0013047 Rev. D.00 (catalog SM1331, SM1332): 15 fragments, 75 to 20,000 bp, reference bands at 5,000, 1,500 and 500 bp; compared on 2026-11-18' },
    { id: 'thermo-1kb', name: 'Thermo GeneRuler 1 kb', bands: [10000, 8000, 6000, 5000, 4000, 3500, 3000, 2500, 2000, 1500, 1000, 750, 500, 250], bright: [6000, 3000, 1000], source: 'Thermo Scientific GeneRuler 1 kb DNA Ladder user guide, Pub. No. MAN0013004 Rev. D.00 (catalog SM0311, SM0312): 14 fragments, 250 to 10,000 bp, reference bands at 6,000, 3,000 and 1,000 bp; the earlier code had an extra 20,000 bp band that the sheet does not list; compared on 2026-11-18' },
    { id: 'thermo-100bp-plus', name: 'Thermo GeneRuler 100 bp Plus', bands: [3000, 2000, 1500, 1200, 1000, 900, 800, 700, 600, 500, 400, 300, 200, 100], bright: [1000, 500], source: 'Thermo Scientific GeneRuler 100 bp Plus DNA Ladder user guide, Pub. No. MAN0013008 Rev. D.00 (catalog SM0321, SM0322): 14 fragments, 100 to 3,000 bp, reference bands at 1,000 and 500 bp; compared on 2026-11-18' },
    { id: 'lambda-hindiii', name: 'Lambda HindIII', bands: [23130, 9416, 6557, 4361, 2322, 2027, 564, 125], source: 'Thermo Scientific Lambda DNA/HindIII Marker, 2 user guide, Pub. No. MAN0012986 Rev. C.00 (catalog SM0101, SM0102): 8 fragments 23130, 9416, 6557, 4361, 2322, 2027, 564, 125 bp (they sum to 48,502 bp); cross-checked against the HindIII sites of NCBI J02459.1, which gives 23130, 9416, 4361, 2322, 2027, 564 and a 6682 bp fragment that the marker splits into 6557 + 125 (the reference sequence has no site between them); compared on 2026-11-18' }
  ];
  const ladderById = id => LADDERS.find(l => l.id === id) || LADDERS[0];

  // Agarose percentages with the sizes that run at the top and bottom of the useful range. Between them,
  // distance is proportional to the log of the size; beyond them bands bunch up near the well or the front.
  const GELS = [
    { percent: 0.5, top: 30000, bottom: 1000 },
    { percent: 0.7, top: 12000, bottom: 800 },
    { percent: 1.0, top: 10000, bottom: 500 },
    { percent: 1.2, top: 7000, bottom: 400 },
    { percent: 1.5, top: 3000, bottom: 200 },
    { percent: 2.0, top: 2000, bottom: 100 },
    { percent: 3.0, top: 1000, bottom: 50 }
  ];
  const gelFor = percent => GELS.reduce((best, g) => (Math.abs(g.percent - percent) < Math.abs(best.percent - percent) ? g : best), GELS[2]);

  // The useful range of a gel spans LEAD..TAIL of its length; the rest is room for bands outside it.
  // A fragment smaller than the range keeps running at nearly the same steady pace (it does not bunch up: only the largest fragments do), easing
  // off only as it nears the front, so the small ladder bands stay apart.
  const LEAD = 0.04, TAIL = 0.70, FRONT = 0.97;

  // How far a fragment of `size` bp runs, as a fraction of the gel's length (0 well ... 1 front).
  // Strictly increasing as the size falls, continuous, and always within [0, 1].
  function migration(size, percent) {
    const g = gelFor(percent);
    const a = Math.log10(g.top), b = Math.log10(g.bottom);
    const u = (a - Math.log10(Math.max(1, size))) / (a - b);     // 0 at the top of the range, 1 at the bottom
    if (u < 0) return LEAD * Math.exp(u * 1.5);                    // bigger than the range: bunched near the well
    if (u > 1) { const room = FRONT - TAIL, pace = 0.9 * (TAIL - LEAD); return TAIL + room * Math.tanh(pace * (u - 1) / room); }   // smaller: on towards the front
    return LEAD + (TAIL - LEAD) * u;
  }

  // Groups equal sizes into one band. Input: [{ size, count? }]. Output: [{ size, count, mass }] biggest first.
  function mergeBands(items) {
    const bySize = new Map();
    for (const it of items) {
      const size = Math.round(it.size);
      if (!(size > 0)) continue;
      bySize.set(size, (bySize.get(size) || 0) + (it.count || 1));
    }
    return [...bySize.entries()].map(([size, count]) => ({ size, count, mass: size * count })).sort((a, b) => b.size - a.size);
  }

  // Brightness 0..1 of each band in a lane. A stain binds DNA by mass, so for equal amounts of every
  // fragment a longer one is brighter; the brightest band is 1 and none falls below `floor`.
  function withIntensity(bands, floor) {
    const f = floor == null ? 0.12 : floor;
    const max = Math.max(1, ...bands.map(b => b.mass));
    return bands.map(b => Object.assign({}, b, { intensity: Math.max(f, Math.min(1, b.mass / max)) }));
  }

  // Ladder lane: bands at fixed brightness, since each ladder is loaded by mass.
  function ladderLane(ladder) {
    const bright = new Set(ladder.bright || []);
    return ladder.bands.map(size => ({ size, count: 1, mass: size, intensity: bright.size ? (bright.has(size) ? 1 : 0.62) : 0.75 }));
  }

  // Everything a drawing needs: lanes [{ label, kind, bands:[{size,count,intensity,y}] }] placed in a gel of `percent`.
  // `spread` (1 = as the gel runs) stretches the picture away from the wells (more than 1) or squeezes it towards them (less than 1), the way a longer or
  // shorter run would; bands never run off the front.
  function layout(lanes, percent, spread) {
    const k = spread > 0 ? spread : 1, at = y => (k === 1 ? y : Math.max(0, Math.min(0.985, LEAD + (y - LEAD) * k)));
    return lanes.map(l => Object.assign({}, l, { bands: l.bands.map(b => Object.assign({}, b, { y: at(migration(b.size, percent)) })) }));
  }

  // Reads "1000, 500; 250 100" into sizes. Returns { sizes, rejected }.
  function parseSizes(text) {
    const sizes = [], rejected = [];
    for (const tok of String(text || '').split(/[\s,;]+/).filter(Boolean)) {
      const v = Number(tok.replace(/[kK]$/, '')) * (/[kK]$/.test(tok) ? 1000 : 1);
      if (Number.isFinite(v) && v > 0 && v <= 1e7) sizes.push(Math.round(v)); else rejected.push(tok);
    }
    return { sizes, rejected };
  }

  return { LEAD, TAIL, LADDERS, ladderById, GELS, gelFor, migration, mergeBands, withIntensity, ladderLane, layout, parseSizes };
});
