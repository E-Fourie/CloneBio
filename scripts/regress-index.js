// Refreshes the SHA-256 values in test/regress/index.json after a regression input file was added or minimised (Wave 0 spec 03, section 11).
// New files need an entry (id, file, area) added by hand first; this script only recomputes the hashes and sorts the list.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

const dir = path.join(__dirname, '..', 'test', 'regress');
const p = path.join(dir, 'index.json');
const idx = JSON.parse(fs.readFileSync(p, 'utf8'));
for (const e of idx.entries) e.sha256 = crypto.createHash('sha256').update(fs.readFileSync(path.join(dir, e.file))).digest('hex');
idx.entries.sort((a, b) => a.file.localeCompare(b.file));
fs.writeFileSync(p, JSON.stringify(idx, null, 2) + '\n');
console.log(idx.entries.length + ' entries');
