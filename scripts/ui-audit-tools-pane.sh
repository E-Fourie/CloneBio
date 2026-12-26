#!/bin/sh
# usage: ui-audit-tools-pane.sh <audit/tools dir> <name> [light|dark]: native shot of one scene plus a real-vs-native pane crop
D=$1; N=$2; T=${3:-light}; X=""; [ $T = dark ] && X=--dark
target/debug/clonebio-app --screenshot $D/native/$N-$T.png --view $N $X --size 1280x850 --scale 1 >/dev/null 2>&1
