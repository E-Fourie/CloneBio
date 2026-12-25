//! The primers group (thermo, fold, primers, primeralign, pcr, primerdesign, primerspec, primerlist, degenerate,
//! mutagenesis, overlapdesign, calc) must give exactly what the JavaScript gives. Fixtures come from
//! `node d415f88:scripts/rust-parity-gen.js` (d415f88:scripts/parity/primers.js).
//!
//! Floating point: the arithmetic is performed in the same order as the JS, so results are expected to be
//! bit-identical. The one place a difference can arise is the maths library (`ln`, `log10`, `log2`, `powf`: V8 uses
//! its own fdlibm port, Rust the platform libm, and these may differ in the last place). Where a test needs a
//! tolerance it says so next to the number (`TOL_*`); everything else is compared exactly.

mod primers_common;

use clonebio_core::*;
use primers_common::*;
use serde_json::{json, Value};

/// Relative tolerance for results that go through `ln`/`log10`/`log2`/`powf` AND whose JS value is itself rounded
/// from them. 0 means bit-exact; raised only if a comparison below fails by a last-place difference.
const TOL_LIBM: f64 = 0.0;

fn conds(x: &Value) -> Value { x.clone() }

fn tm_opts(o: &Value) -> thermo::TmOpts {
    thermo::TmOpts {
        role: o.get("role").and_then(|r| r.as_str()).map(|s| s.to_string()),
        from: o.get("from").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        upper_bound: o.get("upperBound").and_then(|x| x.as_bool()).unwrap_or(false),
    }
}

// ───────────────────────── thermo ─────────────────────────

/// Numbers compare by value (the JS has no int/float split, serde_json does).
fn same(got: &Value, want: Value) { Cmp::new(0.0).eq(&want, got, "const").unwrap() }

#[test]
fn consts_match_js() {
    let fx = load("consts");
    let c = &fx["consts"][0]["out"];
    let nn: serde_json::Map<String, Value> = thermo::NN.iter().map(|(k, h, s)| (k.to_string(), json!([h, s]))).collect();
    let mut cmp = Cmp::new(0.0);
    let chk = |cmp: &mut Cmp, got: Value, key: &str| cmp.eq(&got, &c[key], key).unwrap();
    chk(&mut cmp, Value::Object(nn), "NN");
    chk(&mut cmp, json!({ "mono": thermo::DEFAULT_MONO, "mg": thermo::DEFAULT_MG, "dntp": thermo::DEFAULT_DNTP, "conc": thermo::DEFAULT_CONC }), "DEFAULT_CONDITIONS");
    chk(&mut cmp, v(thermo::presets()), "PRESETS");
    chk(&mut cmp, v(thermo::MODEL_IDS), "MODEL_IDS");
    chk(&mut cmp, v(thermo::SALT_MODELS), "SALT_MODELS");
    chk(&mut cmp, v(thermo::STRAND_MODELS), "STRAND_MODELS");
    chk(&mut cmp, json!({ "owczarzy": thermo::EXPERIMENTAL_OWCZARZY }), "EXPERIMENTAL");
    chk(&mut cmp, json!({ "dmso": thermo::ADDITIVE_DMSO, "formamide": thermo::ADDITIVE_FORMAMIDE }), "ADDITIVE_DEFAULTS");
    same(&c["ADDITIVE_RANGES"]["dmso"]["lo"], json!(thermo::ADDITIVE_RANGE_DMSO.0));
    same(&c["ADDITIVE_RANGES"]["dmso"]["hi"], json!(thermo::ADDITIVE_RANGE_DMSO.1));
    same(&c["ADDITIVE_RANGES"]["formamide"]["lo"], json!(thermo::ADDITIVE_RANGE_FORMAMIDE.0));
    same(&c["ADDITIVE_RANGES"]["formamide"]["hi"], json!(thermo::ADDITIVE_RANGE_FORMAMIDE.1));
    same(&c["MG_DNTP_K"], json!(thermo::MG_DNTP_K));
    same(&c["MG_DNTP_K_CHECK"]["lo"], json!(thermo::MG_DNTP_K_RANGE.0));
    same(&c["MG_DNTP_K_CHECK"]["hi"], json!(thermo::MG_DNTP_K_RANGE.1));
    // fold
    same(&c["foldLimits"]["mismatch"], json!(fold::MISMATCH));
    same(&c["foldLimits"]["terminalAT"], json!(fold::TERMINAL_AT));
    same(&c["foldLimits"]["init"], json!(fold::INIT));
    same(&c["foldLimits"]["minPairs"], json!(fold::MIN_PAIRS));
    same(&c["foldLimits"]["maxMismatches"], json!(fold::MAX_MISMATCHES));
    same(&c["foldLimits"]["minLoop"], json!(fold::MIN_LOOP));
    same(&c["foldLimits"]["maxLoop"], json!(fold::MAX_LOOP));
    same(&c["foldLimits"]["minDuplexPairs"], json!(fold::MIN_DUPLEX_PAIRS));
    for l in 3..=10usize { same(&c["foldLoop"][l.to_string()], json!(fold::loop_penalty(l))) }
    // mutagenesis
    let ml = &c["mutLimits"];
    same(&ml["tailMax"], json!(mutagenesis::TAIL_MAX));
    same(&ml["overlapTailMin"], json!(mutagenesis::OVERLAP_TAIL_MIN));
    same(&ml["minFlank"], json!(mutagenesis::MIN_FLANK));
    same(&ml["longPrimer"], json!(mutagenesis::LONG_PRIMER));
    same(&ml["targetTm"], json!(mutagenesis::TARGET_TM));
    same(&ml["minLen"], json!(mutagenesis::MIN_LEN));
    same(&ml["maxLen"], json!(mutagenesis::MAX_LEN));
    same(&c["mutMethods"], v(mutagenesis::METHODS));
    for m in mutagenesis::METHODS { same(&c["mutLabel"][m], json!(mutagenesis::label(m))) }
    // overlap design
    let ol = &c["overlapLimits"];
    same(&ol["gcLow"], json!(overlapdesign::GC_LOW));
    same(&ol["gcHigh"], json!(overlapdesign::GC_HIGH));
    same(&ol["runFrom"], json!(overlapdesign::RUN_FROM));
    same(&ol["hairpinDg"], json!(overlapdesign::HAIRPIN_DG));
    same(&ol["dimerDg"], json!(overlapdesign::DIMER_DG));
    same(&ol["repeatPenalty"], json!(overlapdesign::REPEAT_PENALTY));
    same(&ol["lengthWeight"], json!(overlapdesign::LENGTH_WEIGHT));
    same(&ol["balanceWeight"], json!(overlapdesign::BALANCE_WEIGHT));
    same(&ol["bindMin"], json!(overlapdesign::BIND_MIN));
    same(&ol["bindMax"], json!(overlapdesign::BIND_MAX));
    same(&ol["bindTm"], json!(overlapdesign::BIND_TM));
    chk(&mut cmp, v(overlapdesign::presets()), "overlapPresets");
    // degenerate, spec, design defaults
    same(&c["degLimits"]["maxExpand"], json!(degenerate::MAX_EXPAND));
    chk(&mut cmp, v(degenerate::schemes()), "degSchemes");
    same(&c["degAmino"], json!(degenerate::AMINO));
    chk(&mut cmp, v(primerspec::limits()), "specLimits");
    same(&c["specScope"], json!(primerspec::SCOPE_TEXT));
    same(&c["designRules"], v(primerdesign::RULES));
    same(&c["bpMass"], json!(calc::BP_MASS));
    same(&c["plistColor"], json!(primerlist::PRIMER_COLOR));
    let d = &c["designDefaults"];
    same(&d["product"]["min"], json!(100)); same(&d["product"]["max"], json!(1000));
    same(&d["len"]["min"], json!(18)); same(&d["len"]["max"], json!(30));
    same(&d["tm"]["min"], json!(57)); same(&d["tm"]["opt"], json!(60)); same(&d["tm"]["max"], json!(63));
    same(&d["gc"]["min"], json!(40)); same(&d["gc"]["max"], json!(60));
    same(&d["clamp"]["min"], json!(1)); same(&d["clamp"]["max"], json!(3));
    same(&d["variantEnd3"], json!(5)); same(&d["maxTmDiff"], json!(3)); same(&d["maxRun"], json!(4)); same(&d["top"], json!(5)); same(&d["shortlist"], json!(40));
}

#[test]
fn thermo_conditions_match_js() {
    let fx = load("thermo");
    run(&fx, "normalise", 0.0, |i| v(thermo::normalise_conditions(i)));
    run(&fx, "toStored", 0.0, thermo::to_stored);
    run(&fx, "applyChange", 0.0, |i| v(thermo::apply_change(&i["current"], &i["patch"])));
}

#[test]
fn thermo_tm_matches_js() {
    let fx = load("thermo");
    run(&fx, "tm", TOL_LIBM, |i| v(thermo::tm(s(&i["seq"]), &i["cond"], &tm_opts(&i["opts"]))));
}

/// The Primer3 reference oligos (data/primer3-tm.json): same value as the JS, and within 0.01 C of Primer3.
#[test]
fn thermo_agrees_with_primer3() {
    let fx = load("thermo");
    let worst = std::cell::Cell::new(0f64);
    run(&fx, "primer3", TOL_LIBM, |i| {
        let t = thermo::tm(s(&i["seq"]), &i["cond"], &thermo::TmOpts::default()).tm;
        worst.set(worst.get().max((t - f(&i["primer3"])).abs()));
        json!(t)
    });
    assert!(worst.get() < 0.01, "worst difference from Primer3 {}", worst.get());
}

#[test]
fn thermo_words_match_js() {
    let fx = load("thermo");
    let res = |i: &Value| thermo::tm(s(&i["seq"]), &i["cond"], &tm_opts(&i["opts"]));
    run(&fx, "describe", 0.0, |i| { let r = res(i); v(thermo::describe_conditions(&i["cond"], i["withResult"].as_bool().unwrap().then_some(&r), i["role"].as_str())) });
    run(&fx, "detailLines", 0.0, |i| { let r = res(i); v(thermo::detail_lines(i["withResult"].as_bool().unwrap().then_some(&r), &i["cond"])) });
    run(&fx, "noteHtml", 0.0, |i| { let r = res(i); json!(thermo::note_html(&i["cond"], i["role"].as_str(), i["withResult"].as_bool().unwrap().then_some(&r))) });
    run(&fx, "tipText", 0.0, |i| { let r = res(i); json!(thermo::tip_text(&i["cond"], i["withResult"].as_bool().unwrap().then_some(&r))) });
}

#[test]
fn thermo_misc_matches_js() {
    let fx = load("thermo");
    run(&fx, "misc", TOL_LIBM, |i| match s(&i["fn"]) {
        "assumptions" => v(thermo::describe_assumptions(&i["cond"])),
        "additiveShift" => v(thermo::additive_shift(&i["cond"])),
        "effectiveMonovalent" => json!(thermo::effective_monovalent(&i["cond"])),
        "freeMg" => json!(thermo::free_mg(&i["cond"])),
        "longDnaTm" => json!(thermo::long_dna_tm(f(&i["gc"]), f(&i["length"]), &i["cond"])),
        "duplexDG" => json!(thermo::duplex_dg(s(&i["seq"]))),
        "clean" => json!(thermo::clean(s(&i["seq"]))),
        "stackDG" => json!(thermo::stack_dg(s(&i["a"]).as_bytes()[0], s(&i["b"]).as_bytes()[0])),
        other => panic!("{other}"),
    });
    run(&fx, "tmPrimer", TOL_LIBM, |i| {
        let w = &i["where"];
        let spec = thermo::TailSpec { annealed_length: w["annealedLength"].as_u64().map(|x| x as usize), tail: w["tail"].as_u64().unwrap_or(0) as usize, upper_bound: w["upperBound"].as_bool().unwrap_or(false) };
        v(thermo::tm_primer(s(&i["seq"]), &spec, &i["cond"]))
    });
    run(&fx, "tmOverlap", TOL_LIBM, |i| v(thermo::tm_overlap(s(&i["seq"]), &i["cond"])));
    run(&fx, "annealing", 0.0, |i| {
        let list: Vec<thermo::AnnealInput> = i["results"].as_array().unwrap().iter().map(|r| thermo::AnnealInput { tm: f(&r["tm"]), upper_bound: r["upperBound"].as_bool().unwrap() }).collect();
        v(thermo::annealing(&list, &i["cond"]))
    });
}

// ───────────────────────── fold, primers, align ─────────────────────────

#[test]
fn fold_matches_js() {
    let fx = load("fold");
    run(&fx, "hairpin", TOL_LIBM, |i| v(fold::hairpin(s(i))));
    run(&fx, "dimer", TOL_LIBM, |i| v(fold::dimer(s(&i["a"]), s(&i["b"]))));
    run(&fx, "threePrime", TOL_LIBM, |i| json!(fold::three_prime_stability(s(&i["seq"]), i["n"].as_u64().map(|x| x as usize))));
    run(&fx, "loopPenalty", TOL_LIBM, |i| json!(fold::loop_penalty(i.as_u64().unwrap() as usize)));
}

#[test]
fn primers_match_js() {
    let fx = load("primers");
    run(&fx, "describe", TOL_LIBM, |i| v(primers::describe(s(&i["seq"]), &i["cond"])));
    run(&fx, "estimates", TOL_LIBM, |i| { let q = s(&i["seq"]); json!([primers::hairpin_estimate(q), primers::dimer_estimate(q, q)]) });
    run(&fx, "wallace", 0.0, |i| json!(primers::wallace(s(i))));
    run(&fx, "gcPercent", 0.0, |i| json!(primers::gc_percent(s(i))));
    run(&fx, "runs", 0.0, |i| json!([primers::longest_run(s(i)), primers::longest_dinuc_repeat(s(i))]));
    run(&fx, "conditions", 0.0, primers::conditions);
    run(&fx, "tm", TOL_LIBM, |i| json!(primers::tm(s(&i["seq"]), &i["cond"])));
    run(&fx, "dnaFacts", TOL_LIBM, |i| v(primers::dna_facts(s(&i["text"]), &i["cond"])));
}

#[test]
fn primeralign_matches_js() {
    let fx = load("align");
    run(&fx, "align", 0.0, |i| v(primeralign::align(s(&i["primer"]), s(&i["template"]))));
}

// ───────────────────────── pcr ─────────────────────────

#[test]
fn pcr_matches_js() {
    let fx = load("pcr");
    run(&fx, "bindingSites", TOL_LIBM, |i| v(pcr::binding_sites(s(&i["seq"]), i["circular"].as_bool().unwrap(), s(&i["primer"]), &de(&i["opts"]))));
    run(&fx, "pcr", TOL_LIBM, |i| { let p: Vec<pcr::PrimerIn> = de(&i["primers"]); v(pcr::pcr(s(&i["seq"]), i["circular"].as_bool().unwrap(), &p, &de(&i["opts"]))) });
    run(&fx, "productDoc", TOL_LIBM, |i| {
        let doc = &i["doc"];
        let p: Vec<pcr::PrimerIn> = de(&i["primers"]);
        let prods = pcr::pcr(s(&doc["seq"]), doc["circular"].as_bool().unwrap(), &p, &Default::default());
        r(pcr::product_doc(doc, &prods[i["which"].as_u64().unwrap() as usize], i["name"].as_str()))
    });
    run(&fx, "penalty", TOL_LIBM, |i| {
        let o = &i["opts"];
        v(pcr::primer_penalty(s(&i["binding"]), &pcr::PenaltyOpts { target_tm: f(&o["targetTm"]), conditions: &o["conditions"] }, i["siteCount"].as_u64().unwrap() as usize))
    });
    run(&fx, "designPair", TOL_LIBM, |i| r(pcr::design_pair(s(&i["seq"]), (i["region"]["from"].as_i64().unwrap(), i["region"]["to"].as_i64().unwrap()), &de(&i["opts"]))));
    run(&fx, "designMutagenesis", TOL_LIBM, |i| r(pcr::design_mutagenesis(s(&i["seq"]), i["circular"].as_bool().unwrap(), &de(&i["change"]), &de(&i["opts"]))));
    run(&fx, "take", 0.0, |i| v(pcr::take(s(&i["seq"]), i["from"].as_i64().unwrap(), i["len"].as_i64().unwrap(), i["circular"].as_bool().unwrap())));
    run(&fx, "cleanPrimer", 0.0, |i| json!(pcr::clean_primer(s(i))));
}

#[test]
fn primerdesign_matches_js() {
    let fx = load("design");
    run(&fx, "designPrimers", TOL_LIBM, |i| r(primerdesign::design_primers(s(&i["template"]), &de(&i["opts"]))));
}

// ───────────────────────── primerspec ─────────────────────────

#[test]
fn primerspec_matches_js() {
    let fx = load("spec");
    run(&fx, "buildIndex", 0.0, |i| {
        let t: Vec<primerspec::Target> = de(&i["targets"]);
        r(primerspec::build_index(&t, i["k"].as_u64().map(|x| x as usize)).map(|ix| {
            json!({ "k": ix.k, "bases": ix.bases, "targets": ix.targets.iter().map(|t| {
                let mut e: Vec<(&u64, &Vec<usize>)> = t.table.iter().collect();
                e.sort();
                json!({ "name": t.name, "length": t.length, "circular": t.circular, "seq": t.seq, "table": e.iter().map(|(h, s)| json!([h, s])).collect::<Vec<_>>() })
            }).collect::<Vec<_>>() })
        }))
    });
    run(&fx, "check", 0.0, |i| { let (p, t): (Vec<primerspec::PrimerIn>, Vec<primerspec::Target>) = (de(&i["primers"]), de(&i["targets"])); r(primerspec::check(&p, &t, &de(&i["opts"]))) });
    run(&fx, "weight", 0.0, |i| json!(primerspec::mismatch_weight(f(i))));
}

// ───────────────────────── primerlist ─────────────────────────

#[test]
fn primerlist_matches_js() {
    let fx = load("list");
    run(&fx, "noteSequence", 0.0, |i| v(primerlist::note_sequence(i)));
    run(&fx, "primersOf", 0.0, |i| v(primerlist::primers_of(i)));
    run(&fx, "boundRange", 0.0, |i| {
        let feat = if i["index"].as_i64().unwrap() < 0 { Value::Null } else { i["doc"]["features"][i["index"].as_u64().unwrap() as usize].clone() };
        v(primerlist::bound_range(&i["doc"], &feat))
    });
    run(&fx, "primerFeature", 0.0, |i| { let st = &i["site"]; primerlist::primer_feature(s(&i["name"]), s(&i["seq"]), &primerlist::Site { from: st["from"].as_i64().unwrap(), to: st["to"].as_i64().unwrap(), strand: st["strand"].as_i64().unwrap() }) });
}

// ───────────────────────── degenerate ─────────────────────────

#[test]
fn degenerate_matches_js() {
    let fx = load("degenerate");
    run(&fx, "expandCodon", 0.0, |i| r(degenerate::expand_codon(s(i))));
    run(&fx, "analyse", 0.0, |i| r(degenerate::analyse(s(i))));
    run(&fx, "mixtureFreq", 0.0, |i| {
        let parts: Vec<(String, f64)> = i.as_array().unwrap().iter().map(|p| (s(&p[0]).to_string(), f(&p[1]))).collect();
        r(degenerate::mixture_freq(&parts).map(|(fr, c)| json!({ "freq": fr, "codonCount": c })))
    });
    // the coverage maths goes through ln and powf: a last-place difference from V8's fdlibm is possible
    run(&fx, "clones", TOL_LIBM, |i| match s(&i["fn"]) {
        "coverage" => json!(degenerate::clones_for_coverage(f(&i["N"]), f(&i["P"]))),
        "variant" => { let n = f(&i["N"]); let p = if n < 1.0 { n } else { 1.0 / if n == 0.0 || n.is_nan() { 1.0 } else { n } }; json!(degenerate::clones_for_variant(p, f(&i["P"]))) }
        "expected" => { let fr: Vec<f64> = i["freqs"].as_array().unwrap().iter().map(f).collect(); json!(degenerate::expected_coverage(&fr, f(&i["T"]))) }
        "all" => { let fr: Vec<f64> = i["freqs"].as_array().unwrap().iter().map(f).collect(); json!(degenerate::clones_for_all(&fr, f(&i["P"]))) }
        o => panic!("{o}"),
    });
    run(&fx, "multiSite", TOL_LIBM, |i| { let sc: Vec<String> = de(&i["schemes"]); r(degenerate::multi_site(&sc, i["opts"]["coverage"].as_f64())) });
    run(&fx, "findCodon", 0.0, |i| v(degenerate::find_codon(&degenerate::FindOpts { want: s(&i["want"]).to_string(), max_extra: i["maxExtra"].as_f64(), allow_stop: i["allowStop"].as_bool().unwrap_or(false) })));
    run(&fx, "expandPrimer", 0.0, |i| r(degenerate::expand_primer(s(&i["seq"]), i["limit"].as_f64())));
}

// ───────────────────────── mutagenesis ─────────────────────────

#[test]
fn mutagenesis_matches_js() {
    let fx = load("mut");
    run(&fx, "normalise", 0.0, |i| r(mutagenesis::normalise(&de(&i["change"]), i["n"].as_u64().map(|x| x as usize))));
    run(&fx, "apply", 0.0, |i| r(mutagenesis::apply(s(&i["seq"]), &de(&i["change"]))));
    run(&fx, "chooseMethod", 0.0, |i| r(mutagenesis::choose_method(&de(&i["change"]), i["template"]["circular"].as_bool())));
    run(&fx, "design", TOL_LIBM, |i| r(mutagenesis::design(s(&i["seq"]), i["circular"].as_bool().unwrap(), &de(&i["change"]), &de(&i["opts"]))));
    run(&fx, "saturation", TOL_LIBM, |i| r(mutagenesis::saturation(s(&i["seq"]), i["circular"].as_bool().unwrap(), &de(&i["spec"]))));
}

// ───────────────────────── overlapdesign ─────────────────────────

fn preset_ref(v: &Value, holder: &mut Option<overlapdesign::Preset>) -> bool {
    if v.is_string() { return false }
    *holder = Some(de(v));
    true
}

#[test]
fn overlapdesign_matches_js() {
    let fx = load("overlap");
    run(&fx, "presetOf", 0.0, |i| v(overlapdesign::preset_of(s(i))));
    run(&fx, "scoreOverlap", TOL_LIBM, |i| v(overlapdesign::score_overlap(s(&i["O"]), overlapdesign::preset_of(s(&i["preset"])).unwrap(), &de(&i["ctx"]))));
    run(&fx, "optimiseJunction", TOL_LIBM, |i| {
        let mut holder = None;
        let given = preset_ref(&i["preset"], &mut holder);
        let pr = if given { overlapdesign::PresetRef::Given(holder.as_ref().unwrap()) } else { overlapdesign::PresetRef::Id(s(&i["preset"])) };
        v(overlapdesign::optimise_junction(s(&i["left"]), s(&i["right"]), &pr, &de(&i["opts"])))
    });
    run(&fx, "planAssembly", TOL_LIBM, |i| {
        let mut holder = None;
        let given = preset_ref(&i["preset"], &mut holder);
        let pr = if given { overlapdesign::PresetRef::Given(holder.as_ref().unwrap()) } else { overlapdesign::PresetRef::Id(s(&i["preset"])) };
        let pieces: Vec<overlapdesign::PieceIn> = de(&i["pieces"]);
        r(overlapdesign::plan_assembly(&pieces, &pr, &de(&i["opts"])))
    });
}

// ───────────────────────── calc ─────────────────────────

#[test]
fn calc_matches_js() {
    let fx = load("calc");
    run(&fx, "parse", 0.0, |i| r(calc::parse(s(i))));
    run(&fx, "quantity", 0.0, |i| r(calc::quantity(f(&i["value"]), s(&i["unit"]))));
    run(&fx, "convert", 0.0, |i| r(calc::convert(&i["q"], s(&i["unit"]), i["mw"].as_f64())));
    run(&fx, "autoVolume", 0.0, |i| v(calc::auto_volume(f(i))));
    run(&fx, "dilution", 0.0, |i| r(calc::dilution(&de(i))));
    run(&fx, "dsDna", 0.0, |i| {
        let m = i["o"]["massPerBp"].as_f64();
        r(if s(&i["fn"]) == "pmol" { calc::ds_dna_pmol(f(&i["ng"]), f(&i["bp"]), m) } else { calc::ds_dna_ng(f(&i["ng"]), f(&i["bp"]), m) })
    });
    run(&fx, "wellArea", 0.0, |i| r(calc::well_area(f(i))));
    run(&fx, "seeding", 0.0, |i| r(calc::seeding(&de(i))));
    run(&fx, "passage", 0.0, |i| r(calc::passage(&de(i))));
    // Math.log2 and Math.pow
    run(&fx, "growth", 1e-14, |i| r(calc::growth(&de(i))));
}

#[allow(dead_code)]
fn unused(_: Value) -> Value { conds(&Value::Null) }
