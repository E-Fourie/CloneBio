# Publication plan: DOI, funding and a software paper

Status: a plan for the owner to decide on. Nothing here has been done, and no identifier in this file exists yet.

## Why

CloneBio is free software that people may want to cite in methods sections. A citation needs three things: a stable name and version, a persistent identifier (a DOI) that points at exactly the release used, and ideally a paper that describes what the software does and how it was checked. Funding is optional; the project is free forever (an owner decision of November 2026) and needs no income, but small grants or sponsorship could pay for a Windows test machine and time.

## 1. A DOI for each release (recommended first step)

1. Make a Zenodo account (free) and link it to the GitHub repository. Zenodo then archives every tagged release and gives it a DOI, plus one "concept" DOI that always points at the latest.
2. Before the first archived release, decide the author list and whether to add an ORCID iD. These go into `CITATION.cff` (`authors`, with `orcid`) and the Zenodo record is built from that file.
3. After the first DOI exists, add it to `CITATION.cff` as `identifiers` (type `doi`) and as `doi`, and add the badge to `README.md`. Do not add a DOI before it exists.
4. Each release: bump `version` and `date-released` in `CITATION.cff`, tag, let Zenodo archive.

What it costs: nothing. What it needs from the owner: the accounts, the author decision, and the release tags that are already planned.

## 2. A software paper

Candidate venues (the owner chooses; check the current scope and fees of each before submitting):

- a journal for open-source research software, which reviews the software and its documentation rather than new science;
- a general bioinformatics application note, which is short and expects a peer-reviewed comparison with the field.

What a reviewer will want to see, and where it already is:

| Expectation | Where in the repository |
|---|---|
| Open licence | `LICENSE` (Apache-2.0) |
| Install and use instructions | `README.md`, in-app User Guide, the example benches (Help menu) |
| Tests | `crates/*/tests/` (unit, property, fuzz, golden corpus, pinned outputs, independent-tool checks, app scenarios without a window) |
| Statement of need | to be written: a free bench tool that keeps the person's own files as the library and works offline |
| Community guidelines | `CONTRIBUTING.md` |
| Architecture | `docs/ARCHITECTURE.md` |
| Reproducibility | run records (`crates/clonebio-core/src/provenance.rs`) and the command line (`clonebio`) |
| Data and licences | `NOTICE.md`, `THIRD-PARTY-NOTICES-RUST.txt` |
| Known limits | `CHANGELOG.md` and the notes in `README.md` |

Suggested order: first release with a DOI, then the paper when the figures export, run records and the Windows checks are done.

## 3. Funding (optional)

- Open-source software grants and fellowships (research-software and open-science programmes run by foundations and funders): usually need an institution or fiscal host.
- Sponsorship through the code host: small, recurring, no host needed.
- Departmental or lab support: the author's own group may fund a Windows test machine.

Whatever is chosen, the freeware decision stands: money is accepted for time and equipment only and never changes the licence or adds accounts, advertising or usage data. Funding statements go in `README.md` and the paper's acknowledgements.

## 4. What the owner has to decide

1. Zenodo and ORCID accounts, and the author list.
2. The venue for the paper, and when.
3. Whether to seek funding at all, and through which host.
4. A security contact address (also listed in the Wave 0 governance spec), which journals ask for.

## 5. Checklist when a DOI exists

- [ ] `CITATION.cff`: `doi`, `identifiers`, `date-released`, `version` match the tag.
- [ ] `README.md`: citation text and badge.
- [ ] In-app text (Settings > About and the User Guide topic "Privacy and citing") show the same reference.
- [ ] `Cargo.toml` (`[workspace.package] version`) matches the tag.
