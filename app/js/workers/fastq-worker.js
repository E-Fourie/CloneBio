// Runs the read-file summary and the barcode report (core/fastqreport.js) off the page's main thread, so a big file does not freeze the window.
//   { id, type: 'summary', text, options }                    -> { id, result } or { id, error, code, line }
//   { id, type: 'barcodes', text, barcodes, options }         -> the same
importScripts('../core/dna.js', '../core/readers.js', '../core/fastqreport.js');
self.onmessage = e => self.CloneBio.fastqreport.handle(e.data, m => self.postMessage(m));
