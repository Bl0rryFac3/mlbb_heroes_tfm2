//! Simulation rules. Times in host ticks. Frame zero is the committed cast.
pub(super) const GUARD: usize = 48;
pub(super) const LENGTH: usize = 150;
pub(super) const STRIDE: usize = 15;
pub(super) type Pos = (u64, u64);
pub(super) type Axis = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Basic,
    Slash,
    Fan,
    Body(bool),
    Counter,
    Field,
}
pub(super) fn damage(kind: Hit, level: usize, ad: usize, creep: bool) -> usize {
    let l = level.saturating_sub(1);
    match kind {
        Hit::Basic => ad,
        Hit::Slash => ad * if creep { 70 } else { 155 } / 100,
        Hit::Fan => 60 + 4 * l + 50 * ad / 100,
        Hit::Body(both) => ((40 + 3 * l) * 100 + ad * 45) * if both { 2 } else { 1 } / 100,
        Hit::Counter => 80 + 6 * l + 70 * ad / 100,
        Hit::Field => 18 + 2 * l + ad.saturating_sub(90 + 6 * l) / 5,
    }
}
#[derive(Default, Clone, Debug)]
pub(super) struct Guard {
    pub start: usize,
    pub blocked: bool,
    pub control: bool,
    pub shield: usize,
    pub hp: usize,
}
impl Guard {
    pub fn active(&self, t: usize) -> bool {
        (self.start..self.start + GUARD).contains(&t)
    }
    pub fn observe(&mut self, t: usize, hit: bool, cc: bool) {
        if self.active(t) {
            self.blocked |= hit;
            self.control |= cc
        }
    }
}

#[derive(Default, Clone, Debug)]
pub(super) struct Intent {
    pub n: usize,
    pub held: usize,
    pub hold: bool,
    pub last: usize,
    pub spent: usize,
}
impl Intent {
    pub fn credit(&mut self, t: usize) {
        self.n = (self.n + 34).min(100);
        self.last = t;
    }
    pub fn parry(&mut self, t: usize) {
        self.n = 100;
        self.last = t;
    }
    pub fn step(&mut self, t: usize, travel: bool, blocked: bool) {
        if blocked {
            self.hold = false;
            self.held = 0;
            self.last = t;
            return;
        }
        if travel && t >= self.spent {
            self.hold = true;
            self.held += 1;
            self.n = (self.n + 2 + usize::from(self.held % 12 == 0)).min(100);
            self.last = t;
        } else if t > self.last + 60 && self.n > 0 {
            self.n -= 1;
            if self.n == 0 {
                self.hold = false;
                self.held = 0;
            }
        }
    }
    pub fn release(&mut self, t: usize) -> bool {
        if self.n < 100 || t < self.spent || !self.hold {
            return false;
        }
        *self = Self {
            spent: t + 14,
            ..Self::default()
        };
        true
    }
    pub fn meter(&self) -> usize {
        if self.n == 100 {
            6
        } else {
            (self.n * 5).div_ceil(100)
        }
    }
}
pub(super) fn delta(a: Pos, b: Pos) -> Axis {
    (b.0 as f64 - a.0 as f64, b.1 as f64 - a.1 as f64)
}
pub(super) fn gap(a: Pos, b: Pos) -> f64 {
    let (x, y) = delta(a, b);
    x.hypot(y)
}
pub(super) fn dir(a: Pos, b: Pos) -> Option<Axis> {
    let (x, y) = delta(a, b);
    let r = x.hypot(y);
    (r > 0.).then(|| (x / r, y / r))
}
pub(super) fn ray(p: Pos, d: Axis, len: f64) -> Pos {
    (
        (p.0 as f64 + d.0 * len).round().clamp(0., 960000.) as u64,
        (p.1 as f64 + d.1 * len).round().clamp(0., 960000.) as u64,
    )
}
pub(super) fn along(a: Pos, b: Pos, q: Pos) -> f64 {
    let (d, e) = delta(a, b);
    let (x, y) = delta(a, q);
    let u = ((x * d + y * e) / (d * d + e * e).max(1.)).clamp(0., 1.);
    (x - u * d).hypot(y - u * e)
}
pub(super) fn in_fan(p: Pos, d: Axis, v: Pos, r: f64) -> bool {
    let (x, y) = delta(p, v);
    let front = x * d.0 + y * d.1;
    x.hypot(y) <= 27000. + r && front >= -r && (x * d.1 - y * d.0).abs() <= front.max(0.) * 1.12 + r
}
pub(super) fn bearing(d: Axis) -> usize {
    ((d.1.atan2(d.0) * 8. / std::f64::consts::PI).round() as i32).rem_euclid(16) as usize
}
pub(super) fn pulse(t: usize) -> bool {
    t < LENGTH && t % STRIDE == 0
}
pub(super) fn retreat(hp: usize, max: usize, p: Pos, q: Pos, threat: Pos) -> bool {
    max > 0
        && hp * 100 <= max * 38
        && gap(p, threat) < 90000.
        && gap(q, threat) > gap(p, threat) + 12000.
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_and_last_guard_tick() {
        for (t, ok) in [(69, false), (70, true), (117, true), (118, false)] {
            for (hit, cc) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut g = Guard {
                    start: 70,
                    ..Default::default()
                };
                g.observe(t, hit, cc);
                assert_eq!((g.blocked, g.control), (ok && hit, ok && cc));
            }
        }
    }
    #[test]
    fn parry_persists_through_later_damage() {
        let mut g = Guard::default();
        g.observe(4, false, true);
        g.observe(18, true, false);
        assert!(g.control && g.blocked);
    }
    #[test]
    fn charging() {
        let mut m = Intent::default();
        for i in 0..47 {
            m.step(i, true, false);
        }
        assert!(m.n < 100);
        m.step(47, true, false);
        assert!(m.release(48));
        assert!(!m.release(49));
        assert_eq!(m.meter(), 0)
    }
    #[test]
    fn three_hits_and_fresh_hold() {
        let mut m = Intent::default();
        for t in 1..=3 {
            m.credit(t)
        }
        assert_eq!(100, m.n);
        m.step(4, true, true);
        assert!(!m.release(4));
        m.step(5, true, false);
        assert!(m.release(6));
    }
    #[test]
    fn partial_hold_and_decay() {
        let mut m = Intent::default();
        m.step(1, true, false);
        m.step(2, false, true);
        assert_eq!(m.n, 2);
        m.parry(3);
        m.step(5, true, false);
        m.step(66, false, false);
        assert_eq!(m.n, 99);
        m.step(67, false, true);
        assert_eq!(m.n, 99);
        assert!(!m.hold)
    }
    #[test]
    fn charge_has_separate_ready_light() {
        let mut v = Intent::default();
        for n in 0..100 {
            v.n = n;
            assert!(v.meter() < 6);
        }
        v.n = 100;
        assert_eq!(v.meter(), 6)
    }
    #[test]
    fn charge_consumed_on_whiff() {
        let mut v = Intent::default();
        v.parry(2);
        v.step(3, true, false);
        assert!(v.release(4));
        assert_eq!(v.n, 0)
    }
    #[test]
    fn paired_victim_only() {
        assert_eq!(
            [Hit::Fan, Hit::Body(true), Hit::Body(false)].map(|h| damage(h, 5, 114, false)),
            [133, 206, 103]
        );
    }
    #[test]
    fn two_sided_sweep() {
        let a = (80000, 80000);
        for i in 0..16 {
            let x = i as f64 * std::f64::consts::PI / 8.;
            let d = (x.cos(), x.sin());
            let b = ray(a, d, 32000.);
            assert_eq!(bearing(dir(a, b).unwrap()), i);
            assert!(along(a, b, ray(a, d, 19000.)) < 2.);
            assert!(in_fan(a, d, ray(a, d, 18000.), 0.));
            assert!(!in_fan(a, d, ray(a, d, -18000.), 0.));
        }
    }
    #[test]
    fn sweep_end_caps() {
        assert_eq!(along((500, 600), (500, 600), (503, 604)), 5.);
        assert_eq!(along((0, 0), (100, 0), (130, 40)), 50.)
    }
    #[test]
    fn nonhero_penalty() {
        assert_eq!(damage(Hit::Slash, 1, 90, false), 139);
        assert_eq!(damage(Hit::Slash, 1, 90, true), 63);
    }
    #[test]
    fn pulse_clock() {
        assert_eq!(
            (0..180).filter(|x| pulse(*x)).collect::<Vec<_>>(),
            (0..150).step_by(15).collect::<Vec<_>>()
        )
    }
    #[test]
    fn field_scaling() {
        assert_eq!(damage(Hit::Field, 5, 114, false), 26);
        assert_eq!(damage(Hit::Field, 5, 164, false), 36);
        assert_eq!(damage(Hit::Field, 12, 135, false), 40);
    }
    #[test]
    fn exit_improves_distance() {
        let a = (80000, 80000);
        let v = (100000, 80000);
        assert!(retreat(28, 90, a, (48000, 80000), v));
        assert!(!retreat(28, 90, a, (112000, 80000), v));
        assert!(!retreat(80, 90, a, (48000, 80000), v))
    }
}

pub(super) const TRAVEL: usize = 8;
pub(super) fn can_chain(now: usize, start: usize) -> bool {
    now.saturating_sub(start) >= TRAVEL
}
#[test]
fn benedetta_native_followup_can_cancel_tail() {
    for n in 0..8 {
        assert!(!can_chain(90 + n, 90));
    }
    for n in [8, 10, 12, 13, 14] {
        assert!(can_chain(90 + n, 90));
    }
}
