# Structure test fixtures

All files were downloaded on 2026-12-18 from the RCSB Protein Data Bank (https://files.rcsb.org/download/<ID>.pdb or .cif).
Data in the wwPDB archive is released under CC0 1.0 (public domain dedication, https://www.rcsb.org/pages/policies). Redistribution is allowed.

| File | What | Used for |
|---|---|---|
| 1CRN.pdb / .cif | crambin, 46 aa, 327 atoms | PDB vs mmCIF equality, HELIX/SHEET, DSSP |
| 1CBN.pdb | crambin at 0.54 A, alternate locations | altloc handling |
| 1UBQ.pdb | ubiquitin, 76 aa, 58 waters | SEQRES, sheet records, DSSP, sequence map |
| 1HSG.pdb | HIV-1 protease dimer with inhibitor MK1, 2 chains | chains, ligand, waters, CONECT, selections |
| 1PGA.pdb | protein G B1 domain | helix + 4-strand sheet |
| 1MBN.pdb | myoglobin, 8 helices, no sheet | helix-rich DSSP |
| 2LZM.pdb | T4 lysozyme | larger mixed protein |
| 1L2Y.pdb.gz / .cif.gz | Trp-cage NMR ensemble, 38 models | models, gzip |

The counts the tests expect were taken from the files themselves with grep/awk (ATOM, HETATM, HELIX and SHEET lines), not from this crate.
