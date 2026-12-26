#!/usr/bin/env python3
"""Write SHA256SUMS.txt and latest.yml for a release folder, and check it has what the updaters need.

  python3 scripts/release_files.py <folder>

The folder holds the release assets (after the Mac and Windows jobs have put theirs in it):
  CloneBio-<ver>-mac-universal.dmg        exactly one .dmg: the updater in installed copies takes the FIRST asset ending .dmg
  CloneBio-<ver>-win-x64-setup.exe        exactly one .exe that is not portable: the same, for Windows installs
  CloneBio-<ver>-win-x64-portable.exe     optional, the portable download (a name with "portable" is what the updaters tell it by)
  CloneBio-<ver>-win-x64.zip, ...         anything else is listed in the sums and uploaded as it is

SHA256SUMS.txt   "<sha256>  <file name>" per file (shasum -a 256 format), which the Mac updater matches by exact name.
latest.yml       what electron-updater (the self-update of installed Electron 1.x copies on Windows) reads: version, files[url, sha512
                 base64, size], path, sha512, releaseDate. Written for the setup .exe; an .blockmap is not made, so it downloads the whole file.
Nothing is uploaded; this only reads and writes files in the folder.
"""
import base64, datetime, hashlib, os, re, sys


def digest(path, algo):
    h = hashlib.new(algo)
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h


def main(folder):
    names = sorted(n for n in os.listdir(folder) if os.path.isfile(os.path.join(folder, n)) and n not in ("SHA256SUMS.txt", "latest.yml"))
    dmgs = [n for n in names if n.lower().endswith(".dmg")]
    exes = [n for n in names if n.lower().endswith(".exe") and "portable" not in n.lower()]
    problems = []
    if len(dmgs) != 1:
        problems.append("expected exactly one .dmg, found %d: %s" % (len(dmgs), dmgs))
    if len(exes) != 1:
        problems.append("expected exactly one non-portable .exe (the setup), found %d: %s" % (len(exes), exes))
    m = re.fullmatch(r"CloneBio-(\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?)-win-x64-setup\.exe", exes[0]) if len(exes) == 1 else None
    if len(exes) == 1 and not m:
        problems.append("the setup must be named CloneBio-<version>-win-x64-setup.exe, not %s" % exes[0])
    if len(dmgs) == 1 and not re.fullmatch(r"CloneBio-\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?-mac-universal\.dmg", dmgs[0]):
        problems.append("the disk image must be named CloneBio-<version>-mac-universal.dmg, not %s" % dmgs[0])
    if problems:
        sys.exit("release folder problems:\n  " + "\n  ".join(problems))
    with open(os.path.join(folder, "SHA256SUMS.txt"), "w", newline="\n") as f:
        for n in names:
            f.write("%s  %s\n" % (digest(os.path.join(folder, n), "sha256").hexdigest(), n))
    setup = exes[0]
    sha512 = base64.b64encode(digest(os.path.join(folder, setup), "sha512").digest()).decode("ascii")
    size = os.path.getsize(os.path.join(folder, setup))
    when = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")
    with open(os.path.join(folder, "latest.yml"), "w", newline="\n") as f:
        f.write("version: %s\nfiles:\n  - url: %s\n    sha512: %s\n    size: %d\npath: %s\nsha512: %s\nreleaseDate: '%s'\n" % (m.group(1), setup, sha512, size, setup, sha512, when))
    print("wrote SHA256SUMS.txt (%d files) and latest.yml (%s)" % (len(names), setup))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
