// Short peptide tags, protease sites and signals in common use, written as their amino-acid sequence. They are found in DNA by reading all six
// frames (Features tab), so any codons will do. `cut` marks where a protease cuts, counted in residues from the start of the site.
(function (root) {
  const tags = [
    { name: '6xHis tag', seq: 'HHHHHH' },
    { name: 'FLAG tag', seq: 'DYKDDDDK' },
    { name: '3xFLAG tag', seq: 'DYKDHDGDYKDHDIDYKDDDDK' },
    { name: 'HA tag', seq: 'YPYDVPDYA' },
    { name: 'Myc tag', seq: 'EQKLISEEDL' },
    { name: 'V5 tag', seq: 'GKPIPNPLLGLDST' },
    { name: 'Strep-tag II', seq: 'WSHPQFEK' },
    { name: 'S-tag', seq: 'KETAAAKFERQHMDS' },
    { name: 'T7 tag', seq: 'MASMTGGQQMG' },
    { name: 'HSV tag', seq: 'QPELAPEDPED' },
    { name: 'E-tag', seq: 'GAPVPYPDPLEPR' },
    { name: 'Avi tag', seq: 'GLNDIFEAQKIEWHE' },
    { name: 'SpyTag', seq: 'AHIVMVDAYKPTK' },
    { name: 'HiBiT', seq: 'VSGWRLFKKIS' },
    { name: 'Calmodulin-binding peptide', seq: 'KRRWKKNFIAVSAANRFKKISSSGAL' },
    { name: 'SV40 NLS', seq: 'PKKKRKV' },
    { name: 'Thrombin site', seq: 'LVPRGS', cut: 4 },
    { name: 'TEV site', seq: 'ENLYFQG', cut: 6 },
    { name: 'PreScission site', seq: 'LEVLFQGP', cut: 6 },
    { name: 'Factor Xa site', seq: 'IEGR', cut: 4 },
    { name: 'Enterokinase site', seq: 'DDDDK', cut: 5 }
  ];
  if (typeof module === 'object' && module.exports) module.exports = tags;
  else (root.CloneBioData = root.CloneBioData || {}).proteinTags = tags;
})(typeof self !== 'undefined' ? self : this);
