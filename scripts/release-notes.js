#!/usr/bin/env node
// Writes the plain-language release notes of one version from CHANGELOG.md (Wave 2 slice C, G10).
//   node scripts/release-notes.js 0.4.0          prints the notes as plain text
//   node scripts/release-notes.js unreleased     prints the section for what is not yet released
// Exit code 0 done, 1 unknown version or no changelog, 2 usage. The notes are made only from what the changelog says.
'use strict';
const fs = require('node:fs');
const path = require('node:path');

// parse(text) -> [{ version, date, sections: [{ name, items: [text] }] }], newest first as written; the Unreleased section has version 'Unreleased'
function parse(text) {
  const out = [];
  let rel = null, sec = null;
  for (const line of String(text).split(/\r\n|\r|\n/)) {
    let m;
    if ((m = /^## (Unreleased)\s*$/i.exec(line))) { rel = { version: 'Unreleased', date: null, sections: [] }; out.push(rel); sec = null; }
    else if ((m = /^## Version (\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?) \((\d{4}-\d{2}-\d{2})\)\s*$/.exec(line))) { rel = { version: m[1], date: m[2], sections: [] }; out.push(rel); sec = null; }
    else if (/^## /.test(line)) { rel = null; sec = null; }
    else if (rel && (m = /^### (New|Better|Fixed)\s*$/.exec(line))) { sec = { name: m[1], items: [] }; rel.sections.push(sec); }
    else if (rel && sec && (m = /^- (.+)$/.exec(line))) sec.items.push(m[1].trim());
    else if (rel && sec && /^\s+\S/.test(line) && sec.items.length) sec.items[sec.items.length - 1] += ' ' + line.trim();
  }
  return out;
}

// notes(releases, version) -> text or null
function notes(releases, version) {
  const want = /^unreleased$/i.test(version) ? 'Unreleased' : String(version).replace(/^v/, '');
  const r = releases.find(x => x.version === want);
  if (!r) return null;
  const title = r.version === 'Unreleased' ? 'CloneBio, not yet released' : 'CloneBio ' + r.version + (r.date ? ' (' + r.date + ')' : '');
  const lines = [title, '='.repeat(title.length), ''];
  for (const s of r.sections) {
    const items = s.items.filter(i => !/^Nothing recorded yet/.test(i));
    if (!items.length) continue;
    lines.push(s.name === 'New' ? 'What is new' : s.name === 'Better' ? 'What works better' : 'What was fixed');
    for (const i of items) lines.push('  - ' + i.replace(/`/g, ''));
    lines.push('');
  }
  lines.push('CloneBio is free and runs on your own computer. Download it from the releases page of the project and check the file against the checksums listed there.');
  return lines.join('\n') + '\n';
}

function main(argv, readFile) {
  if (argv.length !== 1 || /^-/.test(argv[0])) return { code: 2, out: 'Usage: node scripts/release-notes.js <version | unreleased>\n' };
  let text;
  try { text = (readFile || (f => fs.readFileSync(f, 'utf8')))(path.join(__dirname, '..', 'CHANGELOG.md')); } catch (e) { return { code: 1, out: 'CHANGELOG.md could not be read.\n' }; }
  const n = notes(parse(text), argv[0]);
  return n === null ? { code: 1, out: 'No section for "' + argv[0] + '" in CHANGELOG.md.\n' } : { code: 0, out: n };
}

if (require.main === module) { const r = main(process.argv.slice(2)); (r.code ? process.stderr : process.stdout).write(r.out); process.exit(r.code); }
module.exports = { parse, notes, main };
