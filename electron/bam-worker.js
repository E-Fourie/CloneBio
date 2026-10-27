// Runs the BAM reading off the main thread, so a large file does not freeze the window.
const { parentPort, workerData } = require('node:worker_threads');
const bam = require('./bam.js');
try {
  const r = workerData.mode === 'header' ? bam.header(workerData.path) : bam.analyze(workerData.path, workerData.options);
  parentPort.postMessage({ ok: r });
} catch (e) { parentPort.postMessage({ error: e.message }); }
