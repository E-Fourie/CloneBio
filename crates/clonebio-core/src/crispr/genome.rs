//! Off-target search of a genome you supply as FASTA, entirely local.
//!
//! The index holds one entry per PAM site on either strand: the spacer packed two bits to a base, the PAM, the record and the
//! position. A guide with up to `max_mm` mismatches is found with the pigeonhole rule: cut the spacer into `max_mm + 1` blocks and
//! any hit has at least one block identical to the guide's, so only the entries sharing a block are compared (XOR and popcount).
//! Hits with bulges (an extra base in the DNA, or an extra base in the guide) are found by aligning the guide to the bases next to
//! every PAM site with a small dynamic program. The whole index lives in memory: fine for bacteria, yeast and plasmid libraries, not
//! for a human genome (about 3 x 10^8 NGG sites at about 20 bytes each).

use super::{base_bits, cfd_score, comp, for_each_site, mask, mit_hit_score};
use crate::dna::Range;

#[derive(Debug, Clone)]
pub struct Record { pub name: String, pub seq: Vec<u8>, pub circular: bool }

/// Reads FASTA text (upper-cases the sequence, keeps every letter so positions stay true; non-ACGT bases never form a site).
pub fn parse_fasta(text: &str, circular: bool) -> Vec<Record> {
    let mut out: Vec<Record> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(h) = line.strip_prefix('>') {
            let name = h.split_whitespace().next().unwrap_or("").to_string();
            out.push(Record { name, seq: Vec::new(), circular });
        } else if let Some(r) = out.last_mut() {
            r.seq.extend(line.bytes().filter(|b| b.is_ascii_alphabetic()).map(|b| b.to_ascii_uppercase()));
        }
    }
    out.retain(|r| !r.seq.is_empty());
    out
}

fn code(b: u8) -> u64 { match b { b'A' => 0, b'C' => 1, b'G' => 2, _ => 3 } }
fn pack(s: &[u8]) -> u64 { s.iter().enumerate().fold(0, |a, (i, &b)| a | code(b) << (2 * i)) }
fn unpack(v: u64, n: usize) -> String { (0..n).map(|i| b"ACGT"[((v >> (2 * i)) & 3) as usize] as char).collect() }
/// Number of differing bases between two packed spacers.
fn dist(a: u64, b: u64) -> u32 { let x = a ^ b; ((x | x >> 1) & 0x5555_5555_5555_5555).count_ones() }

struct Blocks { start: usize, width: usize, offsets: Vec<u32>, ids: Vec<u32> }

pub struct Index {
    pub records: Vec<Record>,
    pam: String,
    five: bool,
    l: usize,
    k: usize,
    spacer: Vec<u64>,
    pamv: Vec<u16>,
    /// record index, with the top bit set for the minus strand
    rec: Vec<u32>,
    /// top-strand start of the protospacer
    pos: Vec<u32>,
    blocks: Vec<Blocks>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenomeHit {
    pub record: String,
    pub strand: i8,
    /// The aligned genome bases on the top strand (`from > to` when they wrap the origin of a circular record).
    pub range: Range,
    pub pam: String,
    /// The genome bases aligned to the guide, written like the guide (5' to 3'); gaps are '-'.
    pub site_row: String,
    pub guide_row: String,
    /// Mismatch positions, 1-based along the guide row (gaps count as positions).
    pub mismatches: Vec<usize>,
    pub dna_bulges: usize,
    pub rna_bulges: usize,
    /// MIT and CFD scores, only for ungapped hits of 20-base spacers with a 3' PAM.
    pub mit: Option<f64>,
    pub cfd: Option<f64>,
}

impl Index {
    /// Builds the index. `max_mm` (0 to 5) is the most mismatches a later search can ask for. `spacer_len` is 8 to 32.
    pub fn build(records: Vec<Record>, pam: &str, pam_five_prime: bool, spacer_len: usize, max_mm: usize) -> Result<Index, String> {
        if !(8..=32).contains(&spacer_len) { return Err("The spacer must be 8 to 32 bases.".into()) }
        if max_mm > 5 { return Err("At most 5 mismatches can be searched.".into()) }
        if pam.is_empty() || pam.len() > 8 || !pam.bytes().all(|b| mask(b) != 0) { return Err("The PAM is one to eight IUPAC letters.".into()) }
        let pam = pam.to_uppercase();
        let mut ix = Index { records: Vec::new(), pam: pam.clone(), five: pam_five_prime, l: spacer_len, k: max_mm, spacer: vec![], pamv: vec![], rec: vec![], pos: vec![], blocks: vec![] };
        for (ri, r) in records.iter().enumerate() {
            if r.seq.len() >= u32::MAX as usize / 2 { return Err(format!("{} is too long for this index.", r.name)) }
            let (sp, pv, rc, ps) = (&mut ix.spacer, &mut ix.pamv, &mut ix.rec, &mut ix.pos);
            for_each_site(&r.seq, r.circular, &pam, pam_five_prime, spacer_len, |s| {
                sp.push(pack(&s.spacer));
                pv.push(pack(&s.pam) as u16);
                rc.push(ri as u32 | if s.strand < 0 { 1 << 31 } else { 0 });
                ps.push(s.proto_start as u32);
            });
        }
        ix.records = records;
        // blocks: max_mm + 1 of them (at least 1), as equal as possible
        let nb = max_mm + 1;
        let (base, extra) = (spacer_len / nb, spacer_len % nb);
        let mut start = 0;
        for b in 0..nb {
            let width = base + usize::from(b < extra);
            if width > 12 { return Err("Too few mismatches for this spacer length: raise the mismatch limit to at least 1 (blocks over 12 bases are not indexed).".into()) }
            let size = 1usize << (2 * width);
            let key = |v: u64| ((v >> (2 * start)) & (size as u64 - 1)) as usize;
            let mut offsets = vec![0u32; size + 1];
            for &v in &ix.spacer { offsets[key(v) + 1] += 1 }
            for i in 0..size { offsets[i + 1] += offsets[i] }
            let mut ids = vec![0u32; ix.spacer.len()];
            let mut cur = offsets.clone();
            for (i, &v) in ix.spacer.iter().enumerate() { let k = key(v); ids[cur[k] as usize] = i as u32; cur[k] += 1 }
            ix.blocks.push(Blocks { start, width, offsets, ids });
            start += width;
        }
        Ok(ix)
    }

    pub fn site_count(&self) -> usize { self.spacer.len() }
    /// Bytes held by the index tables (not the sequences).
    pub fn index_bytes(&self) -> usize {
        self.spacer.len() * (8 + 2 + 4 + 4) + self.blocks.iter().map(|b| b.offsets.len() * 4 + b.ids.len() * 4).sum::<usize>()
    }

    fn pam_text(&self, i: usize) -> String { unpack(self.pamv[i] as u64, self.pam.len()) }
    fn strand(&self, i: usize) -> i8 { if self.rec[i] >> 31 == 1 { -1 } else { 1 } }
    fn record(&self, i: usize) -> &Record { &self.records[(self.rec[i] & 0x7fff_ffff) as usize] }

    /// Ungapped hits: every indexed site within `max_mm` mismatches of `guide`, nearest first. The guide's own site (0 mismatches)
    /// is included; callers skip it when they know where it is.
    pub fn search(&self, guide: &str, max_mm: usize) -> Result<Vec<GenomeHit>, String> {
        let g = guide.to_uppercase();
        if g.len() != self.l || !g.bytes().all(|b| base_bits(b) != 0) { return Err(format!("The guide must be {} bases of A, C, G, T.", self.l)) }
        if max_mm > self.k { return Err(format!("The index was built for at most {} mismatches.", self.k)) }
        let gp = pack(g.as_bytes());
        let mut found: Vec<u32> = Vec::new();
        for (bi, b) in self.blocks.iter().enumerate() {
            let size = 1u64 << (2 * b.width);
            let key = ((gp >> (2 * b.start)) & (size - 1)) as usize;
            'cand: for &id in &b.ids[b.offsets[key] as usize..b.offsets[key + 1] as usize] {
                let v = self.spacer[id as usize];
                // count each site once: only through the first block it shares exactly with the guide
                for e in &self.blocks[..bi] {
                    let esz = 1u64 << (2 * e.width);
                    if (v >> (2 * e.start)) & (esz - 1) == (gp >> (2 * e.start)) & (esz - 1) { continue 'cand }
                }
                if dist(gp, v) as usize <= max_mm { found.push(id) }
            }
        }
        let mut hits: Vec<GenomeHit> = found.into_iter().map(|id| self.ungapped_hit(id as usize, &g)).collect();
        hits.sort_by(|a, b| (a.mismatches.len(), &a.record, a.range.from).cmp(&(b.mismatches.len(), &b.record, b.range.from)));
        Ok(hits)
    }

    fn ungapped_hit(&self, i: usize, g: &str) -> GenomeHit {
        let site = unpack(self.spacer[i], self.l);
        let pam = self.pam_text(i);
        let r = self.record(i);
        let n = r.seq.len();
        let ps = self.pos[i] as usize;
        let mm: Vec<usize> = g.bytes().zip(site.bytes()).enumerate().filter(|(_, (a, b))| a != b).map(|(k, _)| k + 1).collect();
        let scored = self.l == 20 && !self.five;
        GenomeHit {
            record: r.name.clone(), strand: self.strand(i),
            range: Range { from: ps as i64, to: ((ps + self.l) % n) as i64 },
            mit: if scored && pam.len() >= 3 && &pam[1..3] == "GG" { Some(mit_hit_score(g, &site)) } else { None },
            cfd: if scored { cfd_score(g, &site, &pam) } else { None },
            pam, guide_row: g.to_string(), site_row: site, mismatches: mm, dna_bulges: 0, rna_bulges: 0,
        }
    }

    /// Hits that need a bulge: an alignment of the guide to the bases beside a PAM site that costs less (mismatches plus bulges)
    /// than any ungapped alignment there. Linear in the number of sites. `max_mm` counts mismatches only.
    pub fn search_bulges(&self, guide: &str, max_mm: usize, max_dna: usize, max_rna: usize) -> Result<Vec<GenomeHit>, String> {
        let g = guide.to_uppercase();
        if g.len() != self.l || !g.bytes().all(|b| base_bits(b) != 0) { return Err(format!("The guide must be {} bases of A, C, G, T.", self.l)) }
        if max_dna > 2 || max_rna > 2 { return Err("At most 2 bulges of each kind.".into()) }
        let gb = g.as_bytes();
        // proximal-first: the base next to the PAM comes first
        let gprox: Vec<u8> = if self.five { gb.to_vec() } else { gb.iter().rev().copied().collect() };
        let mut out = Vec::new();
        let l = self.l;
        let mut w = vec![b'N'; l + max_dna];
        for i in 0..self.spacer.len() {
            let strand = self.strand(i);
            let r = self.record(i);
            let n = r.seq.len() as i64;
            let ps = self.pos[i] as i64;
            // top-strand coordinate of the protospacer base next to the PAM, and the direction away from the PAM
            let (b0, dir) = match (strand, self.five) { (1, false) => (ps + l as i64 - 1, -1i64), (-1, false) => (ps, 1), (1, true) => (ps, 1), _ => (ps + l as i64 - 1, -1) };
            for (k, slot) in w.iter_mut().enumerate() {
                let t = b0 + dir * k as i64;
                let t = if r.circular { t.rem_euclid(n) } else if (0..n).contains(&t) { t } else { -1 };
                *slot = if t < 0 { b'N' } else if strand == 1 { r.seq[t as usize] } else { comp(r.seq[t as usize]) };
            }
            let Some(a) = align(&gprox, &w, max_mm, max_rna, max_dna) else { continue };
            if a.r + a.d == 0 { continue }
            let pamt = self.pam_text(i);
            // genome span: j bases from b0 in direction dir
            let (lo, hi) = if dir < 0 { (b0 - a.j as i64 + 1, b0 + 1) } else { (b0, b0 + a.j as i64) };
            let (lo, hi) = (lo.rem_euclid(n), hi.rem_euclid(n));
            // rows back to guide orientation (5' to 3')
            let (mut grow, mut wrow) = (a.g_row.clone(), a.w_row.clone());
            if !self.five { grow.reverse(); wrow.reverse() }
            let mm: Vec<usize> = grow.iter().zip(&wrow).enumerate().filter(|(_, (x, y))| **x != b'-' && **y != b'-' && x != y).map(|(k, _)| k + 1).collect();
            out.push(GenomeHit {
                record: r.name.clone(), strand, range: Range { from: lo, to: hi }, pam: pamt,
                site_row: String::from_utf8(wrow).unwrap(), guide_row: String::from_utf8(grow).unwrap(),
                mismatches: mm, dna_bulges: a.d, rna_bulges: a.r, mit: None, cfd: None,
            });
        }
        out.sort_by(|a, b| (a.mismatches.len() + a.dna_bulges + a.rna_bulges, &a.record, a.range.from).cmp(&(b.mismatches.len() + b.dna_bulges + b.rna_bulges, &b.record, b.range.from)));
        Ok(out)
    }
}

pub struct Alignment { pub mm: usize, pub r: usize, pub d: usize, pub j: usize, pub g_row: Vec<u8>, pub w_row: Vec<u8> }

/// Aligns the guide `g` to the genome bases `w`, both read away from the PAM, using every guide base. Moves: pair two bases (a
/// mismatch when they differ, and `N` or any non-ACGT genome base is a mismatch), skip a guide base (an RNA bulge: the guide has an
/// extra base), skip a genome base (a DNA bulge: the DNA has an extra base). Returns the cheapest alignment by mismatches plus
/// bulges, fewer bulges on a tie, within the limits; `None` when there is none.
pub fn align(g: &[u8], w: &[u8], max_mm: usize, max_r: usize, max_d: usize) -> Option<Alignment> {
    let (l, wl) = (g.len(), w.len().min(g.len() + max_d));
    const INF: u16 = u16::MAX;
    let rs = max_r + 1;
    let idx = |i: usize, j: usize, r: usize| (i * (wl + 1) + j) * rs + r;
    let mut dp = vec![INF; (l + 1) * (wl + 1) * rs];
    dp[idx(0, 0, 0)] = 0;
    for i in 0..=l {
        for j in 0..=wl {
            for r in 0..rs {
                let cur = dp[idx(i, j, r)];
                if cur == INF { continue }
                // genome-only move: d = j - i + r grows, keep it within the limit
                if j < wl && (j + 1 + r).saturating_sub(i) <= max_d && j + 1 + r >= i { let c = &mut dp[idx(i, j + 1, r)]; *c = (*c).min(cur) }
                if i < l {
                    if j < wl { let m = cur + u16::from(g[i] != w[j] || base_bits(w[j]) == 0); let c = &mut dp[idx(i + 1, j + 1, r)]; *c = (*c).min(m) }
                    if r < max_r { let c = &mut dp[idx(i + 1, j, r + 1)]; *c = (*c).min(cur) }
                }
            }
        }
    }
    // best end state: i = l, any j, r with d = j - l + r in range
    let mut best: Option<(usize, usize, usize, usize, u16)> = None; // (cost, bulges, j, r, mm)
    for j in 0..=wl {
        for r in 0..rs {
            let mm = dp[idx(l, j, r)];
            if mm == INF || mm as usize > max_mm || j + r < l { continue }
            let d = j + r - l;
            if d > max_d { continue }
            let key = (mm as usize + r + d, r + d, j, r, mm);
            if best.is_none_or(|b| (key.0, key.1, key.2) < (b.0, b.1, b.2)) { best = Some(key) }
        }
    }
    let (_, _, j_end, r_end, mm_end) = best?;
    // trace back
    let (mut i, mut j, mut r) = (l, j_end, r_end);
    let (mut grow, mut wrow) = (Vec::new(), Vec::new());
    while i > 0 || j > 0 {
        let cur = dp[idx(i, j, r)];
        if i > 0 && j > 0 {
            let prev = dp[idx(i - 1, j - 1, r)];
            let m = u16::from(g[i - 1] != w[j - 1] || base_bits(w[j - 1]) == 0);
            if prev != INF && prev + m == cur { grow.push(g[i - 1]); wrow.push(w[j - 1]); i -= 1; j -= 1; continue }
        }
        if i > 0 && r > 0 && dp[idx(i - 1, j, r - 1)] == cur { grow.push(g[i - 1]); wrow.push(b'-'); i -= 1; r -= 1; continue }
        if j > 0 && dp[idx(i, j - 1, r)] == cur { grow.push(b'-'); wrow.push(w[j - 1]); j -= 1; continue }
        return None;
    }
    grow.reverse(); wrow.reverse();
    Some(Alignment { mm: mm_end as usize, r: r_end, d: j_end + r_end - l, j: j_end, g_row: grow, w_row: wrow })
}
