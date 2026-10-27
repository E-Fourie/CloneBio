// The named lists of enzymes the Cut sites view can show: the built-in ones, and lists people make themselves.
(function (root, factory) {
  const enz = (typeof module === 'object' && module.exports) ? require('./enzymes.js') : root.CloneBio.enzymes;
  const api = factory(enz);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).enzymelists = api;
})(typeof self !== 'undefined' ? self : this, function (enz) {
  // [value, label] for each built-in list. a list is always chosen: untick lists in Settings to hide them.
  const BUILTIN = [
    ['unique6', 'Unique cutters, 6+ bp sites'],
    ['unique', 'All unique cutters'],
    ['dual', 'Unique and dual cutters'],
    ['preset', 'Common Lab Set'],
    ['gg', 'Golden Gate enzymes'],
    ['neb', 'NEB enzymes']
  ];
  // The Type IIS enzymes used for Golden Gate assembly, under every name they are sold by.
  const GG = ['BsaI', 'Eco31I', 'BsmBI', 'Esp3I', 'BbsI', 'BpiI', 'SapI', 'BspQI', 'LguI', 'PciSI', 'PaqCI', 'AarI', 'BtgZI'];

  const lookup = new Map(enz.catalog.map(e => [e.name.toLowerCase(), e.name]));

  // Reads a typed list ("EcoRI, BamHI HindIII") into recognised enzyme names (in order, no repeats) and the words that
  // are not enzymes in the catalogue.
  function parse(text) {
    const names = [], unknown = [];
    for (const tok of String(text || '').split(/[\s,;+]+/).filter(Boolean)) {
      const n = lookup.get(tok.toLowerCase());
      if (n) { if (!names.includes(n)) names.push(n); } else if (!unknown.includes(tok)) unknown.push(tok);
    }
    return { names, unknown };
  }

  // The lists offered in a dropdown, as [value, label]: the built-in ones that are not switched off, then the person's own.
  function options(hidden, custom) {
    const off = new Set(hidden || []);
    return BUILTIN.filter(([v]) => !off.has(v)).concat((custom || []).map(l => ['list:' + l.id, l.name + ' (mine)']));
  }

  return { BUILTIN, GG, parse, options };
});
