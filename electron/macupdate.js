// Replaces the installed CloneBio on a Mac with the one in a newer release, without a signed app: the new .dmg is downloaded from CloneBio's own
// GitHub release, checked against the release's SHA256SUMS.txt, and a small helper script then waits for CloneBio to quit, copies the new app over
// the old one (keeping the old one until the copy is in place) and opens it. Nothing is installed unless the checksum matches.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const { Readable } = require('node:stream');
const { pipeline } = require('node:stream/promises');
const { spawn } = require('node:child_process');

const PREFIX = 'https://github.com/E-Fourie/CloneBio/releases/download/';

// "<sha256>  <file>" lines as written by shasum -a 256; returns the hash for `name`, or null.
function hashFor(sumsText, name) {
  for (const line of String(sumsText).split(/\r?\n/)) {
    const m = /^([0-9a-fA-F]{64})\s+\*?(.+?)\s*$/.exec(line);
    if (m && path.basename(m[2]) === name) return m[1].toLowerCase();
  }
  return null;
}

async function sha256File(file) {
  const h = crypto.createHash('sha256');
  await pipeline(fs.createReadStream(file), h);
  return h.digest('hex');
}

// Where the new app goes: the copy that is running now, unless it is running from the disk image or a temporary (translocated) place, in which
// case /Applications. exe is the path of the running program (.../CloneBio.app/Contents/MacOS/CloneBio).
function targetBundle(exe) {
  const bundle = path.posix.resolve(exe, '..', '..', '..');       // a Mac path, whatever computer this runs on
  const odd = !/\.app$/i.test(bundle) || bundle.startsWith('/Volumes/') || bundle.includes('/AppTranslocation/') || bundle.startsWith('/private/var/');
  return odd ? '/Applications/CloneBio.app' : bundle;
}

// The helper: $1 = process id of CloneBio, $2 = the .dmg, $3 = the app to replace, $4 = "noopen" (tests only).
const SCRIPT = `#!/bin/sh
PID="$1"; DMG="$2"; TARGET="$3"; OPEN="$4"
# wait for CloneBio to quit; if it is still open after a minute, leave everything as it is
i=0
while kill -0 "$PID" 2>/dev/null; do
  i=$((i+1)); [ "$i" -gt 120 ] && { rm -rf "$(dirname "$DMG")"; exit 1; }
  sleep 0.5
done
MNT=$(mktemp -d /tmp/clonebio-mnt.XXXXXX) || exit 1
if hdiutil attach -nobrowse -readonly -noverify -mountpoint "$MNT" "$DMG" >/dev/null 2>&1; then
  SRC="$MNT/CloneBio.app"
  STAGE="$(dirname "$TARGET")/.CloneBio-update.app"
  if [ -d "$SRC" ]; then
    rm -rf "$STAGE"
    # copy the new app next to the old one first; the old one only moves aside once the copy is whole
    if ditto "$SRC" "$STAGE"; then
      if [ -d "$TARGET" ]; then mv "$TARGET" "$TARGET.old" || { rm -rf "$STAGE"; hdiutil detach "$MNT" -quiet -force; [ "$OPEN" = noopen ] || open "$TARGET"; exit 1; }; fi
      if mv "$STAGE" "$TARGET"; then
        rm -rf "$TARGET.old"
        xattr -dr com.apple.quarantine "$TARGET" 2>/dev/null
      else
        [ -d "$TARGET.old" ] && mv "$TARGET.old" "$TARGET"
      fi
    fi
    rm -rf "$STAGE"
  fi
  hdiutil detach "$MNT" -quiet -force
fi
rmdir "$MNT" 2>/dev/null
rm -rf "$(dirname "$DMG")"
[ "$OPEN" = noopen ] || open "$TARGET"
`;

async function download(url, file) {
  const res = await fetch(url, { headers: { 'User-Agent': 'CloneBio-updater' } });
  if (!res.ok || !res.body) throw new Error('The download failed (' + res.status + ').');
  await pipeline(Readable.fromWeb(res.body), fs.createWriteStream(file));
}

// info: { download, sums, version } from the update check. `quit` is called once the helper is waiting.
async function install(info, env) {
  const e = Object.assign({ exe: process.execPath, pid: process.pid, quit: () => {}, tmp: os.tmpdir(), fetchText: async u => { const r = await fetch(u, { headers: { 'User-Agent': 'CloneBio-updater' } }); if (!r.ok) throw new Error('The checksum file could not be fetched (' + r.status + ').'); return r.text(); } }, env || {});
  if (!info || !String(info.download).startsWith(PREFIX) || !String(info.sums).startsWith(PREFIX)) throw new Error('The release does not have the files the update needs.');
  const target = targetBundle(e.exe);
  try { fs.accessSync(path.dirname(target), fs.constants.W_OK); } catch (_) { throw new Error('CloneBio cannot write to ' + path.dirname(target) + ', so it cannot replace itself there. Open the downloaded .dmg and drag CloneBio over the old one.'); }
  const dir = fs.mkdtempSync(path.join(e.tmp, 'clonebio-update-'));
  const name = path.basename(decodeURIComponent(new URL(info.download).pathname));
  const dmg = path.join(dir, name);
  // whatever goes wrong before the helper starts, the downloaded files do not stay behind
  try {
    await (e.download || download)(info.download, dmg);
    const want = hashFor(await e.fetchText(info.sums), name);
    if (!want) throw new Error('The release\'s checksum file does not list ' + name + ', so the download was not installed.');
    if ((await sha256File(dmg)) !== want) throw new Error('The downloaded file does not match its checksum, so it was not installed.');
  } catch (err) { fs.rmSync(dir, { recursive: true, force: true }); throw err; }
  const script = path.join(dir, 'install.sh');
  fs.writeFileSync(script, SCRIPT, { mode: 0o700 });
  const child = spawn('/bin/sh', [script, String(e.pid), dmg, target, e.noopen ? 'noopen' : ''], { detached: true, stdio: 'ignore' });
  child.unref();
  e.quit();
  return { ok: true, target, script, dmg };
}

module.exports = { install, hashFor, targetBundle, sha256File, SCRIPT, PREFIX };
