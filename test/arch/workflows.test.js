// The CI files follow the plan (Wave 0 spec 03, section 15): per-commit work on Linux only, no secrets, short retention, macOS and Windows only on tags and manual runs.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const dir = path.join(__dirname, '..', '..', '.github', 'workflows');
const read = f => fs.readFileSync(path.join(dir, f), 'utf8');
const pkg = JSON.parse(fs.readFileSync(path.join(__dirname, '..', '..', 'package.json'), 'utf8'));

test('the workflows exist and none uses a secret or a personal token', () => {
  for (const f of ['check.yml', 'perf.yml', 'nightly.yml', 'build.yml']) {
    const t = read(f);
    assert.ok(!/secrets\./.test(t.replace(/github\.token/g, '')), f + ' uses a secret');
    assert.match(t, /permissions:\n  contents: read/, f + ' starts from read-only permissions');
  }
});

test('per-commit, perf and nightly jobs run on Linux only; macOS and Windows runners appear only in the tag and manual build', () => {
  for (const f of ['check.yml', 'perf.yml', 'nightly.yml']) {
    const t = read(f);
    assert.ok(!/macos|windows/i.test(t), f + ' must stay on Linux');
    assert.match(t, /runs-on: ubuntu-latest/);
    assert.match(t, /timeout-minutes:/);
  }
  const b = read('build.yml');
  assert.match(b, /tags: \['v\*'\]/);
  assert.ok(!/^\s+pull_request:/m.test(b) && !/^\s+branches:/m.test(b), 'the build is not per commit');
});

test('uploaded artefacts have short retention and the nightly one is only failing inputs', () => {
  for (const f of ['nightly.yml', 'build.yml']) for (const m of read(f).matchAll(/upload-artifact@v4[\s\S]*?(?=\n      - |\n  \w|$)/g)) assert.match(m[0], /retention-days: [17]\b/, f);
  assert.match(read('nightly.yml'), /path: nightly-failures\//);
});

test('every npm script the workflows call exists, and the packaged-app smoke test is a skipped hook until its script exists', () => {
  for (const f of ['check.yml', 'perf.yml', 'nightly.yml']) for (const m of read(f).matchAll(/npm run ([\w:-]+)/g)) assert.ok(pkg.scripts[m[1]], f + ' calls missing script ' + m[1]);
  assert.match(read('build.yml'), /if: hashFiles\('test\/e2e\/smoke\.js'\) != ''/);
});

// A workflow file that is not valid YAML is rejected by GitHub on every push, with no useful message: parse them all here.
test('every workflow file is valid YAML', t => {
  let yaml; try { yaml = require('js-yaml'); } catch (_) { return t.skip('js-yaml is not installed'); }
  const dir = path.join(__dirname, '..', '..', '.github', 'workflows');
  for (const f of fs.readdirSync(dir).filter(n => /\.ya?ml$/.test(n))) {
    assert.doesNotThrow(() => yaml.load(fs.readFileSync(path.join(dir, f), 'utf8')), f + ' is not valid YAML');
  }
});
