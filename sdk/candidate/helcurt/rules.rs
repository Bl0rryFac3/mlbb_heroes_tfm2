//! Clocks are simulation ticks at 60 Hz. All intervals exclude their upper bound.
#[derive(Debug, Default)]
pub(super) struct Night {
    pub end: usize,
    pub approach: bool,
}
impl Night {
    pub fn start(&mut self, t: usize) {
        self.end = t + 180;
        self.approach = true
    }
    pub fn active(&self, t: usize) -> bool {
        t < self.end
    }
    pub fn stop_hide(&mut self) {
        self.approach = false
    }
    pub fn hide(&mut self, t: usize, near: bool, tower: bool) -> bool {
        if near || tower || !self.active(t) {
            self.stop_hide()
        }
        self.approach
    }
}
#[cfg(test)]
mod night_tests {
    use super::*;
    #[test]
    fn two_casts_are_independent_and_stop_at_180() {
        let (mut a, mut b) = (Night::default(), Night::default());
        a.start(5);
        b.start(80);
        assert!(a.hide(184, false, false));
        assert!(!a.hide(185, false, false));
        assert!(b.hide(185, false, false))
    }
    #[test]
    fn approach_breaks_once_but_speed_remains() {
        for cause in 0..3 {
            let mut a = Night::default();
            a.start(12);
            assert!(a.hide(20, false, false));
            if cause == 2 {
                a.stop_hide()
            }
            assert!(!a.hide(26, cause == 0, cause == 1));
            assert!(!a.hide(27, false, false));
            assert!(a.active(27));
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Hunter {
    pub ready: bool,
    started: bool,
    grace: usize,
    away: usize,
    pub burst: usize,
    pub injured_until: usize,
    pub heal_due: usize,
}
impl Hunter {
    pub fn step(&mut self, t: usize, seen: bool) -> bool {
        let mut trigger = false;
        if !self.started {
            self.started = true;
            self.ready = !seen;
            self.heal_due = t + 60;
        }
        if seen {
            self.away = 0;
            if self.ready && self.grace == 0 {
                self.grace = t + 45;
                if t >= self.burst {
                    self.burst = t + 240;
                    trigger = true
                }
            }
        } else {
            self.away += 1
        }
        if self.grace > 0 && t >= self.grace {
            self.ready = false;
            self.grace = 0
        }
        if !seen && self.away >= 30 && !self.ready {
            self.ready = true;
            self.heal_due = t + 60;
        }
        trigger
    }
    pub fn break_heal(&mut self, t: usize) {
        self.injured_until = t + 180;
        self.heal_due = self.injured_until.max(self.heal_due)
    }
    pub fn pulse(&mut self, t: usize) -> bool {
        if self.ready && t >= self.heal_due && t >= self.injured_until {
            self.heal_due = t + 60;
            true
        } else {
            false
        }
    }
    pub fn speed(&self, t: usize, night: bool) -> i32 {
        let extra = (self.burst.saturating_sub(t) * 50).div_ceil(240) as i32;
        extra.max(if night {
            40
        } else if self.ready {
            15
        } else {
            0
        })
    }
}
#[derive(Debug, Default)]
pub(super) struct Mist {
    pub at: (u64, u64),
    pub end: usize,
    next: usize,
}
impl Mist {
    pub fn open(&mut self, t: usize, p: (u64, u64)) -> bool {
        if t < self.next {
            return false;
        }
        self.at = p;
        self.end = t + 120;
        self.next = t + 600;
        true
    }
    pub fn inside(&self, t: usize, p: (u64, u64)) -> bool {
        t < self.end && dist(self.at, p) <= 24000.
    }
}
pub(super) fn dist(a: (u64, u64), b: (u64, u64)) -> f64 {
    (a.0.abs_diff(b.0) as f64).hypot(a.1.abs_diff(b.1) as f64)
}
#[cfg(test)]
mod passive_tests {
    use super::*;
    #[test]
    fn grace_and_detection() {
        let mut h = Hunter::default();
        h.step(0, false);
        assert_eq!(h.speed(0, false), 15);
        assert!(h.step(1, true));
        assert_eq!(h.speed(1, true), 50);
        assert!(h.ready);
        h.step(45, true);
        assert!(h.ready);
        h.step(46, true);
        assert!(!h.ready);
        for t in 47..76 {
            h.step(t, false);
        }
        assert!(!h.ready);
        h.step(76, false);
        assert!(h.ready);
        assert!(!h.step(77, true));
        assert_eq!(h.burst, 241);
        assert_eq!(h.speed(121, false), 25);
        assert_eq!(h.speed(121, true), 40);
        h.step(241, true);
        assert_eq!(h.speed(241, false), 0)
    }
    #[test]
    fn cannot_heal_spam() {
        let mut h = Hunter::default();
        h.step(0, false);
        assert!(!h.pulse(59));
        assert!(h.pulse(60));
        h.break_heal(77);
        assert!(!h.pulse(256));
        assert!(h.pulse(257));
        assert!(!h.pulse(257));
        assert!(h.pulse(317));
        h.step(318, true);
        h.step(363, true);
        assert!(!h.pulse(377))
    }
    #[test]
    fn fog_radius_and_cd() {
        let mut m = Mist::default();
        assert!(m.open(3, (1, 0)));
        assert!(m.inside(122, (24001, 0)));
        assert!(!m.inside(122, (24002, 0)));
        assert!(!m.inside(123, (1, 0)));
        assert!(!m.open(602, (2, 3)));
        assert!(m.open(603, (2, 3)))
    }
}

#[derive(Default, Debug)]
pub(super) struct Ammo {
    pub count: usize,
    elapsed: usize,
}
impl Ammo {
    pub fn add(&mut self) {
        self.count = (self.count + 1).min(5);
        if self.count == 5 {
            self.elapsed = 0
        }
    }
    pub fn step(&mut self, ready: bool) {
        if !ready || self.count == 5 {
            self.elapsed = 0;
            return;
        }
        self.elapsed += 1;
        if self.elapsed == 90 {
            self.elapsed = 0;
            self.add()
        }
    }
    pub fn spend(&mut self) -> usize {
        std::mem::take(&mut self.count)
    }
}
#[test]
fn ammo() {
    let mut a = Ammo::default();
    for i in 1..=450 {
        a.step(true);
        assert_eq!(a.count, i / 90)
    }
    a.add();
    assert_eq!(a.spend(), 5);
    assert_eq!(a.spend(), 0);
    for _ in 0..89 {
        a.step(true)
    }
    a.step(false);
    a.step(true);
    assert_eq!(a.count, 0);
    a.add();
    assert_eq!(a.count, 1)
}

pub(super) type Point = (u64, u64);
pub(super) type Dir = (f64, f64);
pub(super) fn dir(a: Point, b: Point) -> Dir {
    let x = b.0 as f64 - a.0 as f64;
    let y = b.1 as f64 - a.1 as f64;
    let l = x.hypot(y);
    if l < 0.01 {
        (1., 0.)
    } else {
        (x / l, y / l)
    }
}
pub(super) fn ray(a: Point, d: Dir, n: f64) -> Point {
    (
        (a.0 as f64 + d.0 * n).round() as u64,
        (a.1 as f64 + d.1 * n).round() as u64,
    )
}
pub(super) fn landing(a: Point, b: Point, legal: impl Fn(Point) -> bool) -> Option<Point> {
    let d = dir(a, b);
    let len = dist(a, b).min(52000.);
    for j in 0..=7 {
        let l = len - 2000. * j as f64;
        if l < 1000. {
            break;
        }
        let pos = ray(a, d, l);
        if dist(a, pos) <= 52001. && legal(pos) {
            return Some(pos);
        }
    }
    None
}
pub(super) fn blink(level: usize, ad: usize) -> usize {
    60 + 5 * level.saturating_sub(1) + ad * 7 / 10
}
#[test]
fn wall_blink() {
    for side in [48000, 152000] {
        let l = landing((100000, 100000), (side, 100000), |p| {
            p.0.abs_diff(100000) > 40000
        });
        assert_eq!(l.unwrap().0, side);
    }
    assert_eq!(
        landing((1000, 0), (90000, 0), |p| p.0 <= 49000),
        Some((49000, 0))
    );
    assert_eq!(landing((0, 0), (80000, 0), |_| false), None);
    assert_eq!(blink(5, 118), 162)
}

pub(super) fn sting(level: usize, ad: usize, monster: bool) -> usize {
    let n = level.saturating_sub(1);
    let raw = 64 + 6 * n + ad.saturating_sub(94 + 6 * n) / 2;
    if monster {
        raw * 7 / 10
    } else {
        raw
    }
}
pub(super) fn contact(a: Point, b: Point, p: Point, r: f64) -> bool {
    let d = dir(a, b);
    let along = (p.0 as f64 - a.0 as f64) * d.0 + (p.1 as f64 - a.1 as f64) * d.1;
    dist(p, ray(a, d, along.clamp(0., dist(a, b)))) <= r
}
pub(super) fn heading(d: Dir) -> i32 {
    ((d.1.atan2(d.0) * 16. / std::f64::consts::PI).round() as i32).rem_euclid(32)
}
pub(super) fn approach(
    current: usize,
    max: usize,
    threat: bool,
    count: usize,
    poke: usize,
    hp: usize,
    at_melee: bool,
    can_attack: bool,
) -> (bool, bool) {
    let retreat = current * 100 < max * 30 && threat;
    (
        retreat,
        !retreat
            && count > 0
            && (count == 5
                || poke * count * 2 / 3 >= hp
                || count >= 3 && !(at_melee && can_attack && count == 4)),
    )
}
#[cfg(test)]
mod projectile_tests {
    use super::*;
    #[test]
    fn waves_and_jungle() {
        assert_eq!(sting(1, 94, false), 64);
        assert_eq!(sting(5, 118, false), 88);
        assert_eq!(sting(5, 138, true), 68);
        assert_eq!(sting(5, 138, false), 98)
    }
    #[test]
    fn flight() {
        let p = (60000, 60000);
        for i in 0..32 {
            let x = i as f64 * std::f64::consts::PI / 16.;
            let d = (x.cos(), x.sin());
            assert_eq!(heading(d), i);
            let q = ray(p, d, 48000.);
            assert!(contact(p, q, q, 1.));
            assert!(contact(p, q, ray(p, d, 14000.), 1.));
            assert!(!contact(p, q, ray(p, d, 52000.), 3500.));
            assert!(!contact(p, q, ray(p, (d.1, -d.0), 7500.), 3500.));
        }
    }
    #[test]
    fn save_four_or_finish() {
        assert_eq!(
            approach(400, 790, true, 4, 70, 320, true, true),
            (false, false)
        );
        assert_eq!(
            approach(400, 790, true, 2, 70, 80, true, true),
            (false, true)
        );
        assert_eq!(
            approach(233, 790, true, 5, 70, 50, true, true),
            (true, false)
        );
        assert_eq!(
            approach(400, 790, true, 5, 70, 690, true, true),
            (false, true)
        );
    }
}
