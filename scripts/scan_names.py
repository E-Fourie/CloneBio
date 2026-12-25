#!/usr/bin/env python3
"""Name guard (owner policy): fails when a tracked text file, or a file path, contains the name of another software product.

The list of names is not in the repository in clear: ci/name-hashes.json holds salted SHA-256 hashes only, and ci/name-allow.json lists
reviewed factual uses (a service, a data source, a file format) by hash, with a neutral label and the exact paths they cover.
Tokens are joined across spaces, hyphens, underscores and camelCase boundaries only, not across punctuation such as '.' or '(', so code
like a.b(c) does not join into a name.

  python3 scripts/scan_names.py                       scan every tracked file (git ls-files); exit 1 with the findings
  python3 scripts/scan_names.py --hash "<name>" [kind] [--write]
                                                      print (and with --write add to ci/name-hashes.json) the hash of a name; type the
                                                      name once on the maintainer's terminal and commit only the hash

This is the Python port of the former scripts/scan-names.js (same salted-SHA-256 keys, same token joining, same allow-list rules including
stale-entry and bad-entry failures). The one difference: columns count Unicode code points here, UTF-16 units there; findings are the same.
"""
import hashlib, json, os, re, subprocess, sys
from datetime import date

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SKIP_DIRS = re.compile(r"(^|/)(node_modules|dist|\.git|\.cache)/")
# the guard's own data files are not scanned: the allow-list has to name the paths it covers, and some real file paths carry a name
SKIP_FILES = re.compile(r"(^|/)package-lock\.json$|^ci/name-(allow|hashes)\.json$")
ALLOWED_KINDS = ["factual-service", "factual-source", "factual-format", "factual-test-source", "licence-notice"]


def hash_key(salt, key):
    return hashlib.sha256((salt + ":" + key).encode("utf-8")).hexdigest()


def split_run(run):
    """One alphanumeric run -> (whole, parts): parts split at camelCase and letter/digit boundaries."""
    s = re.sub(r"([a-z])([A-Z])", r"\1 \2", run)
    s = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1 \2", s)
    s = re.sub(r"([A-Za-z])(\d)", r"\1 \2", s)
    s = re.sub(r"(\d)([A-Za-z])", r"\1 \2", s)
    return run.lower(), s.lower().split(" ")


def scan_text(text, cfg):
    """Every key (1 to 3 tokens joined with nothing) in `text` whose hash is listed: [{hash, line, col, excerpt}]."""
    out = []
    salt, hashes, min_len, max_len = cfg
    for ln, line in enumerate(text.split("\n")):
        runs, prev_end = [], -1
        for m in re.finditer(r"[A-Za-z0-9]+", line):
            whole, parts = split_run(m.group(0))
            joined = prev_end >= 0 and re.fullmatch(r"[ \t_-]*", line[prev_end:m.start()]) is not None
            runs.append({"col": m.start(), "joined": joined, "whole": whole, "parts": parts})
            prev_end = m.end()
        if not runs:
            continue
        flat = []
        for r in runs:
            for i, p in enumerate(r["parts"]):
                flat.append({"p": p, "col": r["col"], "joined": i > 0 or r["joined"]})

        def check(key, col):
            if len(key) < min_len or len(key) > max_len:
                return
            h = hash_key(salt, key)
            if h in hashes and not any(o["hash"] == h and o["line"] == ln + 1 and o["col"] == col + 1 for o in out):
                out.append({"hash": h, "line": ln + 1, "col": col + 1, "excerpt": line[max(0, col - 20):col + 20].strip()})

        for i in range(len(runs)):
            k = ""
            for n in range(3):
                if i + n >= len(runs) or (n and not runs[i + n]["joined"]):
                    break
                k += runs[i + n]["whole"]
                check(k, runs[i]["col"])
        for i in range(len(flat)):
            k = ""
            for n in range(3):
                if i + n >= len(flat) or (n and not flat[i + n]["joined"]):
                    break
                k += flat[i + n]["p"]
                check(k, flat[i]["col"])
    return out


def glob_to_regex(g):
    return re.compile("^" + re.escape(g).replace(r"\*", "[^/]*") + "$")


def scan(root, files, hashes, allow_doc):
    # names are between 3 and 40 characters once joined; bounds only speed up the scan, they hide nothing
    cfg = (hashes["salt"], {e["hash"] for e in hashes["entries"]}, 3, 40)
    allow = (allow_doc or {}).get("entries") or []
    bad_allow = []
    for a in allow:
        if a.get("kind") not in ALLOWED_KINDS:
            bad_allow.append('allow entry "%s" has kind "%s"; allowed: %s' % (a.get("label"), a.get("kind"), ", ".join(ALLOWED_KINDS)))
        if not a.get("reviewed") or not a.get("label"):
            bad_allow.append("allow entry needs label and reviewed date: " + json.dumps(a.get("label")))
        for p in a.get("paths") or []:
            if "**" in p:
                bad_allow.append('allow entry "%s": ** is not allowed in a path (%s)' % (a.get("label"), p))
    kind_of = {e["hash"]: e["kind"] for e in hashes["entries"]}
    used, findings = set(), []

    def covered(h, file):
        ok = False
        for i, a in enumerate(allow):
            if a.get("hash") == h and any(p == file or ("*" in p and glob_to_regex(p).match(file)) for p in a.get("paths") or []):
                used.add(i)
                ok = True
        return ok

    def label_for(h):
        for a in allow:
            if a.get("hash") == h:
                return a.get("label")
        return kind_of.get(h, "listed name")

    for file in files:
        if SKIP_DIRS.search(file + "/") or SKIP_FILES.search(file):
            continue
        for seg in file.split("/"):
            for f in scan_text(seg, cfg):
                if not covered(f["hash"], file):
                    findings.append({"file": file, "line": 0, "col": 0, "label": label_for(f["hash"]), "excerpt": file})
        try:
            with open(os.path.join(root, file), "rb") as fh:
                buf = fh.read()
        except OSError:
            continue
        if b"\0" in buf[:8192]:
            continue  # binary
        for f in scan_text(buf.decode("utf-8", "replace"), cfg):
            if not covered(f["hash"], file):
                findings.append({"file": file, "line": f["line"], "col": f["col"], "label": label_for(f["hash"]), "excerpt": f["excerpt"]})
    unused = [a for i, a in enumerate(allow) if i not in used]
    return findings, unused, bad_allow


def fmt(f):
    return ("NAME GUARD: forbidden name (label: %s) in %s:%d:%d\n  \"...%s...\"\n" % (f["label"], f["file"], f["line"], f["col"], f["excerpt"][:40])
            + "Fix: remove or reword the reference. If this is a factual file-format, service or\n"
            + "data-source name, ask the owner to add a reviewed entry to ci/name-allow.json.")


def tracked_files():
    out = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, check=True, capture_output=True).stdout.decode("utf-8")
    return [f for f in out.split("\0") if f]


def load(name):
    with open(os.path.join(ROOT, "ci", name), encoding="utf-8") as fh:
        return json.load(fh)


def cmd_hash(argv):
    args = [a for a in argv if a != "--write"]
    if not args:
        sys.exit('usage: scan_names.py --hash "<name>" [kind] [--write]   (kind: product, tool, service or source; default product)')
    path = os.path.join(ROOT, "ci", "name-hashes.json")
    lst = load("name-hashes.json")
    h = hash_key(lst["salt"], re.sub(r"[^a-z0-9]", "", args[0].lower()))
    print(h)
    if "--write" in argv:
        if any(e["hash"] == h for e in lst["entries"]):
            print("already listed", file=sys.stderr)
            return
        lst["entries"].append({"hash": h, "kind": args[1] if len(args) > 1 else "product", "added": date.today().isoformat(), "ref": "WAVE0-F14"})
        lst["entries"].sort(key=lambda e: e["hash"])
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(json.dumps(lst, indent=2) + "\n")
        print("added")


def main():
    if "--hash" in sys.argv:
        return cmd_hash([a for a in sys.argv[1:] if a != "--hash"])
    files = tracked_files()
    findings, unused, bad = scan(ROOT, files, load("name-hashes.json"), load("name-allow.json"))
    for f in findings:
        print(fmt(f) + "\n", file=sys.stderr)
    for a in unused:
        print("NAME GUARD: stale allow entry (matches nothing, delete it): %s (%s)" % (a.get("label"), a.get("kind")), file=sys.stderr)
    for b in bad:
        print("NAME GUARD: " + b, file=sys.stderr)
    n = len(findings) + len(unused) + len(bad)
    if n:
        print("NAME GUARD: %d problem(s)." % n, file=sys.stderr)
        sys.exit(1)
    print("name guard: clean (%d files)" % len(files))


if __name__ == "__main__":
    main()
