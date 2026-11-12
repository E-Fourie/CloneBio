const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const links = require('../electron/links.js');

test('listed hosts open at once', () => {
  for (const u of ['https://github.com/E-Fourie/CloneBio', 'https://www.ncbi.nlm.nih.gov/nuccore/J01749', 'https://blast.ncbi.nlm.nih.gov/Blast.cgi', 'HTTPS://GITHUB.COM/x'])
    assert.equal(links.classify(u), 'open', u);
});
test('other https hosts ask first, including look-alikes', () => {
  for (const u of ['https://example.org/', 'https://github.com.evil.example/', 'https://evilgithub.com/', 'https://ncbi.nlm.nih.gov.evil.example/'])
    assert.equal(links.classify(u), 'ask', u);
});
test('anything that is not a clean https address is refused', () => {
  for (const u of ['http://github.com/', 'file:///etc/passwd', 'javascript:alert(1)', 'https://user:pw@github.com/', 'https://', '', null, 42])
    assert.equal(links.classify(u), 'refuse', String(u));
});
test('main.js routes every external open through the allow-list and confirms BLAST', () => {
  const src = fs.readFileSync(path.join(__dirname, '..', 'electron', 'main.js'), 'utf8');
  assert.ok(!/test\(url\)\) shell\.openExternal/.test(src), 'window-open handlers must not open any https address directly');
  assert.match(src, /Send this sequence to NCBI\?/);
  assert.ok(src.indexOf('Send this sequence to NCBI?') < src.indexOf('blastLib.create'), 'the confirmation comes before the request is built');
});
