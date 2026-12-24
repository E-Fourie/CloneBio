#!/bin/bash
# Package the native (Rust) CloneBio for macOS: dist/CloneBio.app (unsigned, with the CLI/MCP server inside at
# Contents/Resources/clonebio), dist/CloneBio-<version>-native.dmg, dist/clonebio (CLI, same binary).
# Only built-in macOS tools (sips, iconutil, hdiutil, plutil). No code signing, nothing is uploaded.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p;}' Cargo.toml | head -1)
[ -n "$VERSION" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
DIST=dist
APP="$DIST/CloneBio.app"
DMG="$DIST/CloneBio-$VERSION-native.dmg"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

echo "== build (release) $VERSION"
cargo build --release -p clonebio-app -p clonebio-cli
BIN=target/release/clonebio-app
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
# the Electron app's own icon files, byte for byte; only rebuilt from the SVG if they are missing
for n in icon doc; do if [ -f "build/$n.icns" ]; then cp "build/$n.icns" "$WORK/$n.icns"; else make_icns "build/$n.svg" "$WORK/$n.icns"; fi; done

echo "== bundle"
rm -rf "$APP"; mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/CloneBio"
# the command line and local AI-agent (MCP) server ride inside the app, so one install gives both. NOT in Contents/MacOS: macOS is case-insensitive, so MacOS/clonebio would overwrite the app executable MacOS/CloneBio
cp target/release/clonebio "$APP/Contents/Resources/clonebio"
cp "$WORK/icon.icns" "$WORK/doc.icns" "$APP/Contents/Resources/"
cp LICENSE NOTICE.md THIRD-PARTY-NOTICES.txt THIRD-PARTY-NOTICES-RUST.txt RESPONSIBILITIES.md "$APP/Contents/Resources/"
# the Rust crate notices must be current for the lockfile being shipped, and the font licence texts (Inter, Hack/Vera, Noto Emoji) ride along
python3 -I scripts/gen-rust-notices.py --check || exit 1
mkdir -p "$APP/Contents/Resources/font-licences"
cp crates/clonebio-app/assets/fonts/LICENSES/* crates/clonebio-app/assets/fonts/NOTICE.txt "$APP/Contents/Resources/font-licences/"
cp crates/clonebio-core/data/LICENSE-ViennaRNA.txt "$APP/Contents/Resources/"

# Extensions and type declarations are the same as the Electron build (package.json "build").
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
cp target/release/clonebio "$DIST/clonebio"

# the app executable must be the GUI, not the CLI (they differ in size by megabytes); a case-insensitive filesystem once merged them
cmp -s "$APP/Contents/MacOS/CloneBio" target/release/clonebio-app || { echo "Contents/MacOS/CloneBio is not the app binary" >&2; exit 1; }
"$APP/Contents/Resources/clonebio" version >/dev/null || { echo "the bundled clonebio does not run" >&2; exit 1; }

echo "== dmg"
STAGE="$WORK/stage"; mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
hdiutil create -volname "CloneBio $VERSION" -srcfolder "$STAGE" -ov -format UDZO -imagekey zlib-level=9 "$DMG" >/dev/null

echo "== done (unsigned)"
ls -lh "$DIST/clonebio" "$DMG"; du -sh "$APP"
