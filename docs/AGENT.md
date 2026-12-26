# Using CloneBio from your own AI client (MCP)

`clonebio mcp` starts a small local server that speaks the Model Context Protocol on standard input and output. An AI client you already use (Claude Desktop, Claude Code, or any other MCP client) can then call CloneBio's calculations: read sequence and structure files, digest, simulate a gel, design primers, virtual PCR, design Gibson / Golden Gate / restriction cloning, CRISPR guides and genome off-targets, codon optimisation, Golden Gate domestication, synthesis screening, mutagenesis, alignment and trees, Sanger and whole-plasmid verification, order sheets. CloneBio itself contains no AI and no account; the client is yours.

Protocol: revision 2026-07-28 (the current one when this was built, stateless, `server/discover`), and the earlier `initialize` handshake of the 2024-11-05 to 2025-11-25 revisions, so older clients work too.

## What it will and will not do

- **No network.** The server opens no connection of any kind and the binary does not contain a network library. It sends nothing anywhere, collects nothing, and has no API keys or sign-in. (Your AI client, of course, sends what you type and the tool results to its own service; that is the client's behaviour, not CloneBio's. Do not point it at files you would not show that service.)
- **Folders you name, nothing else.** Files are read only from the folders you pass with `--root`. A path is refused if it contains `..`, or if, after following links, it ends up outside those folders. With no `--root` no file can be read (inline sequences still work).
- **Read-only unless you say so.** Six tools can create a file (`convert_file`, `write_sequence_file`, `write_order_sheet`, `export_sbol3`, `write_amplicon_tables`, `construct_edit_sequence`; they are marked `readOnlyHint: false` and their descriptions say so). Each refuses unless you started the server with `--allow-write`, and even then writes only a new file inside a `--root` folder, never replaces an existing one (an input is never overwritten, even if you ask for its name), and refuses `..` and paths that end up outside. Every other tool is read-only.
- **Limits.** `--max-file-mb` (default 64) for files read, `--max-output-kb` (default 1024) for any one answer, `--timeout-s` (default 60) for any one call. A call past the time limit is answered with an error and abandoned; if too many abandoned calls pile up the server asks to be restarted.
- **Cancellation.** If the client cancels a request the server sends no reply for it and goes on.
- **Errors say what is wrong.** A bad argument comes back as a tool error with a code and a sentence the model can act on.
- **Bounded answers.** Every list is capped (default 100 to 200 items, a `limit` argument up to a stated maximum) and carries `truncated: true` plus a `<name>Total` count when items were dropped; sequences over 100 kb are left out of design results (write them with `write_sequence_file`); an answer over `--max-output-kb` is refused with advice to ask for less. Per-base depth arrays and similar bulk are never returned.
- **Stable shapes.** Each tool has a JSON Schema (`additionalProperties: false`, every required key declared) and returns one JSON object, the same as text content and as `structuredContent`, with a `warnings` list. Tool errors are `{ok: false, error: {code, message}}` with `isError: true`; protocol errors are used only for unknown tools and malformed requests.
- Results are calculations from the input given. Positions are 1-based and inclusive unless a tool says otherwise. The assistant should say what it assumed; check anything that matters at the bench.

## Set it up

The `clonebio` command-line program is the same binary as the command line (`clonebio version` to test it). The Mac app carries it inside: `/Applications/CloneBio.app/Contents/Resources/clonebio` (the dmg build puts it there; `dist/clonebio` is a second copy). On Windows keep `clonebio.exe` beside `CloneBio.exe`. Choose the folder your sequence files are in.

### Claude Desktop

Edit the config file (Settings, Developer, Edit Config), which is
`~/Library/Application Support/Claude/claude_desktop_config.json` on a Mac and `%APPDATA%\Claude\claude_desktop_config.json` on Windows, and add:

```json
{
  "mcpServers": {
    "clonebio": {
      "command": "/Applications/CloneBio.app/Contents/Resources/clonebio",
      "args": ["mcp", "--root", "/Users/you/Plasmids"]
    }
  }
}
```

Windows: `"command": "C:\\Program Files\\CloneBio\\clonebio.exe"` (wherever you put it), `"args": ["mcp", "--root", "C:\\Users\\you\\Plasmids"]`.
To let it save files (converted sequences, order sheets, designed constructs), add `"--allow-write"` to `args`. Restart Claude Desktop.

### Claude Code

```
claude mcp add clonebio -- /Applications/CloneBio.app/Contents/Resources/clonebio mcp --root ~/Plasmids
```

Or in a project's `.mcp.json`:

```json
{
  "mcpServers": {
    "clonebio": {
      "command": "/Applications/CloneBio.app/Contents/Resources/clonebio",
      "args": ["mcp", "--root", "/Users/you/Plasmids", "--allow-write"]
    }
  }
}
```

### Any other client

Run `clonebio mcp --root <folder>` as a subprocess and talk newline-delimited JSON-RPC 2.0 on its stdin and stdout. Diagnostics go to stderr.

## The tools (61)

R = read-only, **W** = creates a new file (needs `--allow-write`). Sequences are given as `file` (+ `record`) inside an allowed folder, or inline as `sequence` (+ `circular`) where the tool takes the common sequence arguments. Use `list_reference` to get the ids (enzymes, nucleases, hosts, vendors, proteases, ladders, formats).

| Tool | | What it does |
|---|---|---|
| `sequence_info`, `list_features` | R | Summary and features of a file (same output as `clonebio info` / `features`) |
| `find_enzyme_sites`, `digest` | R | Restriction sites and virtual digests (REBASE catalogue). `blocked_by_methylation` (`include`/`exclude`/`only` on sites, `flag`/`skip` on digests) and `dam` / `dcm` switches filter Dam/Dcm-blocked sites |
| `simulate_gel` | R | Band positions and a text picture for fragment sizes or a digest beside a ladder |
| `design_primers` | R | Ranked primer pairs for a region, with the checks and rejection reasons |
| `pcr` | R | Virtual PCR: products of a primer set on a template (tails, circular) |
| `melting_temperature` | R | Nearest-neighbour Tm with the conditions stated |
| `plan_assembly` | R | Overlaps and primers for Gibson, HiFi, In-Fusion, SLIC, CPEC, USER |
| `design_overlap_primers` | R | Overlap-tailed primers joining regions of several sequences in a ring |
| `design_restriction_clone` | R | Cut a vector and insert(s) with enzymes, ligate in silico: products, orientation, joint compatibility |
| `design_golden_gate_assembly` | R | Type IIS assembly of parts into a destination vector with overhang-set fidelity |
| `design_insert` | R | Wrap a CDS with clamp and enzyme sites (restriction) or Type IIS sites and overhangs (Golden Gate part) |
| `ligation_amounts` | R | Insert mass for a molar ratio |
| `crispr_guides` | R | Guides for SpCas9, SaCas9, Cas12a, SpRY ... or a custom PAM, with filters and cloning oligos |
| `crispr_offtargets` | R | Off-target sites inside a sequence with MIT and CFD scores |
| `crispr_genome_offtargets` | R | Indexed genome-wide search (mismatches and DNA/RNA bulges) of a FASTA file |
| `codon_optimize` | R | Re-code a protein or CDS for 26 hosts, avoiding sites, motifs, homopolymers, GC extremes, repeats |
| `domesticate_sequence` | R | Remove internal Golden Gate sites by silent codon changes, with a protein-identity proof |
| `synthesis_screen` | R | Check against a synthesis vendor's published rules and CloneBio's own |
| `design_mutagenesis`, `saturation_mutagenesis` | R | Site-directed and degenerate-codon (NNK ...) mutagenesis primers |
| `align_sequences`, `multiple_alignment`, `phylogenetic_tree` | R | Pairwise and multiple alignment; neighbour-joining tree (Newick) |
| `translate`, `find_orfs`, `detect_features`, `find_sequence`, `reverse_complement` | R | Translation, reading frames, common plasmid features, search (IUPAC, mismatches, both strands), reverse complement |
| `lint_sequence` | R | Broken CDS, Golden Gate sites in coding regions and similar, each with severity and the fixing tool |
| `protein_properties`, `protein_digest` | R | Mass, pI, extinction, GRAVY, instability, hydropathy; protease digest with masses |
| `structure_summary` | R | PDB / mmCIF header, chains and sequences, ligands, secondary-structure counts |
| `plasmid_check` | R | FASTQ reads vs a plasmid: consensus, substitutions, indels, coverage, origin-spanning reads, verdict |
| `sanger_verify`, `sanger_assemble` | R | Verify a construct with .ab1/.scf/.ztr traces (or inline reads); assemble reads into contigs |
| `order_sheet`, `protocol_card` | R | IDT / Twist order-sheet text; bench protocol cards with amounts worked out |
| `cas13_design` | R | Cas13 (LwaCas13a, RfxCas13d/CasRx) guides along a transcript: GC, PFS, poly-U, accessibility (heuristic), near-matches in transcripts you give, oligos |
| `prime_edit_design` | R | pegRNAs for a substitution, insertion or deletion: PBS, RT template, PE3/PE3b nicking guides, oligos, re-nicking note |
| `ice_analyze` | R | Indel %, knockout score, knock-in % and alleles from a control and an edited Sanger trace (.ab1) and the guide (ICE-style) |
| `amplicon_analyze` | R | Amplicon FASTQ (single or paired) against a reference around a cut site: unmodified / indel / substitution / HDR / mixed / frameshift, allele and indel-size tables |
| `qpcr_design` | R | SYBR or TaqMan primers (and probe), exon-junction option, must-cover range, specificity against sequences you give |
| `lamp_design` | R | LAMP sets (F3, F2, F1c, B1c, B2, B3, loop primers, FIP, BIP) with geometry, dimer and specificity checks |
| `fold_rna`, `eval_rna_structure` | R | Minimum-free-energy fold (Turner 2004, no pseudoknots, up to 1,200 nt) and the energy of a structure you give |
| `gateway_detect_sites`, `gateway_reaction`, `gateway_references` | R | att sites in a record; BP and LR reaction products and by-products; the reference att sequences with provenance |
| `snapgene_history` | R | The version history stored in a SnapGene `.dna` file (nodes, operations, comments, one earlier sequence) |
| `construct_search_motif` | R | IUPAC motifs with mismatches, regular expressions (bounded engine) and PROSITE-style protein patterns, on both strands, across a circle's origin, or in the six-frame translation |
| `construct_diff` | R | What changed between two records: sequence edits, features added/removed/moved/changed, primers, name/topology |
| `design_ta_blunt_clone` | R | TA or blunt insertion of a PCR product into an opened vector, both orientations (vendor TOPO kits are not modelled) |
| `list_reference` | R | The ids the other tools accept |
| `convert_file` | **W** | Rewrite a sequence file in another format: GenBank, GenPept, EMBL, DDBJ, GFF3, FASTA, text, SnapGene (`dna`, `rna`, `prot`), ApE, SBOL 2 and 3, `xdna` (DNA Strider / Serial Cloner), GTF, BED, feature CSV, FASTQ, GCG, Clustal / Stockholm / PHYLIP alignments (`all_records` for the multi-record ones). The `format` argument lists every id |
| `write_sequence_file` | **W** | Save a sequence with features (e.g. a designed product) as a new file, in any save format including SnapGene `.dna` |
| `construct_edit_sequence` | **W** | Insert, delete or replace bases by position with features and primers carried along (the app's Edit function). Without `output_path` it only previews; with it, writes a NEW file |
| `write_amplicon_tables` | **W** | Save one amplicon-analysis table (alleles, positions, indel sizes as CSV, or the summary) |
| `write_order_sheet` | **W** | Save an order sheet |
| `export_sbol3` | **W** | Save a record as SBOL 3 |

BLAST and any database fetch are not offered: the server has no network. Reading a file uses the same readers as the app (GenBank, EMBL, DDBJ, FASTA, GFF3, GenPept, SnapGene `.dna`, SBOL 3 ...).

### Compared with pStash (MIT, 54 tools)

pStash's MCP server is tied to its app's vault, LIMS, Notion and Google sync, and live-window control. Those parts are left out on purpose (files in folders you name; no accounts; no network). The sequence-science tools line up as follows.

| pStash tool(s) | CloneBio |
|---|---|
| `construct_find_orfs`, `construct_auto_annotate` | `find_orfs`, `detect_features` |
| `construct_search_motif` | `construct_search_motif` (IUPAC with mismatches, regex, PROSITE patterns; six-frame protein search). The regex dialect is a small bounded one (letters, `[classes]`, `.`, groups, `|`, `* + ? {n,m}`, `^ $`; no look-around or back-references), and `find_sequence` stays for plain IUPAC search |
| `construct_find_restriction_sites`, `construct_simulate_digest`, `construct_simulate_gel` | `find_enzyme_sites`, `digest`, `simulate_gel`. Dam and Dcm blocking is a filter (`blocked_by_methylation`, `dam`, `dcm`). **CpG methylation is not offered:** CloneBio holds no sourced list of CpG-sensitive enzymes, so none is guessed |
| `clone_restriction_ligation`, `clone_gibson_assembly`, `clone_golden_gate` | `design_restriction_clone`, `design_overlap_primers` + `plan_assembly`, `design_golden_gate_assembly` + `design_insert` |
| `clone_gateway` | `gateway_detect_sites`, `gateway_reaction` (BP, LR), `gateway_references` |
| `clone_topo_ta` | `design_ta_blunt_clone`: TA and blunt insertion. **Not offered:** Invitrogen TOPO charged vectors, Directional TOPO (CACC) and Zero Blunt TOPO, which need vendor vector data CloneBio does not hold |
| `sequence_domesticate`, `codon_optimize`, `construct_synthesis_screen` | `domesticate_sequence`, `codon_optimize`, `synthesis_screen` |
| `pcr_design_primers`, `pcr_amplify`, `mutagenesis_design`, `oligo_thermodynamics` | `design_primers`, `pcr`, `design_mutagenesis` + `saturation_mutagenesis`, `melting_temperature` (hairpin and dimer values are in `design_primers`) |
| `verify_sanger_ab1`, `assemble_sanger_contig`, `verify_whole_plasmid` | `sanger_verify`, `sanger_assemble`, `plasmid_check` |
| `crispr_design_guides`, `crispr_design_prime_editing` | `crispr_guides`, `crispr_offtargets`, `crispr_genome_offtargets`, `cas13_design`, `prime_edit_design` (plus `ice_analyze` and `amplicon_analyze` for the result of an edit) |
| `rna_fold_mfe` | `fold_rna`, `eval_rna_structure` |
| `construct_edit_sequence` | `construct_edit_sequence` (insert, delete, replace; positions 1-based; writes only a new file). **Not offered:** `rotate_origin` (no core function for it yet) |
| `construct_diff` | `construct_diff` (sequence edits, features, primers). Amino-acid (CDS) effects are not computed in the diff; translate both records |
| `protein_analyze`, `protein_analyze_digest` | `protein_properties`, `protein_digest`. **Antibody CDR / liability analysis is not offered:** no honest source or data table is available |
| `construct_diagnose`, `construct_export`, `construct_create`, `order_export_vendor_sheet` | `lint_sequence`, `convert_file`, `write_sequence_file`, `order_sheet` / `write_order_sheet` |
| `sequence_blast_local` | **Not offered:** a local BLAST needs a database and an engine CloneBio does not ship, and the server has no network. `align_sequences` and `crispr_genome_offtargets` cover alignment and genome-wide guide search of FASTA files you provide |
| `clone_combinatorial_batch`, `cloning_compose_plan`, `order_plan_experiment` | not offered as tools: the agent composes plans from the tools above |
| `assay_analyze_plate` | not offered: no plate-reader module is registered |
| `vault_*`, `lims_*`, `ui_*`, `notion_sync*`, `google_workspace_sync`, `db_fetch_public_sequence`, `construct_export_pdf` | out of scope by design (no vault, no accounts, no network, no window control; the app makes PDFs) |

Beyond pStash: `crispr_genome_offtargets` with bulges, `cas13_design`, `ice_analyze`, `amplicon_analyze`, `qpcr_design`, `lamp_design`, `snapgene_history`, `design_insert`, `ligation_amounts`, `multiple_alignment` and `phylogenetic_tree`, `structure_summary`, `protocol_card`, `list_reference`, and the safety properties above (read-only by default, confined to folders, never replaces a file, bounded output).

## For developers

`crates/clonebio-cli/src/mcp/`: `mod.rs` is the protocol, `sandbox.rs` the path policy, `registry.rs` the table of tools, and the tools are in `tools.rs` (the first 16), `design.rs`, `cloning.rs`, `analysis.rs`, `outputs.rs`, `crispr_extra.rs` (Cas13, prime editing, ICE, amplicon NGS), `qpcr.rs`, `lamp.rs`, `rna_fold.rs`, `gateway.rs`, `snapgene.rs`, `motif.rs` (with its own small regular-expression engine and the PROSITE translator) and `docops.rs` (diff, edit, TA/blunt cloning). `ext.rs` holds the helpers those later modules share (strict argument check, named-sequence lists, 1-based span conversion, writing a record in any format).

**Adding a module of tools (the extension point).** Write `pub static TOOLS: &[ToolDef] = &[...]` in `mcp/<name>.rs` (copy the shape of `cloning.rs`; helpers for arguments, caps and schemas are `pub(super)` in `tools.rs`), add `mod <name>;` beside the others in `mcp/mod.rs`, and add one line, `super::<name>::TOOLS,`, to `ALL` in `registry.rs`. Each tool is a name, title, description, JSON Schema, a `writes` flag (a writer must go through `Sandbox::write_new` and say `--allow-write` in its description) and `fn(&Ctx, &Value) -> Result<Value, ToolErr>`. `registry::problems` (run by the unit test `registry_is_valid` on the real table, and shown catching bad modules in `a_new_module_registers_with_one_slice`) checks names, schemas and the writer rule.

**Tests.** `tests/mcp.rs`: protocol, limits, path policy, cancellation, and differential checks of the first tools against the command line and core. `tests/mcp_tools.rs`: every tool's schema and annotations, `tests/mcp_golden.json` (one request and the expected parts of the response for every tool; a new tool without a case fails. The cases record what the tools return today, on synthetic fixtures the test builds; they are regression guards, not independent proof that the numbers are right, which is what the core module tests and the checks against outside tools are for), truncation, error codes, writers and the path policy for the newer tools, and the stdio protocol from a cold start. When the tool count changes update `TOOL_COUNT` in `tests/mcp_tools.rs`, the golden file and the heading above.
