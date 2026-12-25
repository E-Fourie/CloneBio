//! Identifiers: time-ordered UUIDs (version 7, RFC 9562 section 5.7), as lower-case text. Port of `main:app/js/core/ids.js`.
//!
//! The clock and the random source are given by the caller (this module never reads either), so tests are exact.

/// `now()` gives milliseconds; `random(n)` gives n random bytes.
pub struct Generator<N: FnMut() -> f64, R: FnMut(usize) -> Vec<u8>> {
    now: N,
    random: R,
    last_ms: i64,
    counter: u32,
}

/// Starts a generator (JS `ids.create({ now, random })`).
pub fn create<N: FnMut() -> f64, R: FnMut(usize) -> Vec<u8>>(now: N, random: R) -> Generator<N, R> {
    Generator { now, random, last_ms: -1, counter: 0 }
}

impl<N: FnMut() -> f64, R: FnMut(usize) -> Vec<u8>> Generator<N, R> {
    // 11 random bits: the top bit stays clear, so there is room to count
    fn seed(&mut self) -> u32 {
        let r = (self.random)(2);
        (((r[0] as u32) << 8) | r[1] as u32) & 0x7ff
    }

    /// The next identifier; strictly increasing as text, even if the clock repeats or goes back.
    pub fn next(&mut self) -> String {
        let t = (self.now)().floor() as i64;
        let mut ms = t.max(self.last_ms); // a clock that goes back is held where it was
        if ms > self.last_ms {
            self.last_ms = ms;
            self.counter = self.seed();
        } else {
            self.counter += 1;
            if self.counter > 0xfff {
                self.last_ms += 1;
                ms = self.last_ms;
                self.counter = self.seed();
            }
        }
        let b = (self.random)(8);
        let hi = ms.div_euclid(0x10000);
        let lo = ms.rem_euclid(0x10000);
        let rb: Vec<String> = [0x80 | (b[0] & 0x3f), b[1], b[2], b[3], b[4], b[5], b[6], b[7]].iter().map(|x| format!("{x:02x}")).collect();
        format!("{hi:08x}-{lo:04x}-7{:03x}-{}{}-{}", self.counter, rb[0], rb[1], rb[2..].concat())
    }
}

// 8-4-4-4-12 hex groups; `ver` and `var` say which characters the version and variant digits may be.
fn shape(t: &str, ver: impl Fn(u8) -> bool, var: impl Fn(u8) -> bool, lower_only: bool) -> bool {
    let b = t.as_bytes();
    if b.len() != 36 { return false; }
    for (i, &c) in b.iter().enumerate() {
        let ok = match i {
            8 | 13 | 18 | 23 => c == b'-',
            14 => ver(c),
            19 => var(c),
            _ => c.is_ascii_hexdigit() && !(lower_only && c.is_ascii_uppercase()),
        };
        if !ok { return false; }
    }
    true
}

/// Is this exactly a lower-case version 7 identifier?
pub fn is_valid(t: &str) -> bool {
    shape(t, |c| c == b'7', |c| matches!(c, b'8' | b'9' | b'a' | b'b'), true)
}


/// A hand-edited file may carry any version (1 to 8) and any case: the trimmed text in lower case, or None.
pub fn normalise(t: &str) -> Option<String> {
    let t = crate::numfmt::js_trim(t);
    if shape(t, |c| (b'1'..=b'8').contains(&c), |c| matches!(c.to_ascii_lowercase(), b'8' | b'9' | b'a' | b'b'), false) {
        Some(t.to_ascii_lowercase())
    } else {
        None
    }
}
