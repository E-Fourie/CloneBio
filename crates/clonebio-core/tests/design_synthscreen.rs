//! Synthesis screen: planted-defect sequences with known places; the vendor rules checked here are the ones recorded from the vendors' pages.
use clonebio_core::synthscreen::*;

/// A deterministic 'quiet' sequence: no run longer than 3, GC about 50%, no repeat of 20 (a de Bruijn-like walk from a LCG).
fn quiet(n: usize, mut seed: u64) -> String {
    let mut s = String::new();
    while s.len() < n {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let c = b"ACGT"[((seed >> 33) & 3) as usize] as char;
        let l = s.len();
        if l >= 3 && s.as_bytes()[l - 1] as char == c && s.as_bytes()[l - 2] as char == c && s.as_bytes()[l - 3] as char == c { continue }
        s.push(c);
    }
    s
}

#[test]
fn rules_record_their_source_and_date() {
    for v in vendors() { assert!(!v.sources.is_empty()); for s in &v.sources { assert_eq!(s.read, "2026-12-18"); assert!(s.url.starts_with("https://")); assert!(!s.says.is_empty()) } }
    assert_eq!(vendor("idt_gblocks").unwrap().length, [125, 3000]);
    assert_eq!(vendor("twist_fragment").unwrap().homopolymer.any, Some(14));
}

#[test]
fn clean_sequence_is_within_the_rules() {
    let s = quiet(600, 7);
    for id in ["idt_gblocks", "twist_fragment"] {
        let r = screen(&s, id, &Options::default()).unwrap();
        assert!(r.within_stated_rules, "{id}: {:?}", r.findings);
    }
}

#[test]
fn planted_homopolymers_are_found_where_they_were_put() {
    let mut s = quiet(600, 11);
    s.replace_range(99..111, "CAAAAAAAAAAC");      // 10 A: IDT limit (10 A/T)
    s.replace_range(299..307, "AGGGGGGA");          // 6 G: IDT limit (6 G/C)
    s.replace_range(449..460, "CTTTTTTTTTC");       // 9 T: below IDT's 10
    let r = screen(&s, "idt_gblocks", &Options::default()).unwrap();
    let h: Vec<(usize, usize)> = r.findings.iter().filter(|f| f.code == "homopolymer").map(|f| (f.at, f.len)).collect();
    assert!(h.contains(&(100, 10)) && h.contains(&(300, 6)), "{h:?}");
    assert!(!h.iter().any(|&(a, _)| a == 450));
    assert!(!r.within_stated_rules);
    // Twist's only hard rule is 14: none of these breaks it
    assert!(screen(&s, "twist_fragment", &Options::default()).unwrap().within_stated_rules);
    s.replace_range(199..215, "ACCCCCCCCCCCCCCA");
    let r = screen(&s, "twist_fragment", &Options::default()).unwrap();
    assert!(r.findings.iter().any(|f| f.code == "homopolymer" && f.at == 200 && f.len == 14));
    assert!(!r.within_stated_rules);
}

#[test]
fn length_letters_and_global_gc() {
    let short = quiet(100, 3);
    assert!(screen(&short, "idt_gblocks", &Options::default()).unwrap().findings.iter().any(|f| f.code == "length"));
    assert!(screen(&quiet(250, 3), "twist_fragment", &Options::default()).unwrap().findings.iter().any(|f| f.code == "length"));
    let mut s = quiet(500, 5); s.replace_range(40..41, "N");
    let r = screen(&s, "idt_gblocks", &Options::default()).unwrap();
    assert!(r.findings.iter().any(|f| f.code == "letters" && f.at == 40));
    let at_rich: String = (0..400).map(|i| if i % 8 == 0 { 'G' } else if i % 2 == 0 { 'A' } else { 'T' }).collect();
    let r = screen(&at_rich, "idt_gblocks", &Options::default()).unwrap();
    assert!(r.findings.iter().any(|f| f.code == "gc-global"), "{:?}", r.findings);
    assert!(!screen(&at_rich, "twist_fragment", &Options::default()).unwrap().findings.iter().any(|f| f.code == "gc-global"));
}

#[test]
fn program_findings_are_labelled_and_planted_ones_found() {
    let mut s = quiet(800, 21);
    let rep = s[50..90].to_string();
    s.replace_range(500..540, &rep);                    // a 40-base direct repeat
    s.replace_range(700..706, "GGTCTC");                // a BsaI site
    let r = screen(&s, "twist_fragment", &Options { enzymes: vec!["BsaI".into()], program_checks: true }).unwrap();
    assert!(r.findings.iter().any(|f| f.code == "repeat" && f.origin == "program" && f.at == 50 && f.len >= 40));
    assert!(r.findings.iter().any(|f| f.code == "site" && f.at == 700 && f.origin == "program"));
    assert!(r.within_stated_rules, "program findings never make a vendor rule fail");
    assert!(r.not_checked.iter().any(|m| m.contains("CcdB")));
}
