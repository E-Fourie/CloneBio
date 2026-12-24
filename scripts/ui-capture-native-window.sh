#!/bin/zsh
# Capture the REAL native window (not the offscreen harness): ui-capture-native-window.sh <name> <light|dark> <WxH> [--demo|""] [VAR=val ...]
# CLONEBIO_THEME / CLONEBIO_SIZE / CLONEBIO_OPEN=palette|settings|help|keys are read by main.rs. Output: $CB_SCRATCH/cap/n-<name>-<theme>-<size>.png (2x).
# Give HOME=<empty dir> as an extra VAR to see the first-run welcome screen instead of the restored session.
R=$(cd "$(dirname "$0")/.." && pwd); S=${CB_SCRATCH:-/tmp/cb-capture}; mkdir -p $S/cap
name=$1; theme=$2; size=$3; demo=$4; shift 4
pkill -f release/clonebio-app; sleep 0.5
env CLONEBIO_THEME=$theme CLONEBIO_SIZE=$size "$@" $R/target/release/clonebio-app $demo >$S/run.log 2>&1 &
sleep 6
id=$(osascript -l JavaScript $R/scripts/ui-window-id.js | head -1 | cut -d' ' -f1)
screencapture -x -o -l$id $S/cap/n-$name-$theme-$size.png && echo $S/cap/n-$name-$theme-$size.png
