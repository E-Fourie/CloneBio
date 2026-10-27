// A small thank-you from the author. Type "efourie" anywhere outside a text box.
(function () {
  const WORD = 'efourie';
  let typed = '';

  function drawHelix(svg) {
    const NS = 'http://www.w3.org/2000/svg';
    let html = '';
    for (let i = 0; i < 20; i++) {
      const y = 10 + i * 9, p = (i / 20) * Math.PI * 4;
      const x1 = 60 + Math.sin(p) * 38, x2 = 60 - Math.sin(p) * 38;
      html += '<line x1="' + x1.toFixed(1) + '" y1="' + y + '" x2="' + x2.toFixed(1) + '" y2="' + y + '" stroke="#9aa5b4" stroke-width="2"/>' +
        '<circle cx="' + x1.toFixed(1) + '" cy="' + y + '" r="5" fill="#98c6c3"/>' +
        '<circle cx="' + x2.toFixed(1) + '" cy="' + y + '" r="5" fill="#f59e0b"/>';
    }
    svg.setAttribute('xmlns', NS);
    svg.innerHTML = html;
  }

  document.addEventListener('keydown', e => {
    const t = e.target;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable || (t.closest && t.closest('.sv-scroll')))) return;
    if (e.key.length !== 1) return;
    typed = (typed + e.key.toLowerCase()).slice(-WORD.length);
    if (typed === WORD) {
      typed = '';
      const dlg = document.getElementById('dlg-egg');
      drawHelix(document.getElementById('helix'));
      if (dlg && !dlg.open) dlg.showModal();
    }
  });
  const close = document.getElementById('btn-egg-close');
  if (close) close.addEventListener('click', () => document.getElementById('dlg-egg').close());

  if (typeof console !== 'undefined') console.log('%cCloneBio — made by E. Fourie', 'color:#98c6c3;font-weight:bold');
})();
