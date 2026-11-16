// Builds a synthetic Sanger trace for tests: one Gaussian peak per base, a chosen spacing, optional second peaks and blobs.
// Hand-checkable: with spacing 10 and sigma 2 the half-height width of a peak is 2.355 x 2 = 4.7 scan points, under half the spacing.
function make(bases, o) {
  o = o || {};
  const sp = o.spacing || 10, sigma = o.sigma || 2, height = o.height || 1000;
  const n = bases.length, length = (n + 2) * sp;
  const traces = { A: new Array(length).fill(0), C: new Array(length).fill(0), G: new Array(length).fill(0), T: new Array(length).fill(0) };
  const peaks = [];
  const add = (ch, centre, h, s) => { for (let i = 0; i < length; i++) traces[ch][i] += h * Math.exp(-((i - centre) ** 2) / (2 * s * s)); };
  for (let k = 0; k < n; k++) {
    const c = (k + 1) * sp;
    peaks.push(c);
    const b = bases[k];
    const wide = o.blobs && o.blobs.some(r => k >= r[0] && k < r[1]);
    if ('ACGT'.includes(b)) add(b, c, height, wide ? (o.blobSigma || 12) : sigma);
    const sec = o.second && o.second[k];
    if (sec) add(sec[0], c, height * sec[1], sigma);
  }
  const quality = o.quality ? o.quality.slice() : new Array(n).fill(40);
  for (const ch of 'ACGT') traces[ch] = traces[ch].map(Math.round);
  return { name: o.name || 'synthetic', bases, quality, peaks, traces, length, order: 'GATC' };
}
module.exports = { make };
