pub fn dist(a: (u64, u64), b: (u64, u64)) -> f64 {
    (a.0.abs_diff(b.0) as f64).hypot(a.1.abs_diff(b.1) as f64)
}
pub type Point = (u64, u64);
pub type Dir = (f64, f64);
pub fn dir(a: Point, b: Point) -> Dir {
    let x = b.0 as f64 - a.0 as f64;
    let y = b.1 as f64 - a.1 as f64;
    let l = x.hypot(y);
    if l < 0.01 {
        (1., 0.)
    } else {
        (x / l, y / l)
    }
}
pub fn ray(a: Point, d: Dir, n: f64) -> Point {
    (
        (a.0 as f64 + d.0 * n).round() as u64,
        (a.1 as f64 + d.1 * n).round() as u64,
    )
}
pub fn heading(d: Dir) -> i32 {
    ((d.1.atan2(d.0) * 16. / std::f64::consts::PI).round() as i32).rem_euclid(32)
}
/// First entry of an oriented segment into a circle, measured along the segment.
pub fn entry(a: Point, d: Dir, len: f64, p: Point, r: f64) -> Option<f64> {
    let (x, y) = (p.0 as f64 - a.0 as f64, p.1 as f64 - a.1 as f64);
    let along = x * d.0 + y * d.1;
    let cross = x * d.1 - y * d.0;
    let chord = r * r - cross * cross;
    if chord < 0. {
        return None;
    }
    let root = chord.sqrt();
    (along + root >= 0. && along - root <= len).then_some((along - root).max(0.))
}
pub const FLIGHT: usize = 84;
pub const CHARGE: usize = 90;
pub const STEP: f64 = 1500.;
#[derive(Default, Debug, Clone, Copy)]
pub struct Window {
    pub fired: Option<usize>,
    pub due: Option<usize>,
    pub ready: usize,
}
impl Window {
    pub fn launch(&mut self, t: usize, ready: usize) {
        self.fired = Some(t);
        self.ready = ready;
    }
    pub fn charge(&mut self, t: usize) {
        self.due = Some(t + CHARGE);
    }
    pub fn recast(&self, t: usize) -> bool {
        self.fired.is_some_and(|i| t > i && t < i + FLIGHT) && self.due.is_none_or(|u| t < u)
    }
    pub fn blink(&mut self, t: usize, accepted: bool) -> bool {
        if accepted && self.recast(t) {
            self.fired = None;
            true
        } else {
            false
        }
    }
    pub fn land(&mut self, t: usize) -> bool {
        if self.due.is_some_and(|d| t >= d) {
            self.due = None;
            true
        } else {
            false
        }
    }
}
#[cfg(test)]
mod window_tests {
    use super::*;
    #[test]
    fn blink_keeps_both_deadlines() {
        let mut a = Window::default();
        a.launch(8, 601);
        a.charge(18);
        assert!(!a.blink(8, true));
        assert!(!a.blink(67, false));
        assert!(a.blink(68, true));
        assert!(!a.blink(69, true));
        assert!(!a.land(107));
        assert!(a.land(108));
        assert!(!a.land(109));
        assert_eq!(a.ready, 601);
    }
    #[test]
    fn flight_limits() {
        for age in [0, 1, 83, 84, 85] {
            let mut a = Window::default();
            a.launch(5, 600);
            assert_eq!(a.blink(5 + age, true), (1..84).contains(&age));
        }
    }
    #[test]
    fn two_owners_and_expiry() {
        let mut blue = Window::default();
        blue.launch(7, 600);
        blue.charge(20);
        let mut red = blue;
        assert!(blue.blink(81, true));
        assert!(red.recast(90));
        assert!(!red.blink(91, true));
        assert!(red.land(110));
        assert_eq!(blue.due, Some(110));
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Crimson {
    pub expires: usize,
    pub since: Option<usize>,
    pub next: usize,
}
impl Crimson {
    pub fn count(&self, t: usize) -> usize {
        if t >= self.expires {
            0
        } else if self.since.is_some() {
            2
        } else {
            1
        }
    }
    // One skill can pierce a wave and later reach a real champion. Only the first
    // contact can add a stack. The first hero on that flight can still renew an aura.
    pub fn contact(&mut self, t: usize, fresh: bool, hero: bool) {
        match self.count(t) {
            2 if hero => self.expires = t + 240,
            0 if fresh => {
                *self = Self {
                    expires: t + 240,
                    ..Self::default()
                }
            }
            1 if fresh => {
                *self = Self {
                    expires: t + 240,
                    since: Some(t),
                    next: t,
                }
            }
            _ => (),
        }
    }
    pub fn pulse(&mut self, t: usize) -> bool {
        if self.count(t) == 2 && t >= self.next {
            self.next = t + 30;
            true
        } else {
            false
        }
    }
}
#[derive(Default, Clone, Copy)]
pub struct Power {
    pub g: usize,
    pub a: usize,
    pub b: usize,
}
impl Power {
    pub fn read(level: usize, ap: usize, max_hp: usize) -> Self {
        let g = level.saturating_sub(1).min(11);
        Self {
            g,
            a: ap,
            b: max_hp.saturating_sub(900 + 110 * g),
        }
    }
    pub fn orb(self) -> usize {
        52 + 4 * self.g + self.a * 45 / 100
    }
    pub fn sweep(self) -> usize {
        82 + 8 * self.g + self.a * 65 / 100
    }
    pub fn throne(self) -> usize {
        140 + 14 * self.g + self.a * 110 / 100 + self.b * 15 / 100
    }
    pub fn drain(self, h: usize, champ: bool) -> usize {
        let d = 10 + self.g + self.a * 18 / 100 + h * (5 + self.g) / 1000;
        if champ {
            d
        } else {
            d.min(32 + 3 * self.g)
        }
    }
    pub fn recovery(self, champ: bool, mult: usize) -> usize {
        (9 + self.g + self.b * 3 / 100) * mult / if champ { 1 } else { 2 }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_sweep_three_targets_and_one_later_hero() {
        let mut p = Crimson::default();
        for i in 0..3 {
            p.contact(1, i == 0, false)
        }
        assert_eq!(p.count(1), 1);
        p.contact(22, false, true);
        assert_eq!(p.count(22), 1);
        p.contact(240, true, false);
        assert!(p.pulse(240));
        assert!(!p.pulse(240));
        p.contact(260, true, false);
        assert_eq!(p.expires, 480);
        p.contact(266, false, true);
        assert_eq!(p.expires, 506);
        assert!(p.pulse(270));
    }
    #[test]
    fn eight_pulses_only() {
        let mut p = Crimson::default();
        p.contact(0, true, false);
        p.contact(239, true, false);
        assert_eq!((239..=480).filter(|&t| p.pulse(t)).count(), 8);
        assert_eq!(p.count(479), 0);
        p.contact(480, true, true);
        p.contact(720, true, true);
        assert_eq!(p.count(720), 1);
        assert!(!p.pulse(720));
    }
    #[test]
    fn refresh_preserves_phase() {
        let mut p = Crimson::default();
        p.contact(1, true, true);
        p.contact(2, true, true);
        assert!(p.pulse(2));
        p.contact(12, true, true);
        assert!(!p.pulse(31));
        assert!(p.pulse(32));
        assert_eq!(p.expires, 252);
    }
    #[test]
    fn levels() {
        let a = Power::read(5, 54, 1340);
        assert_eq!(
            (a.orb(), a.sweep(), a.throne(), a.drain(1140, true)),
            (92, 149, 255, 33)
        );
        assert_eq!(a.drain(1420, true), 35);
        assert_eq!(a.drain(99999, false), 44);
        assert_eq!(a.recovery(false, 1), 6);
        assert_eq!(a.recovery(true, 3), 39);
        let b = Power::read(5, 54, 1640);
        assert_eq!(b.throne(), 300);
        assert_eq!(b.recovery(true, 1), 22);
    }
    #[test]
    fn sweep_bounds() {
        let p = (11000, 11000);
        let d = (1., 0.);
        assert!(entry(p, d, 1500., (12100, 14500), 3500.).is_some());
        assert!(entry(p, d, 1500., (12100, 14501), 3500.).is_none());
        assert!(entry(p, d, 1500., (6500, 11000), 3500.).is_none());
    }
}
