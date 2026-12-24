#!/bin/sh
# usage: ui-audit-tools-cmp.sh <audit/tools dir>: side-by-side sheets for each real/native pair
D=$1; mkdir -p $D/cmp
for t in light dark; do
 for p in primers-short:wb-primers-short primers:wb-primers primers-pcr:wb-primers-pcr primers-design:wb-primers-design primers-mut:wb-primers-mut protein:wb-protein features:wb-features blast:wb-blast cloning:cloning cloning-golden:cloning-golden cloning-overlap:cloning-overlap cloning-library:cloning-library; do
  r=${p%%:*}; n=${p##*:}
  python3 scripts/ui-compare.py $D/real/$r-$t.png $D/native/$n-$t.png $D/cmp/$r-$t.png >/dev/null
 done
done
