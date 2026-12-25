//! Sample states for the screenshot harness (`--view align`, `align-global`, `trace`, `bam`, `sanger`) and for the tests: a synthetic
//! ABIF trace written byte by byte (like `main:test/helpers/synthtrace.js`), a synthetic BAM analysis, and tabs with results in them.
use super::{alignment::{self, AlignmentTab, Job, Mode, Scoring, Seq}, bam::{BamFile, BamView, RefDoc}, sanger::SangerTab, trace::TraceView};
use crate::{state::{AppCtx, Tab}, view::{View, ViewKind}};
use clonebio_core::{examples, formats};
use clonebio_net::bam::{Analysis, Reference, SampledRead, Variant};

/// Options of the synthetic trace.
#[derive(Clone, Default)]
pub struct SynthOpts { pub quality: Option<Vec<u8>>, pub blobs: Vec<(usize, usize)>, pub second: Vec<(usize, char, f64)>, pub name: String }

fn put16(v: &mut Vec<u8>, x: i16) { v.extend(x.to_be_bytes()); }
fn put32(v: &mut Vec<u8>, x: i32) { v.extend(x.to_be_bytes()); }

/// An .ab1 file (ABIF) with one Gaussian peak per base, spacing 10, sigma 2 (wide for blobs), height 1000. Channel order GATC.
pub fn synth_ab1(bases: &str, o: &SynthOpts) -> Vec<u8> {
    let sp = 10.0f64; let sigma = 2.0f64; let height = 1000.0f64;
    let n = bases.len();
    let length = (n + 2) * 10;
    let mut ch: Vec<Vec<f64>> = vec![vec![0.0; length]; 4];
    let idx = |c: char| "GATC".find(c);
    let add = |ch: &mut Vec<Vec<f64>>, c: char, centre: f64, h: f64, s: f64| { if let Some(i) = idx(c) { for (x, v) in ch[i].iter_mut().enumerate() { *v += h * (-((x as f64 - centre).powi(2)) / (2.0 * s * s)).exp(); } } };
    let mut peaks = vec![];
    for (k, b) in bases.chars().enumerate() {
        let c = (k as f64 + 1.0) * sp;
        peaks.push(c as i32);
        let wide = o.blobs.iter().any(|r| k >= r.0 && k < r.1);
        add(&mut ch, b, c, height, if wide { 12.0 } else { sigma });
        if let Some(s) = o.second.iter().find(|s| s.0 == k) { add(&mut ch, s.1, c, height * s.2, sigma); }
    }
    let quality: Vec<u8> = o.quality.clone().unwrap_or_else(|| vec![40; n]);
    // data blocks, then the directory
    let mut data: Vec<u8> = vec![];
    let mut dir: Vec<(&str, i32, i32, i32, usize, usize)> = vec![]; // name, number, type, count, size, offset (from the file start)
    let base = 128usize;
    let mut add_block = |data: &mut Vec<u8>, name: &'static str, number: i32, typ: i32, count: i32, bytes: Vec<u8>| {
        let off = base + data.len();
        let size = bytes.len();
        data.extend(&bytes);
        dir.push((name, number, typ, count, size, off));
    };
    add_block(&mut data, "PBAS", 2, 2, n as i32, bases.as_bytes().to_vec());
    add_block(&mut data, "PCON", 2, 1, n as i32, quality.clone());
    add_block(&mut data, "PLOC", 2, 4, n as i32, peaks.iter().flat_map(|p| (*p as i16).to_be_bytes()).collect());
    add_block(&mut data, "FWO_", 1, 2, 4, b"GATC".to_vec());
    for i in 0..4 { add_block(&mut data, "DATA", 9 + i as i32, 4, length as i32, ch[i].iter().flat_map(|v| (v.round() as i16).to_be_bytes()).collect()); }
    let name = if o.name.is_empty() { "synthetic".to_string() } else { o.name.clone() };
    add_block(&mut data, "SMPL", 1, 19, name.len() as i32 + 1, { let mut b = name.clone().into_bytes(); b.push(0); b });
    add_block(&mut data, "MODL", 1, 19, 7, b"3730xl\0".to_vec());
    let dir_off = base + data.len();
    let mut f: Vec<u8> = vec![];
    f.extend(b"ABIF"); put16(&mut f, 101);
    // the root entry at byte 6: count at 18, offset at 26
    f.extend(b"tdir"); put32(&mut f, 1); put16(&mut f, 1023); put16(&mut f, 28); put32(&mut f, dir.len() as i32); put32(&mut f, (dir.len() * 28) as i32); put32(&mut f, dir_off as i32); put32(&mut f, 0);
    f.resize(base, 0);
    f.extend(&data);
    for (name, number, typ, count, size, off) in &dir {
        f.extend(name.as_bytes()); put32(&mut f, *number); put16(&mut f, *typ as i16); put16(&mut f, 1); put32(&mut f, *count); put32(&mut f, *size as i32);
        if *size <= 4 { let mut inline = data[off - base..off - base + size].to_vec(); inline.resize(4, 0); f.extend(inline); } else { put32(&mut f, *off as i32); }
        put32(&mut f, 0);
    }
    f
}

/// A deterministic read of 440 bases of the example plasmid with a few miscalls and a weak start and end.
pub fn demo_read() -> (String, Vec<u8>) {
    let plasmid = example_doc().seq.to_uppercase();
    let mut b: Vec<char> = plasmid[1100..1540].chars().collect();
    for (i, c) in [(120usize, 'A'), (260, 'T')] { b[i] = if b[i] == c { 'G' } else { c }; }
    let bases: String = b.iter().collect();
    let q: Vec<u8> = (0..bases.len()).map(|i| if i < 25 { 12 + (i as u8) / 2 } else if i > bases.len() - 40 { 38u8.saturating_sub(((i + 40 - bases.len()) * 2) as u8) } else if i == 120 || i == 260 || (300..312).contains(&i) { 14 } else { 36 + (i % 5) as u8 }).collect();
    let bytes = synth_ab1(&bases, &SynthOpts { quality: Some(q), blobs: vec![(300, 312)], second: vec![(200, if bases.as_bytes()[200] == b'A' { 'G' } else { 'A' }, 0.45)], name: "demo-read-F".into() });
    (bases, bytes)
}

pub fn example_doc() -> formats::Doc { formats::parse_genbank(examples::PLASMID_GB).remove(0) }

fn push(ctx: &mut AppCtx, kind: ViewKind, view: Box<dyn View>) {
    let id = ctx.next_id; ctx.next_id += 1;
    let (title, meta, icon, dirty) = (view.title(), view.meta(), view.icon(), view.dirty());
    ctx.tabs.push(Tab { id, bench: ctx.active_bench, pinned: false, kind, view: Some(view), title, meta, icon, dirty });
    ctx.active = Some(id);
}

fn workspace_with_plasmid() -> AppCtx {
    let mut a = AppCtx::default();
    a.benches[0].name = "Bench 1".into();
    crate::views::register_all(&mut a);
    a.open_doc(example_doc());
    a
}

fn mutate(s: &str, at: &[usize]) -> String {
    let mut b: Vec<char> = s.chars().collect();
    for &i in at { b[i] = match b[i] { 'A' => 'G', 'C' => 'T', 'G' => 'A', _ => 'C' }; }
    b.into_iter().collect()
}

fn pasted(key: &str, name: &str, seq: String) -> Seq { Seq { key: key.into(), name: name.into(), seq, protein: false, pasted: true, source: "pasted" } }

/// The Alignment tab as it opens from the example plasmid, nothing run yet.
pub fn align_empty() -> AppCtx {
    let mut ctx = workspace_with_plasmid();
    let mut tab = AlignmentTab::new();
    tab.m.use_reference(Some(1), None);
    push(&mut ctx, ViewKind::Align, Box::new(tab));
    ctx
}

/// Alignment tab: three reads against the open example plasmid (one of them the other way round), result shown.
pub fn align_reads() -> AppCtx {
    let mut ctx = workspace_with_plasmid();
    let plasmid = example_doc().seq.to_uppercase();
    let mut tab = AlignmentTab::new();
    let reads = vec![
        pasted("p1", "read-1", mutate(&plasmid[1000..1480], &[60, 200, 333])),
        pasted("p2", "read-2 (reverse)", clonebio_core::dna::reverse_complement(&mutate(&plasmid[1300..1800], &[10, 11, 250]))),
        pasted("p3", "read-3", plasmid[900..1350].to_string()),
    ];
    tab.m.pasted = reads.clone();
    tab.m.use_reference(Some(1), Some(Mode::Reads));
    for r in &reads { tab.m.pick(&r.key, true); }
    let mut all = vec![Seq { key: "t1".into(), name: "synPUC".into(), seq: plasmid.clone(), protein: false, pasted: false, source: "open" }];
    all.extend(reads);
    let job = Job { picked: all, mode: Mode::Reads, ref_key: Some("t1".into()), scoring: Scoring::default(), codon: false, table: 1 };
    tab.m.result = Some(alignment::compute(&job, &|_| {}).expect("demo alignment"));
    push(&mut ctx, ViewKind::Align, Box::new(tab));
    ctx
}

/// Alignment tab: four related sequences aligned end to end, with a tree drawn.
pub fn align_global() -> AppCtx {
    let mut ctx = workspace_with_plasmid();
    let plasmid = example_doc().seq.to_uppercase();
    let base = plasmid[200..560].to_string();
    let seqs = vec![pasted("p1", "variant-A", base.clone()), pasted("p2", "variant-B", mutate(&base, &[30, 31, 150])), pasted("p3", "variant-C", mutate(&base, &[30, 220, 300])), pasted("p4", "variant-D", format!("{}{}", &base[..100], &base[112..]))];
    let mut tab = AlignmentTab::new();
    tab.m.pasted = seqs.clone();
    tab.m.set_how(Mode::Global);
    for s in &seqs { tab.m.pick(&s.key, true); }
    let job = Job { picked: seqs, mode: Mode::Global, ref_key: None, scoring: Scoring::default(), codon: false, table: 1 };
    tab.m.result = Some(alignment::compute(&job, &|_| {}).expect("demo alignment"));
    tab.m.make_figure("tree").expect("tree");
    push(&mut ctx, ViewKind::Align, Box::new(tab));
    ctx
}

/// A trace tab on the synthetic read, compared with the example plasmid.
pub fn trace() -> AppCtx {
    let mut ctx = workspace_with_plasmid();
    let (_, bytes) = demo_read();
    let mut v = TraceView::from_bytes("demo-read-F", &bytes).expect("synthetic trace");
    if let Some(m) = v.m.as_mut() {
        m.refs = vec![("synPUC".into(), example_doc().seq.clone())];
        m.mixed_on = true; m.redraw();
        m.scale = 2.2; m.scroll_x = 1000.0; m.w = 1000.0; m.clamp();
        m.select(Some(120));
    }
    v.want_ref = Some("synPUC".into());
    push(&mut ctx, ViewKind::Trace, Box::new(v));
    ctx
}

/// The Sanger tab with two reads ticked and an assembly shown.
pub fn sanger() -> AppCtx {
    let mut ctx = workspace_with_plasmid();
    let (_, bytes) = demo_read();
    let plasmid = example_doc().seq.to_uppercase();
    let second = synth_ab1(&clonebio_core::dna::reverse_complement(&plasmid[1400..1800]), &SynthOpts { name: "demo-read-R".into(), ..Default::default() });
    let mut tab = SangerTab::new();
    tab.m.add_trace_files(&[("demo-read-F.ab1".into(), bytes), ("demo-read-R.ab1".into(), second)]);
    tab.m.ref_tab = Some(1);
    tab.m.assemble();
    tab.m.verify(&example_doc());
    push(&mut ctx, ViewKind::Trace, Box::new(tab));
    ctx
}

/// The Sanger tab with a FASTQ run checked against the plasmid: reads simulated from a copy with one planted change and one deletion.
pub fn sanger_plasmid() -> AppCtx {
    let mut ctx = workspace_with_plasmid();
    let doc = example_doc();
    let plasmid: Vec<char> = doc.seq.to_uppercase().chars().collect();
    let mut mutant = plasmid.clone();
    mutant[900] = if mutant[900] == 'A' { 'G' } else { 'A' };
    mutant.drain(1300..1307);
    let mutant: String = mutant.into_iter().collect();
    let two = format!("{mutant}{mutant}");
    let mut seed = 99u64;
    let mut rnd = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
    let mut fq = String::new();
    for k in 0..40 {
        let len = 900 + rnd(800);
        let s = &two[rnd(mutant.len())..][..len];
        let mut read: String = if rnd(2) == 0 { clonebio_core::dna::reverse_complement(s) } else { s.to_string() };
        read = read.chars().map(|c| if rnd(100) < 2 { ['A', 'C', 'G', 'T'][rnd(4)] } else { c }).collect();
        fq.push_str(&format!("@read{k}\n{read}\n+\n{}\n", "5".repeat(read.len())));
    }
    let ref_doc = doc.clone();
    let mut tab = SangerTab::new();
    tab.m.ref_tab = Some(1);
    tab.fq.open_text("run-001.fastq", fq.clone());
    tab.pc.run_blocking("run-001.fastq", &ref_doc, &fq);
    tab.scroll_once = Some((1200.0, 6));
    push(&mut ctx, ViewKind::Sanger, Box::new(tab));
    ctx
}

/// A synthetic analysis of a BAM file against `ref_seq`: 120 reads of 150 bases, a variant in most of them, a deletion.
pub fn bam_analysis(ref_seq: &str) -> Analysis {
    let len = ref_seq.len().min(2657);
    let mut seed = 12345u32;
    let mut rnd = move || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); seed as f64 / 4294967296.0 };
    let alt_at = 700usize;
    let ref_chars: Vec<char> = ref_seq.to_uppercase().chars().collect();
    let alt = if ref_chars[alt_at] == 'A' { 'G' } else { 'A' };
    let (mut sample, mut coverage) = (vec![], vec![0i32; len]);
    for i in 0..240 {
        let pos = (rnd() * (len - 150) as f64) as i32;
        let end = pos as i64 + 150;
        let mut mism = vec![];
        if (pos as usize..end as usize).contains(&alt_at) && i % 5 != 0 { mism.push((alt_at as i64, alt)); }
        if rnd() < 0.15 { let p = pos as i64 + (rnd() * 150.0) as i64; mism.push((p, 'T')); }
        for c in pos as usize..end as usize { coverage[c] += 1; }
        sample.push(SampledRead { pos, end, reverse: i % 2 == 1, mapq: if i % 17 == 0 { 10 } else { 60 }, cigar: "150M".into(), mismatches: mism, insertions: vec![] });
    }
    let depth = coverage[alt_at];
    let alt_s: &'static str = match alt { 'A' => "A", 'G' => "G", 'C' => "C", _ => "T" };
    let count = sample.iter().filter(|r| r.mismatches.iter().any(|m| m.0 == alt_at as i64)).count() as i32;
    Analysis { references: vec![Reference { name: "synPUC".into(), length: len as i32 }], ref_index: 0, name: "synPUC".into(), length: len, reads: 250, used: 240, coverage, variants: vec![Variant { pos: alt_at, kind: "SNV", ref_base: Some(ref_chars[alt_at]), alt: alt_s, count, depth, frequency: count as f64 / depth.max(1) as f64 }], sample }
}

/// The Alignment tab in BAM mode, showing the synthetic reads.
pub fn bam() -> AppCtx {
    let mut ctx = workspace_with_plasmid();
    let doc = example_doc();
    let file = BamFile { path: "demo.bam".into(), name: "demo.bam".into(), references: vec![Reference { name: "synPUC".into(), length: doc.seq.len() as i32 }] };
    let mut tab = AlignmentTab::new();
    tab.m.use_reference(Some(1), Some(Mode::Bam));
    tab.bam = Some(file.clone());
    let mut v = BamView::with_data(RefDoc { name: doc.name.clone(), seq: doc.seq.clone() }, file.clone(), bam_analysis(&doc.seq));
    let rd = RefDoc { name: doc.name.clone(), seq: doc.seq.clone() };
    v.m.px = 12.0; v.m.scroll_x = 8200.0; v.m.w = 940.0; v.m.clamp_scroll();
    v.m.click(100.0 + 0.0, &rd);
    tab.set_bam_view_for_demo(v, format!("t1:{}", doc.seq.len()));
    push(&mut ctx, ViewKind::Align, Box::new(tab));
    ctx
}

/// BAM mode before a reference is picked: the empty REFERENCE card, whose hint is the longest text in the side pane.
pub fn bam_noref() -> AppCtx {
    let mut ctx = workspace_with_plasmid();
    let mut tab = AlignmentTab::new();
    tab.m.use_reference(None, Some(Mode::Bam));
    push(&mut ctx, ViewKind::Align, Box::new(tab));
    ctx
}

/// `--view` names of this group.
pub fn by_name(name: &str) -> Option<AppCtx> {
    Some(match name { "align-empty" => align_empty(), "align" => align_reads(), "align-global" => align_global(), "trace" => trace(), "sanger" => sanger(), "sanger-plasmid" => sanger_plasmid(), "bam" => bam(), "bam-noref" => bam_noref(), _ => return None })
}
