//! The bench swipe of `main:app/js/app.js`: a two-finger sideways swipe (or a sideways mouse wheel) over the sidebar moves between benches.
//!
//! * A trackpad gesture is the run of wheel events up to a short pause. The bench it started on is fixed for the whole gesture; the lists
//!   follow the fingers side by side and the sidebar colour fades between the two benches. On release, past a third of the way the new
//!   bench is chosen at once and slides the rest of the way in; short of that the list springs back.
//! * Past the last (or before the first) bench nothing happens at all: no card, no resistance. A bench is added from the sidebar `+`,
//!   the menu or the command box, never by swiping.
//! * A mouse wheel drags nothing: one notch, one bench.
//! * The tail of a trackpad flick (momentum) is told from a new swipe by [`Swipe::lock`], so one flick cannot do both.
//!
//! This file is the state machine (no egui types, so it is tested with plain numbers); the sidebar draws what [`Swipe::view`] says.

const SETTLE_S: f64 = 0.3;

/// A line in the swipe log (`CLONEBIO_SWIPE_LOG=<file>`): every wheel event the window gets and what the gesture made of it.
/// Nothing is written, and nothing is formatted, unless that variable is set.
pub fn logging() -> bool { log_path().is_some() }
fn log_path() -> Option<&'static std::ffi::OsString> {
    static P: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    P.get_or_init(|| std::env::var_os("CLONEBIO_SWIPE_LOG")).as_ref()
}
pub fn log(line: impl FnOnce() -> String) {
    let Some(path) = log_path() else { return };
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) { let _ = writeln!(f, "{}", line()); }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase { Idle, Drag, Settle }
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ending { Commit, Spring, Reset }

/// What a frame should do to the app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome { None, /// go to the bench at this index
    Switch(usize) }

/// What to draw: where each list is, as a horizontal offset in px, and how far the colours have faded.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// `(bench index, x offset)`: the list of each bench that is on screen.
    pub lists: Vec<(usize, f32)>,
    /// 0 to 1 from the first bench's colour to the second's (the two are `lists[0]` and `lists[1]`).
    pub fade: f32,
}
#[derive(Default)]
pub struct Swipe {
    phase: Option<Phase>,
    i0: usize, px: f32,
    last: f64, deadline: f64, lock: bool, prev_abs: f32, prev_sign: f32,
    settle_t0: f64, settle_px0: f32, settle_side: f32, ending: Option<Ending>,
    mouse_at: f64, mouse_spent: bool,
}

fn sign(x: f32) -> f32 { if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 } }
/// `cubic-bezier(.2,.8,.2,1)`, close enough by a smooth ease-out.
fn ease(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); 1.0 - (1.0 - t).powi(4) }

impl Swipe {
    fn phase(&self) -> Phase { self.phase.unwrap_or(Phase::Idle) }
    pub fn busy(&self) -> bool { self.phase() != Phase::Idle }

    /// A sideways wheel event. `dx` is the DOM `deltaX` (positive: towards the next bench). `i` is the active bench, `n` how many there are,
    /// `w` the width of the list. `mouse`: a notched wheel (or shift + wheel) rather than a trackpad.
    pub fn wheel(&mut self, now: f64, dx: f32, mouse: bool, i: usize, n: usize, w: f32) -> Outcome {
        if logging() { let (p, px, lock) = (self.phase(), self.px, self.lock); log(|| format!("  wheel dx={dx:.1} mouse={mouse} i={i}/{n} phase={p:?} px={px:.0} lock={lock}")); }
        if dx == 0.0 || n == 0 { return Outcome::None }
        if mouse { return self.mouse(now, dx, i, n); }
        // Nothing further that way (past the last bench, before the first): nothing happens, and the gesture is not even begun.
        let can = |from: usize, d: f32| if d > 0.0 { from + 1 < n } else { from > 0 };
        if self.phase() != Phase::Drag && !can(i, dx) { return Outcome::None }
        let abs = dx.abs();
        let (gap, flipped) = (now - self.last, sign(dx) != self.prev_sign);
        self.prev_abs = abs; self.prev_sign = sign(dx);
        if self.lock {
            if gap >= 0.11 || (flipped && abs >= 4.0) { self.lock = false; } else { self.last = now; return Outcome::None }
        }
        if self.phase() == Phase::Settle { self.phase = Some(Phase::Idle); self.last = 0.0; }
        if self.phase() == Phase::Idle {
            if !can(i, dx) { return Outcome::None }
            self.phase = Some(Phase::Drag);
            self.i0 = i; self.px = 0.0;
        }
        self.last = now;
        // the list can only follow the fingers towards a bench that exists
        let (lo, hi) = (if self.i0 > 0 { -w } else { 0.0 }, if self.i0 + 1 < n { w } else { 0.0 });
        self.px = (self.px + dx).clamp(lo, hi);
        if logging() { let px = self.px; log(|| format!("    -> px={px:.0}")); }
        let past = self.i0 as isize + sign(self.px) as isize >= 0 && ((self.i0 as isize + sign(self.px) as isize) as usize) < n && self.px.abs() >= w * 0.33;
        self.deadline = now + if abs <= 4.0 { 0.07 } else { 0.15 };
        if past { return self.release(now, w, n); }
        Outcome::None
    }

    fn mouse(&mut self, now: f64, dx: f32, i: usize, n: usize) -> Outcome {
        let step = sign(dx) * 120.0;
        if now - self.mouse_at > 0.4 { self.mouse_spent = false; }
        self.mouse_at = now;
        if self.mouse_spent || self.phase() == Phase::Settle { return Outcome::None }
        let k = i as isize + sign(step) as isize;
        if k >= 0 && (k as usize) < n { self.mouse_spent = true; return Outcome::Switch(k as usize) }
        Outcome::None
    }

    /// The gesture is over (no event for a moment, or far enough already).
    fn release(&mut self, now: f64, w: f32, n: usize) -> Outcome {
        self.lock = true;
        let px = self.px;
        self.settle_t0 = now; self.settle_px0 = px; self.settle_side = sign(px);
        self.phase = Some(Phase::Settle);
        let k = self.i0 as isize + sign(px) as isize;
        let nb = if k >= 0 && (k as usize) < n { Some(k as usize) } else { None };
        self.px = 0.0;
        if nb.is_some() && px.abs() >= w * 0.33 { self.ending = Some(Ending::Commit); return Outcome::Switch(nb.unwrap()) }
        if px.abs() > 0.0 { self.ending = Some(Ending::Spring); } else { self.ending = Some(Ending::Reset); self.phase = Some(Phase::Idle); }
        Outcome::None
    }

    /// Once a frame: ends a gesture that has gone quiet, and a settle that has run its course.
    pub fn tick(&mut self, now: f64, w: f32, n: usize) -> Outcome {
        match self.phase() {
            Phase::Drag if now >= self.deadline => self.release(now, w, n),
            Phase::Settle if now - self.settle_t0 >= if self.ending == Some(Ending::Reset) { 0.32 } else { SETTLE_S } => { self.phase = Some(Phase::Idle); self.ending = None; Outcome::None }
            _ => Outcome::None,
        }
    }

    /// What to draw now. `active` is the active bench's index (after any switch this frame was made), `n` the number of benches.
    pub fn view(&self, now: f64, active: usize, n: usize, w: f32) -> View {
        let rest = View { lists: vec![(active, 0.0)], fade: 0.0 };
        match self.phase() {
            Phase::Idle => rest,
            Phase::Drag => self.drag(self.px, active, n, w),
            Phase::Settle => {
                let t = ((now - self.settle_t0) / SETTLE_S) as f32;
                let e = ease(t);
                match self.ending {
                    Some(Ending::Commit) => {
                        // `active` is already the new bench; the old one slides out the other way
                        let side = self.settle_side;
                        let old = (active as isize - side as isize).clamp(0, n as isize - 1) as usize;
                        let (x_new, x_old) = (lerp(side * w - self.settle_px0, 0.0, e), lerp(-self.settle_px0, -side * w, e));
                        View { lists: vec![(old, x_old), (active, x_new)], fade: e }
                    }
                    Some(Ending::Spring) => self.drag(self.settle_px0 * (1.0 - e), active, n, w),
                    _ => rest,
                }
            }
        }
    }
    fn drag(&self, px: f32, active: usize, n: usize, w: f32) -> View {
        let side = sign(px);
        let k = active as isize + side as isize;
        if side == 0.0 { return View { lists: vec![(active, 0.0)], fade: 0.0 } }
        if k < 0 || k as usize >= n { return View { lists: vec![(active, 0.0)], fade: 0.0 } }
        View { lists: vec![(active, -px), (k as usize, side * w - px)], fade: (px.abs() / w).min(1.0) }
    }
    /// Cancel everything (a bench was made or removed some other way).
    pub fn reset(&mut self) { *self = Swipe::default(); }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

#[cfg(test)]
mod tests {
    use super::*;
    const W: f32 = 200.0;

    /// A flick of events, `ms` apart, all `dx` wide.
    fn flick(s: &mut Swipe, t0: f64, dx: f32, count: usize, i: usize, n: usize) -> (f64, Vec<Outcome>) {
        let mut t = t0; let mut outs = vec![];
        for _ in 0..count { outs.push(s.wheel(t, dx, false, i, n, W)); t += 0.016; }
        (t, outs)
    }
    #[test]
    fn short_swipe_springs_back() {
        let mut s = Swipe::default();
        let (t, outs) = flick(&mut s, 1.0, 5.0, 4, 0, 3);
        assert!(outs.iter().all(|o| *o == Outcome::None));
        let v = s.view(t, 0, 3, W);
        assert_eq!(v.lists.len(), 2, "the next bench peeks in");
        assert_eq!(v.lists[0].1, -20.0);
        assert_eq!(v.lists[1], (1, W - 20.0));
        assert_eq!(s.tick(t + 0.3, W, 3), Outcome::None);          // released: springs back, nothing switched
        let v = s.view(t + 0.3 + 0.35, 0, 3, W);
        assert_eq!(v.lists, vec![(0, 0.0)]);
    }
    #[test]
    fn a_third_of_the_way_switches_at_once_and_slides() {
        let mut s = Swipe::default();
        let (_, outs) = flick(&mut s, 1.0, 20.0, 5, 0, 3);          // 100 px of 200
        assert_eq!(outs.iter().filter(|o| **o == Outcome::Switch(1)).count(), 1, "{outs:?}");
        let v = s.view(1.0 + 0.08 + 0.15, 1, 3, W);                  // active is now bench 1; bench 0 slides out
        assert_eq!(v.lists.len(), 2);
        assert_eq!(v.lists[0].0, 0);
        assert!(v.lists[1].1.abs() < W, "the new list is on its way in");
    }
    #[test]
    fn swiping_left_goes_back_and_the_tail_of_a_flick_does_nothing() {
        let mut s = Swipe::default();
        let (t, outs) = flick(&mut s, 1.0, -30.0, 4, 1, 3);
        assert_eq!(outs.iter().filter(|o| **o == Outcome::Switch(0)).count(), 1, "{outs:?}");
        // momentum: small fading events right after, no pause: ignored
        let (_, tail) = flick(&mut s, t, -3.0, 6, 0, 3);
        assert!(tail.iter().all(|o| *o == Outcome::None));
        assert!(!s.view(t + 0.2, 0, 3, W).lists.iter().any(|l| l.0 == 1 && l.1 == 0.0));
    }
    #[test]
    fn swiping_past_the_last_bench_does_nothing_at_all() {
        let mut s = Swipe::default();
        let (t, outs) = flick(&mut s, 1.0, 25.0, 80, 2, 3);          // 2000 px past the end, in one go
        assert!(outs.iter().all(|o| *o == Outcome::None), "{outs:?}");
        assert!(!s.busy(), "the gesture is not even begun");
        assert_eq!(s.tick(t + 0.3, W, 3), Outcome::None);
        assert_eq!(s.view(t + 0.3, 2, 3, W), View { lists: vec![(2, 0.0)], fade: 0.0 });
        // and a second swipe, after a pause, is just as dead
        let (t2, outs) = flick(&mut s, t + 0.8, 25.0, 80, 2, 3);
        assert!(outs.iter().all(|o| *o == Outcome::None));
        assert_eq!(s.view(t2, 2, 3, W).lists, vec![(2, 0.0)]);
    }
    #[test]
    fn a_swipe_that_reverses_cannot_drag_past_either_end() {
        let mut s = Swipe::default();
        flick(&mut s, 1.0, 5.0, 2, 0, 3);                            // peeks at bench 1
        let (t, _) = flick(&mut s, 1.04, -9.0, 4, 0, 3);             // and back past bench 0
        let v = s.view(t, 0, 3, W);
        assert_eq!(v.lists, vec![(0, 0.0)], "nothing before the first bench");
    }
    #[test]
    fn nothing_before_the_first_bench_either() {
        let mut s = Swipe::default();
        flick(&mut s, 1.0, -30.0, 3, 0, 3);
        assert_eq!(s.view(1.1, 0, 3, W).lists, vec![(0, 0.0)]);
        assert!(!s.busy());
    }
    #[test]
    fn mouse_wheel_is_one_notch_one_bench() {
        let mut s = Swipe::default();
        assert_eq!(s.wheel(1.0, 3.0, true, 0, 3, W), Outcome::Switch(1));
        assert_eq!(s.wheel(1.05, 3.0, true, 1, 3, W), Outcome::None, "the same burst");
        assert_eq!(s.wheel(1.6, 3.0, true, 1, 3, W), Outcome::Switch(2));
        assert_eq!(s.wheel(2.2, 3.0, true, 2, 3, W), Outcome::None, "a notch past the end does nothing");
        assert_eq!(s.wheel(2.8, 3.0, true, 2, 3, W), Outcome::None, "nor does another");
        assert_eq!(s.wheel(3.4, -3.0, true, 2, 3, W), Outcome::Switch(1), "but going back works");
    }
}
