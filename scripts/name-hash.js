// Prints the hash of a name for ci/name-hashes.json (Wave 0 spec 03, section 13.2). Type the name on your own terminal; never commit it.
//   node scripts/name-hash.js "<name>" [kind]     kind is product, tool, service or source (default product)
// The key is the name lowercased with everything that is not a letter or digit removed, so "Two Words", "two-words" and "twowords" are one entry.
'use strict';
const { hashKey } = require('./scan-names.js');
const fs = require('node:fs');
const path = require('node:path');

const name = process.argv[2];
if (!name) { console.error('usage: node scripts/name-hash.js "<name>" [kind]'); process.exit(2); }
const file = path.join(__dirname, '..', 'ci', 'name-hashes.json');
const list = JSON.parse(fs.readFileSync(file, 'utf8'));
const hash = hashKey(list.salt, name.toLowerCase().replace(/[^a-z0-9]/g, ''));
console.log(hash);
if (process.argv.includes('--write')) {
  if (list.entries.some(e => e.hash === hash)) { console.error('already listed'); process.exit(0); }
  list.entries.push({ hash, kind: process.argv[3] && process.argv[3] !== '--write' ? process.argv[3] : 'product', added: new Date().toISOString().slice(0, 10), ref: 'WAVE0-F14' });
  list.entries.sort((a, b) => a.hash.localeCompare(b.hash));
  fs.writeFileSync(file, JSON.stringify(list, null, 2) + '\n');
  console.log('added');
}
