# Trace fixtures

`tiny-v3.scf`, `tiny-v2.scf`, `tiny-1.ztr`, `tiny-2.ztr`, `tiny-3.ztr`: written by Staden io_lib 1.14.14 (BSD licence, https://github.com/jkbonfield/io_lib)
from the first 1500 sample points of Biopython's `Tests/Abi/310.ab1` (Biopython License Agreement / BSD 3-Clause), on 2026-12-18, by
`scripts/fixtures/tracefiles/mkfixtures.c`. Base probabilities do not exist in that ABIF file, so the tool gave every base made-up ones
(`10 + (i*13)%50` for the called letter), only to test the quality path. `tiny-expected.json.gz` is what io_lib's own reader gives for each file.
`ztr-layer-vectors.jsonl.gz`: for each ZTR layer, bytes made by io_lib's encoders from synthetic data and the bytes they must decode to
(`scripts/fixtures/tracefiles/mkvectors.c`). Two encoder quirks are avoided on purpose (comments in that file): `ichebcomp` drops the last value of a
stream of 4 words or fewer, and `shrink_32to8` mis-encodes values whose middle bytes are 0x80 or more.
