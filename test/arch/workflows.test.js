// The CI files follow the plan (Wave 0 spec 03, section 15): per-commit work on Linux only, no secrets, short retention, macOS and Windows only on tags and manual runs.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const dir = path.join(__dirname, '..', '..', '.github', 'workflows');
// line endings are normalised so the checks read the same on a Windows checkout (.gitattributes keeps the repository LF; this is belt and braces)
const read = f => fs.readFileSync(path.join(dir, f), 'utf8').replace(/\r\n/g, '\n');
const pkg = JSON.parse(fs.readFileSync(path.join(__dirname, '..', '..', 'package.json'), 'utf8'));

test('the workflows exist and none uses a secret or a personal token', () => {
  for (const f of ['check.yml', 'build.yml']) {
    const t = read(f);
    assert.ok(!/secrets\./.test(t.replace(/github\.token/g, '')), f + ' uses a secret');
    assert.match(t, /permissions:\n  contents: read/, f + ' starts from read-only permissions');
  }
});

test('per-commit jobs run on Linux only; macOS and Windows runners appear only in the tag and manual build', () => {
  for (const f of ['check.yml']) {
    const t = read(f);
    assert.ok(!/macos|windows/i.test(t), f + ' must stay on Linux');
    assert.match(t, /runs-on: ubuntu-latest/);
    assert.match(t, /timeout-minutes:/);
  }
  const b = read('build.yml');
  assert.match(b, /tags: \['v\*'\]/);
  assert.ok(!/^\s+pull_request:/m.test(b) && !/^\s+branches:/m.test(b), 'the build is not per commit');
});

test('uploaded artefacts have short retention', () => {
  for (const f of ['build.yml']) for (const m of read(f).matchAll(/upload-artifact@v4[\s\S]*?(?=\n      - |\n  \w|$)/g)) assert.match(m[0], /retention-days: [17]\b/, f);
});

test('every npm script the workflows call exists, and the packaged-app smoke test is a skipped hook until its script exists', () => {
  for (const f of ['check.yml']) for (const m of read(f).matchAll(/npm run ([\w:-]+)/g)) assert.ok(pkg.scripts[m[1]], f + ' calls missing script ' + m[1]);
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

// A hung step on a paid or slow runner is worse than a failing one: it hides its own log until the job ends. Every job
// says how long it may take, so a hang stops and prints what it had. The timeout has to be the job's own (four spaces),
// not a step's (eight): a step timeout leaves the rest of the job free to hang.
test('every job in every workflow has a timeout of its own', () => {
  for (const f of ['check.yml', 'build.yml']) {
    const lines = read(f).split('\n');
    const jobsAt = lines.indexOf('jobs:');
    assert.ok(jobsAt >= 0, f + ' has no jobs: line');
    const starts = [];
    for (let i = jobsAt + 1; i < lines.length; i++) { const m = /^  ([A-Za-z0-9_-]+):\s*$/.exec(lines[i]); if (m) starts.push([m[1], i]); }
    assert.ok(starts.length, f + ' declares no jobs');
    starts.forEach(([name, at], k) => {
      const end = k + 1 < starts.length ? starts[k + 1][1] : lines.length;
      const own = lines.slice(at + 1, end).some(l => /^    timeout-minutes: \d+\s*(#.*)?$/.test(l));
      assert.ok(own, f + ' job ' + name + ' has no timeout-minutes of its own');
    });
  }
});
