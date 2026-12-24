//! Writes the synthetic pictures, traces and BAM reads of the screenshot scenes to `$AUDIT_DIR`, so the real Electron app can be given
//! the very same inputs (`scripts/ui-capture-real-cells-align.js`). Does nothing unless `AUDIT_DIR` is set.
use clonebio_app::views::{align::demo, cells::synth};

fn png(path: &str, im: &clonebio_core::cellcount::Image) {
    image::save_buffer(path, &im.data, im.width as u32, im.height as u32, image::ColorType::Rgba8).unwrap();
}

#[test]
fn write_fixtures() {
    let Ok(dir) = std::env::var("AUDIT_DIR") else { return };
    let cs = synth::centres(46, 900.0, 640.0, 42.0, 26.0, 1);
    png(&format!("{dir}/nuclei-dapi.png"), &synth::nuclei(900, 640, &cs, 2));
    let rad = 30.0;
    for (k, n) in [26usize, 22, 29].iter().enumerate() {
        let cs: Vec<(f64, f64, f64)> = synth::centres(*n, 1292.0, 970.0, 2.4 * rad, 50.0, 7 + k as u32).into_iter().map(|(x, y)| (x, y, rad)).collect();
        png(&format!("{dir}/TC_{:03}.png", k + 1), &synth::chamber(1292, 970, &cs, &synth::ChamberOpts { grid: synth::CHAMBER_SQUARE_PX, seed: 31 + k as u32, ..Default::default() }));
    }
    let (_, bytes) = demo::demo_read();
    std::fs::write(format!("{dir}/demo-read-F.ab1"), bytes).unwrap();
    let plasmid = demo::example_doc().seq.to_uppercase();
    let second = demo::synth_ab1(&clonebio_core::dna::reverse_complement(&plasmid[1400..1800]), &demo::SynthOpts { name: "demo-read-R".into(), ..Default::default() });
    std::fs::write(format!("{dir}/demo-read-R.ab1"), second).unwrap();
    std::fs::write(format!("{dir}/plasmid.txt"), &plasmid).unwrap();
    let a = demo::bam_analysis(&plasmid);
    let reads: Vec<_> = a.sample.iter().map(|r| serde_json::json!({"pos": r.pos, "reverse": r.reverse, "mapq": r.mapq, "mism": r.mismatches.iter().map(|m| (m.0, m.1.to_string())).collect::<Vec<_>>()})).collect();
    std::fs::write(format!("{dir}/bamreads.json"), serde_json::to_string(&reads).unwrap()).unwrap();
    let mutate = |s: &str, at: &[usize]| -> String { let mut b: Vec<char> = s.chars().collect(); for &i in at { b[i] = match b[i] { 'A' => 'G', 'C' => 'T', 'G' => 'A', _ => 'C' }; } b.into_iter().collect() };
    let reads = serde_json::json!([
        ["read-1", mutate(&plasmid[1000..1480], &[60, 200, 333])],
        ["read-2 (reverse)", clonebio_core::dna::reverse_complement(&mutate(&plasmid[1300..1800], &[10, 11, 250]))],
        ["read-3", plasmid[900..1350].to_string()]]);
    std::fs::write(format!("{dir}/align-reads.json"), reads.to_string()).unwrap();
    let base = plasmid[200..560].to_string();
    let glob = serde_json::json!([["variant-A", base.clone()], ["variant-B", mutate(&base, &[30, 31, 150])], ["variant-C", mutate(&base, &[30, 220, 300])], ["variant-D", format!("{}{}", &base[..100], &base[112..])]]);
    std::fs::write(format!("{dir}/align-global.json"), glob.to_string()).unwrap();
}
