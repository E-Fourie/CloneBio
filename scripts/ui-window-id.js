ObjC.import('CoreGraphics'); ObjC.import('Foundation');
const arr = $.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly, 0);
const n = $.CFArrayGetCount(arr); const out=[];
for (let i=0;i<n;i++){ const d = ObjC.deepUnwrap(ObjC.castRefToObject($.CFArrayGetValueAtIndex(arr,i)));
  if (/clonebio/i.test(d.kCGWindowOwnerName||'')) out.push(`${d.kCGWindowNumber} ${d.kCGWindowName||''} ${JSON.stringify(d.kCGWindowBounds)}`); }
out.join('\n');
