# SBOL 3 fixtures

`pysbol3-demo.xml` was written by pySBOL3 1.2 (Apache-2.0, https://github.com/SynBioDex/pySBOL3) with `scripts/fixtures/sbol3_make.py` on
2026-12-20, after pySBOL3's own `validate()` found nothing wrong. `pysbol3-demo.json` is what pySBOL3 reads back from the objects. The
content is made up for the test (no third-party data). `written-by-clonebio.xml` is CloneBio's own output for the same records, which
`scripts/fixtures/sbol3_check.py` loads with pySBOL3 and validates (result: no errors, same sequences and ranges).
