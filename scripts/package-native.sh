#!/bin/bash
# Package the native (Rust) CloneBio for macOS: dist/CloneBio.app (unsigned, with the CLI/MCP server inside at
# Contents/Resources/clonebio), dist/CloneBio-<version>-mac-<arch>.dmg with CloneBio.app at the disk image's ROOT (that is where the
# updater of the installed app copies it from), dist/clonebio (CLI, same binary) and dist/SHA256SUMS.txt.
#   bash scripts/package-native.sh                     this Mac's architecture; the dmg is called CloneBio-<ver>-mac-arm64.dmg (or -x64)
#   UNIVERSAL=1 bash scripts/package-native.sh         arm64 + x86_64 joined with lipo; CloneBio-<ver>-mac-universal.dmg (what releases ship;
#                                                      needs both rust targets: rustup target add aarch64-apple-darwin x86_64-apple-darwin)
# Only built-in macOS tools (sips, iconutil, hdiutil, plutil, lipo, shasum). No code signing, nothing is uploaded.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p;}' Cargo.toml | head -1)
[ -n "$VERSION" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
DIST=dist
APP="$DIST/CloneBio.app"
if [ "${UNIVERSAL:-0}" = 1 ]; then ARCHLABEL=universal; else case "$(uname -m)" in arm64) ARCHLABEL=arm64;; *) ARCHLABEL=x64;; esac; fi
DMG="$DIST/CloneBio-$VERSION-mac-$ARCHLABEL.dmg"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

echo "== build (release) $VERSION"
if [ "${UNIVERSAL:-0}" = 1 ]; then
  for T in aarch64-apple-darwin x86_64-apple-darwin; do cargo build --release --locked --target $T -p clonebio-app -p clonebio-cli; done
  mkdir -p "$WORK/u"
  for B in clonebio-app clonebio; do
    lipo -create -output "$WORK/u/$B" target/aarch64-apple-darwin/release/$B target/x86_64-apple-darwin/release/$B
    lipo -archs "$WORK/u/$B" | grep -q arm64 && lipo -archs "$WORK/u/$B" | grep -q x86_64 || { echo "$B is not universal" >&2; exit 1; }
  done
  BIN="$WORK/u/clonebio-app"; CLIBIN="$WORK/u/clonebio"
else
  cargo build --release -p clonebio-app -p clonebio-cli
  BIN=target/release/clonebio-app; CLIBIN=target/release/clonebio
fi
[ -x "$BIN" ] || { echo "missing $BIN" >&2; exit 1; }

echo "== icons"
make_icns() { # svg out.icns
  local set="$WORK/$(basename "$2" .icns).iconset"; mkdir -p "$set"
  local s
  for s in 16 32 128 256 512; do
    sips -s format png -z $s $s "$1" --out "$set/icon_${s}x${s}.png" >/dev/null
    sips -s format png -z $((s*2)) $((s*2)) "$1" --out "$set/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$set" -o "$2"
}
# build/icon.icns and build/doc.icns are not committed (git-ignored): they are made from the SVGs unless someone put them there
for n in icon doc; do if [ -f "build/$n.icns" ]; then cp "build/$n.icns" "$WORK/$n.icns"; else make_icns "build/$n.svg" "$WORK/$n.icns"; fi; done

echo "== bundle"
rm -rf "$APP"; mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/CloneBio"
# the command line and local AI-agent (MCP) server ride inside the app, so one install gives both. NOT in Contents/MacOS: macOS is case-insensitive, so MacOS/clonebio would overwrite the app executable MacOS/CloneBio
cp "$CLIBIN" "$APP/Contents/Resources/clonebio"
cp "$WORK/icon.icns" "$WORK/doc.icns" "$APP/Contents/Resources/"
cp LICENSE NOTICE.md THIRD-PARTY-NOTICES-RUST.txt RESPONSIBILITIES.md "$APP/Contents/Resources/"
# the Rust crate notices must be current for the lockfile being shipped, and the font licence texts (Inter, Hack/Vera, Noto Emoji) ride along
python3 -I scripts/gen-rust-notices.py --check || exit 1
mkdir -p "$APP/Contents/Resources/font-licences"
cp crates/clonebio-app/assets/fonts/LICENSES/* crates/clonebio-app/assets/fonts/NOTICE.txt "$APP/Contents/Resources/font-licences/"
cp crates/clonebio-core/data/LICENSE-ViennaRNA.txt "$APP/Contents/Resources/"

# The bundle identifier (au.clonebio.app) and the extension list are the Electron 1.x app's, so file associations and the update path carry over.
SEQ_EXT="gbk gb gbff genbank gp fa fas fasta fna faa prot protein embl ddbj gff3 gff dna rna ape geneious aln sto phy fastq fq gcg"
TRACE_EXT="ab1 scf ztr xdna xprt ftrs"
exts() { for e in $1; do echo "          <string>$e</string>"; done; }
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>CloneBio</string>
  <key>CFBundleDisplayName</key><string>CloneBio</string>
  <key>CFBundleIdentifier</key><string>au.clonebio.app</string>
  <key>CFBundleExecutable</key><string>CloneBio</string>
  <key>CFBundleIconFile</key><string>icon.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.education</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>Copyright (c) Elliott Fourie</string>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Sequence file</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>LSHandlerRank</key><string>Default</string>
      <key>CFBundleTypeIconFile</key><string>doc.icns</string>
      <key>CFBundleTypeExtensions</key>
      <array>
$(exts "$SEQ_EXT")
      </array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key><string>Sequence or trace file</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Default</string>
      <key>CFBundleTypeIconFile</key><string>doc.icns</string>
      <key>CFBundleTypeExtensions</key>
      <array>
$(exts "$TRACE_EXT")
      </array>
    </dict>
  </array>
  <key>UTExportedTypeDeclarations</key>
  <array>
    <dict>
      <key>UTTypeIdentifier</key><string>au.clonebio.sequence</string>
      <key>UTTypeDescription</key><string>Sequence file</string>
      <key>UTTypeConformsTo</key><array><string>public.plain-text</string></array>
      <key>UTTypeIconFile</key><string>doc.icns</string>
      <key>UTTypeTagSpecification</key>
      <dict><key>public.filename-extension</key>
      <array>
$(exts "fa fas fasta fna faa prot protein embl ddbj gff3 gff")
      </array></dict>
    </dict>
    <dict>
      <key>UTTypeIdentifier</key><string>biosequence.genbank</string>
      <key>UTTypeDescription</key><string>Sequence file</string>
      <key>UTTypeConformsTo</key><array><string>public.plain-text</string></array>
      <key>UTTypeIconFile</key><string>doc.icns</string>
      <key>UTTypeTagSpecification</key>
      <dict><key>public.filename-extension</key>
      <array>
$(exts "gbk gb gbff genbank gp")
      </array></dict>
    </dict>
    <dict>
      <key>UTTypeIdentifier</key><string>au.clonebio.trace</string>
      <key>UTTypeDescription</key><string>Sequence or trace file</string>
      <key>UTTypeConformsTo</key><array><string>public.data</string></array>
      <key>UTTypeIconFile</key><string>doc.icns</string>
      <key>UTTypeTagSpecification</key>
      <dict><key>public.filename-extension</key>
      <array>
$(exts "$TRACE_EXT")
      </array></dict>
    </dict>
  </array>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

echo "== CLI"
cp "$CLIBIN" "$DIST/clonebio"

# the app executable must be the GUI, not the CLI (they differ in size by megabytes); a case-insensitive filesystem once merged them
cmp -s "$APP/Contents/MacOS/CloneBio" "$BIN" || { echo "Contents/MacOS/CloneBio is not the app binary" >&2; exit 1; }
"$APP/Contents/Resources/clonebio" version >/dev/null || { echo "the bundled clonebio does not run" >&2; exit 1; }

echo "== dmg"
STAGE="$WORK/stage"; mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
VOL="CloneBio $VERSION"
# The disk image looks as the Electron one did: a 660x400 window with build/background.tiff behind the app and the Applications link
# (arrow between them). The layout is set through Finder (AppleScript); if that is not possible (no Finder session) the image is still
# made, just plain, and this says so.
RW="$WORK/rw.dmg"; MNT="$WORK/mnt"; mkdir -p "$MNT"
STYLED=0
if hdiutil create -volname "$VOL" -srcfolder "$STAGE" -ov -format UDRW -fs HFS+ "$RW" >/dev/null 2>&1 \
   && hdiutil attach "$RW" -noautoopen -mountpoint "$MNT" >/dev/null 2>&1; then
  mkdir -p "$MNT/.background" && cp build/background.tiff "$MNT/.background/background.tiff"
  cat > "$WORK/style.applescript" <<OSA
tell application "Finder"
  set d to (POSIX file "$MNT") as alias
  open d
  set w to container window of d
  set current view of w to icon view
  set toolbar visible of w to false
  set statusbar visible of w to false
  set bounds of w to {200, 120, 860, 548}
  set o to icon view options of w
  set arrangement of o to not arranged
  set icon size of o to 112
  set text size of o to 13
  set background picture of o to (POSIX file "$MNT/.background/background.tiff") as alias
  set position of item "CloneBio.app" of d to {340, 205}
  set position of item "Applications" of d to {540, 205}
  update d without registering applications
  delay 2
  close w
end tell
OSA
  for try in 1 2 3; do
    if osascript "$WORK/style.applescript" 2>"$WORK/osa.err"; then STYLED=1; break; fi
    echo "Finder styling attempt $try failed: $(cat "$WORK/osa.err")" >&2; sleep 3
  done
  sync; sleep 1
  hdiutil detach "$MNT" >/dev/null 2>&1 || { sleep 3; hdiutil detach "$MNT" -force >/dev/null 2>&1; }
  [ "$STYLED" = 1 ] && hdiutil convert "$RW" -format UDZO -imagekey zlib-level=9 -o "$DMG" >/dev/null
fi
if [ "$STYLED" != 1 ]; then
  echo "NOTE: could not style the disk image through Finder; making a plain one" >&2
  rm -f "$DMG"; hdiutil create -volname "$VOL" -srcfolder "$STAGE" -ov -format UDZO -imagekey zlib-level=9 "$DMG" >/dev/null
fi

echo "== checksums"
# the updater of the installed app looks the dmg up in SHA256SUMS.txt by its exact file name: "<sha256>  <name>"
( cd "$DIST" && shasum -a 256 "$(basename "$DMG")" > SHA256SUMS.txt && cat SHA256SUMS.txt )

echo "== done (unsigned)"
ls -lh "$DIST/clonebio" "$DMG"; du -sh "$APP"
