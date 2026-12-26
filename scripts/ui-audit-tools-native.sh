#!/bin/sh
# usage: ui-audit-tools-native.sh <out dir>   (native captures of the tools states, light and dark, 1280x850 @2x)
B=target/debug/clonebio-app; O=$1; mkdir -p $O
for t in light dark; do D=""; [ $t = dark ] && D=--dark
for v in wb-primers-short wb-primers wb-primers-pcr wb-primers-design wb-primers-mut wb-protein wb-features wb-blast cloning cloning-golden cloning-overlap cloning-library; do
  $B --screenshot $O/$v-$t.png --view $v $D --size 1280x850 --scale 1 >/dev/null 2>&1
done; done
