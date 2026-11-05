// The person's default choices for everything that has a choice, kept in Settings (this computer's profile).
//
//   CloneBio.defaults.get('codonHost')   the saved value, or the built-in default below
//   CloneBio.defaults.LIST               what Settings shows: [{ key, group, label, kind, options?, help? }]
// A tool reads its starting value here when it opens; changing a tool's own control afterwards does not change the default.
(function (root) {
  const CB = root.CloneBio;

  const DEFAULTS = {
    codonHost: 'e_coli', codonMode: 'most', codonSeed: 1, codonAvoid: '',
    enzymeFilter: 'unique6',
    gelLadder: 'invitrogen-1kb-plus', gelPercent: 1, gelStain: 'white',
    gelImgPolarity: 'auto', gelImgSensitivity: 50, gelImgBackground: 8, gelImgSubtract: true, gelImgLabelAngle: 45,
    gelImgSaveAs: 'tiff', gelImgTiff: 'rgb8', gelImgDpi: 300, gelImgMarkup: true, gelImgOutlines: false,
    ggEnzyme: 'BsaI',
    overlapBases: 25, overlapMin: 15,
    blastProgram: 'megablast', blastNucleotideDb: 'core_nt', blastProteinDb: 'nr',
    alignMatch: 5, alignMismatch: -4, alignGapOpen: 10, alignGapExtend: 0.5,
    hydropathyWindow: 9
  };

  function get(key) {
    const st = CB.libraryStore;
    return st ? st.getSetting(key, DEFAULTS[key]) : DEFAULTS[key];
  }

  // Option lists are built when Settings opens, so they always match the data that is loaded.
  function list() {
    const codon = CB.codon ? CB.codon.list().map(t => [t.id, t.name]) : [];
    const lists = CB.enzymelists ? CB.enzymelists.options(CB.libraryStore ? CB.libraryStore.getSetting('hiddenLists', []) : [], CB.libraryStore ? CB.libraryStore.getSetting('enzymeLists', []) : []) : [];
    const ladders = CB.gel ? CB.gel.LADDERS.map(l => [l.id, l.name]) : [];
    const gels = CB.gel ? CB.gel.GELS.map(g => [String(g.percent), g.percent + '%']) : [];
    return [
      { key: 'codonHost', group: 'Codons and proteins', label: 'Host for codon choice', kind: 'select', options: codon, help: 'Used when a protein is turned into DNA, when codon adaptation is shown, and in the cloning wizards.' },
      { key: 'codonMode', group: 'Codons and proteins', label: 'Codon choice', kind: 'select', options: [['most', 'Always the favourite codon'], ['weighted', 'Mixed in proportion to host use']] },
      { key: 'codonSeed', group: 'Codons and proteins', label: 'Seed for mixed codon choice', kind: 'number', min: 1, help: 'The same seed gives the same DNA every time.' },
      { key: 'codonAvoid', group: 'Codons and proteins', label: 'Enzyme sites to avoid by default', kind: 'enzymes', help: 'The cloning wizards add the enzymes they use.' },
      { key: 'hydropathyWindow', group: 'Codons and proteins', label: 'Hydropathy window (residues)', kind: 'number', min: 3, max: 41 },
      { key: 'enzymeFilter', group: 'Enzymes', label: 'Enzymes shown on a new map', kind: 'select', options: lists },
      { key: 'gelLadder', group: 'Simulate Gel', label: 'Gel ladder', kind: 'select', options: ladders },
      { key: 'gelPercent', group: 'Simulate Gel', label: 'Agarose', kind: 'select', options: gels },
      { key: 'gelStain', group: 'Simulate Gel', label: 'Gel picture', kind: 'select', options: [['white', 'White bands on dark'], ['orange', 'Orange bands on dark'], ['ink', 'Dark bands on light']] },
      { key: 'gelImgPolarity', group: 'Gel images', label: 'The bands are', kind: 'select', options: [['auto', 'Worked out from the picture'], ['dark', 'Dark on light'], ['bright', 'Light on dark']], help: 'Auto looks at the picture itself. Pick one only if it keeps guessing wrong for your pictures.' },
      { key: 'gelImgSensitivity', group: 'Gel images', label: 'Band detection sensitivity (0 to 100)', kind: 'number', min: 0, max: 100, help: 'Higher finds fainter bands, and more false ones.' },
      { key: 'gelImgBackground', group: 'Gel images', label: 'Background window (% of the lane)', kind: 'number', min: 2, max: 40 },
      { key: 'gelImgSubtract', group: 'Gel images', label: 'Take away the background before finding bands', kind: 'select', options: [['true', 'Yes'], ['false', 'No']] },
      { key: 'gelImgLabelAngle', group: 'Gel images', label: 'Lane labels are written at', kind: 'select', options: [['0', 'Flat (0°)'], ['45', 'Slanted (45°)'], ['90', 'Upright (90°)']] },
      { key: 'gelImgSaveAs', group: 'Gel images', label: 'Save as', kind: 'select', options: [['tiff', 'TIFF'], ['png', 'PNG'], ['jpeg', 'JPEG']], help: 'What the first Save offers. The file type you pick in the Save window wins.' },
      { key: 'gelImgTiff', group: 'Gel images', label: 'TIFF type', kind: 'select', options: [['rgb8', '8-bit colour, as shown'], ['g16v', '16-bit grey, as shown (no markup)'], ['g16r', '16-bit grey, the raw data']] },
      { key: 'gelImgDpi', group: 'Gel images', label: 'Resolution written into the file (DPI)', kind: 'number', min: 36, max: 2400 },
      { key: 'gelImgMarkup', group: 'Gel images', label: 'Saved pictures include annotations and lane labels', kind: 'select', options: [['true', 'Yes'], ['false', 'No']] },
      { key: 'gelImgOutlines', group: 'Gel images', label: 'Saved pictures include lane outlines and band boxes', kind: 'select', options: [['true', 'Yes'], ['false', 'No']] },
      { key: 'ggEnzyme', group: 'Cloning', label: 'Golden Gate enzyme', kind: 'select', options: (CB.enzymelists && CB.enzymes ? CB.enzymelists.GG.filter(n => CB.enzymes.byName[n]).concat(CB.enzymes.prototypes.filter(x => CB.enzymes.isTypeIIS(x) && !CB.enzymelists.GG.includes(x.name)).map(x => x.name).sort()) : ['BsaI']).map(n => [n, n]), help: 'Only Type IIS enzymes, which cut outside their own site, can be used.' },
      { key: 'overlapBases', group: 'Cloning', label: 'Overlap assembly: overlap at each joint (bases)', kind: 'number', min: 10, max: 80 },
      { key: 'overlapMin', group: 'Cloning', label: 'Smallest overlap to accept (bases)', kind: 'number', min: 8, max: 60 },
      { key: 'blastProgram', group: 'BLAST', label: 'DNA search type', kind: 'select', options: [['megablast', 'Megablast (very similar sequences)'], ['blastn', 'blastn (somewhat similar sequences)']] },
      { key: 'blastNucleotideDb', group: 'BLAST', label: 'DNA database', kind: 'select', options: [['core_nt', 'Core nucleotide (core_nt)'], ['refseq_select', 'RefSeq Select']] },
      { key: 'blastProteinDb', group: 'BLAST', label: 'Protein database', kind: 'select', options: [['nr', 'nr (all non-redundant proteins)'], ['swissprot', 'Swiss-Prot (curated)']] },
      { key: 'alignMatch', group: 'Alignment', label: 'DNA match score', kind: 'number', step: 'any' },
      { key: 'alignMismatch', group: 'Alignment', label: 'DNA mismatch score', kind: 'number', step: 'any' },
      { key: 'alignGapOpen', group: 'Alignment', label: 'Gap opening cost', kind: 'number', step: 'any' },
      { key: 'alignGapExtend', group: 'Alignment', label: 'Gap extension cost', kind: 'number', step: 'any' }
    ];
  }

  CB.defaults = { DEFAULTS, get, list };
})(self);
