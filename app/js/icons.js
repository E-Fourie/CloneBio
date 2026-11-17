// Small line icons for the top bar, drawn for CloneBio (plain strokes, no outside artwork). Each is a 24x24
// SVG that takes its colour from the button around it.
(function (root) {
  const svg = body => '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + body + '</svg>';
  // the app's own logo, the same drawing as build/icon.svg (the Dock and taskbar icon), so it looks the same everywhere
  const LOGO = '<svg class="logo-svg" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" aria-hidden="true"><rect width="512" height="512" rx="112" fill="#98c6c3"/><circle cx="256" cy="256" r="136" fill="none" stroke="#12303a" stroke-width="40" stroke-dasharray="760 94" stroke-linecap="round" transform="rotate(-70 256 256)"/><circle cx="256" cy="256" r="60" fill="#ffffff"/></svg>';
  // a cog: eight teeth round a hub
  const COG = (() => {
    const pt = (r, deg) => { const a = deg * Math.PI / 180; return (12 + r * Math.sin(a)).toFixed(2) + ' ' + (12 - r * Math.cos(a)).toFixed(2); };
    let d = '';
    for (let i = 0; i < 8; i++) { const a = i * 45; d += (i ? 'L' : 'M') + pt(7, a - 15) + 'L' + pt(9.6, a - 9) + 'L' + pt(9.6, a + 9) + 'L' + pt(7, a + 15); }
    return '<path d="' + d + 'Z"/><circle cx="12" cy="12" r="2.8"/>';
  })();
  root.CloneBioIcons = {
    logo: LOGO,
    plus: svg('<path d="M12 5v14M5 12h14"/>'),
    open: svg('<path d="M3 7.5A1.5 1.5 0 0 1 4.5 6h4.3l2 2.2h8.7A1.5 1.5 0 0 1 21 9.7v8.8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5z"/>'),
    save: svg('<path d="M5 4h11l3 3v13H5z"/><path d="M8 4v5h7V4M8 20v-6h8v6"/>'),
    gel: svg('<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M8 8h2M8 12h2M8 16h2M14 10h2M14 14h2"/>'),
    gelimg: svg('<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M6 7.5h2.5M10.7 7.5h2.5M15.5 7.5h2.5M6 12.5h2.5M10.7 15.5h2.5M15.5 11h2.5M6 16.5h2.5"/>'),
    plate: svg('<rect x="3" y="5" width="18" height="14" rx="2.5"/><circle cx="7.5" cy="9.5" r="1.1"/><circle cx="12" cy="9.5" r="1.1"/><circle cx="16.5" cy="9.5" r="1.1"/><circle cx="7.5" cy="14.5" r="1.1"/><circle cx="12" cy="14.5" r="1.1"/><circle cx="16.5" cy="14.5" r="1.1"/>'),
    cells: svg('<circle cx="8" cy="8.5" r="3.6"/><circle cx="16.5" cy="9" r="3"/><circle cx="11" cy="16.5" r="3.8"/><circle cx="18" cy="17" r="2.2"/>'),
    primers: svg('<path d="M4 9h13m-3-3 3 3-3 3M20 15H7m3-3-3 3 3 3"/>'),
    keys: svg('<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10h.01M10 10h.01M13 10h.01M16 10h.01M7 14h10"/>'),
    sun: svg('<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M5.6 18.4 7 17M17 7l1.4-1.4"/>'),
    moon: svg('<path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z"/>'),
    system: svg('<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>'),
    folders: svg('<path d="M3 9a1.5 1.5 0 0 1 1.5-1.5h4l2 2h8A1.5 1.5 0 0 1 20 11v6.5A1.5 1.5 0 0 1 18.5 19h-14A1.5 1.5 0 0 1 3 17.5z"/><path d="M7 6h4l2 2"/>'),
    align: svg('<path d="M4 7h9M4 12h13M4 17h7M16 7h4M20 17h-5"/>'),
    cloning: svg('<circle cx="12" cy="12" r="7"/><path d="M12 5v4M12 15v4M5 12h4M15 12h4"/>'),
    sidebar: svg('<rect x="3" y="5" width="18" height="14" rx="2.5"/><path d="M9.5 5v14"/>'),
    search: svg('<circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.2-4.2"/>'),
    ring: svg('<circle cx="12" cy="12" r="7.5"/><path d="M12 4.5a7.5 7.5 0 0 1 6.5 3.8" stroke-width="3.2"/>'),
    bar: svg('<rect x="3" y="9.5" width="18" height="5" rx="2.5"/><path d="M8 9.5v5M13 9.5v5" stroke-width="1.2"/>'),
    protein: svg('<path d="M4 15c2.4 0 2.4-6 4.8-6s2.4 6 4.8 6 2.4-6 4.8-6" /><circle cx="19.5" cy="9" r="1.2"/>'),
    trace: svg('<path d="M3 17c2.5 0 2.5-10 5-10s2.5 10 5 10 2.5-6 4-6 2 6 4 6"/>'),
    pin: svg('<path d="M9 4h6l-1 5.5 3 3.5H7l3-3.5zM12 13v7"/>'),
    check: svg('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
    help: svg('<circle cx="12" cy="12" r="9"/><path d="M9.6 9.4a2.5 2.5 0 1 1 3.5 2.3c-.7.4-1.1.9-1.1 1.7M12 17h.01"/>'),
    gear: svg(COG),
    info: svg('<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>')
  };
})(self);
