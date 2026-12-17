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

/// Only a matching deployment can close the reset. Consume the ticket atomically.
#[derive(Default)]
pub struct Reset(Option<(u64, bool, bool)>);
impl Reset {
    pub fn lift(&mut self, eligible: Option<u64>) {
        self.0 = eligible.map(|id| (id, false, false))
    }
    pub fn event(&mut self, id: u64, landing: bool) -> bool {
        let Some((active, landed, caught)) = &mut self.0 else {
            return false;
        };
        if *active != id {
            return false;
        }
        if landing {
            *landed = true
        } else {
            *caught = true
        }
        if *landed && *caught {
            self.0 = None;
            return true;
        }
        false
    }
    pub fn cancel(&mut self) {
        self.0 = None
    }
}
#[cfg(test)]
mod reset_tests {
    use super::*;
    #[test]
    fn both_orders_and_repeated_callbacks() {
        for first in [true, false] {
            let mut a = Reset::default();
            a.lift(Some(7));
            assert!(!a.event(7, first));
            assert!(!a.event(7, first));
            assert!(!a.event(6, !first));
            assert!(a.event(7, !first));
            assert!(!a.event(7, false));
            assert!(!a.event(7, true));
        }
    }
    #[test]
    fn interruption_and_ineligible_lift() {
        for id in [None, Some(3)] {
            let mut a = Reset::default();
            a.lift(id);
            assert!(!a.event(3, false));
            a.cancel();
            assert!(!a.event(3, true));
            assert!(!a.event(3, false))
        }
    }
    #[test]
    fn independent_owners_same_tick() {
        let (mut a, mut b) = (Reset::default(), Reset::default());
        a.lift(Some(1));
        b.lift(Some(1));
        assert!(!a.event(1, true));
        assert!(!b.event(1, false));
        assert!(b.event(1, true));
        assert!(a.event(1, false));
    }
}
#[derive(Copy, Clone, Default, Debug)]
pub struct Power {
    pub ad: usize,
    g: usize,
    b: usize,
    x: usize,
}
impl Power {
    pub fn read(level: usize, ad: usize, max: usize) -> Self {
        let g = level.saturating_sub(1).min(11);
        Self {
            ad,
            g,
            b: ad.saturating_sub(104 + 6 * g),
            x: max.saturating_sub(870 + 103 * g),
        }
    }
    pub fn impact(self) -> usize {
        34 + 3 * self.g + self.ad * 45 / 100
    }
    pub fn spin(self) -> usize {
        9 + self.g + self.b * 15 / 100
    }
    pub fn lava(self) -> usize {
        23 + 4 * self.g + self.ad * 3 / 10
    }
    pub fn land(self) -> usize {
        66 + 5 * self.g + self.b * 55 / 100
    }
    pub fn burst(self) -> usize {
        82 + 7 * self.g + self.ad / 2
    }
    pub fn pulse(self) -> usize {
        10 + self.g + self.b / 10
    }
    pub fn hp(self) -> usize {
        130 + 12 * self.g + (self.x / 4).min(75)
    }
}
#[derive(Default)]
pub struct Rage {
    pub extra: usize,
    pub ready: usize,
    pub serial: u64,
    rolls: u64,
}
impl Rage {
    pub fn catch(&mut self, t: usize, id: u64) {
        self.ready = t + 180;
        self.serial = id
    }
    pub fn chance(&self) -> usize {
        10 + self.extra
    }
    pub fn hit(&mut self, seed: u64, charge: Option<u64>) -> bool {
        if let Some(id) = charge {
            if id == self.serial {
                self.ready = 0
            }
            self.extra = 0;
            return true;
        }
        self.rolls += 1;
        let mut z = seed.wrapping_add(self.rolls.wrapping_mul(0x9e3779b97f4a7c15));
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        let proc = (z ^ (z >> 31)) % 100 < self.chance() as u64;
        self.extra = if proc { 0 } else { (self.extra + 10).min(50) };
        proc
    }
}
pub fn positive(net: Option<usize>, a: usize, b: usize) -> bool {
    net.unwrap_or(0) > 0 && a > b
}
pub fn heal_due(t: usize, start: usize, next: usize) -> bool {
    t >= start && t < start + 540 && t >= next
}
pub fn pulse_due(age: usize) -> bool {
    age > 0 && age <= 540 && age % 30 == 0
}
pub fn spin_due(age: usize) -> bool {
    age <= 120 && pulse_due(age)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn levels_and_equipment() {
        for (l, h, d, expected) in [
            (1, 870, 104, [80, 9, 66, 54, 134, 10, 130]),
            (5, 1282, 128, [103, 13, 86, 77, 174, 14, 178]),
            (12, 2003, 170, [143, 20, 121, 118, 244, 21, 262]),
            (5, 1682, 188, [130, 22, 119, 95, 204, 20, 253]),
        ] {
            let a = Power::read(l, d, h);
            assert_eq!(
                [
                    a.impact(),
                    a.spin(),
                    a.land(),
                    a.lava(),
                    a.burst(),
                    a.pulse(),
                    a.hp()
                ],
                expected
            )
        }
    }
    #[test]
    fn fast_recall_and_pulse_limits() {
        assert_eq!((0..30).filter(|&a| spin_due(a)).count(), 0);
        assert_eq!((0..541).filter(|&a| spin_due(a)).count(), 4);
        assert_eq!((0..542).filter(|&a| pulse_due(a)).count(), 18);
        assert!(pulse_due(540));
        assert!(!pulse_due(541));
        assert!(!heal_due(540, 0, 539));
        assert!(!heal_due(23, 0, 24));
        assert_eq!(
            (0..550).step_by(24).filter(|&a| heal_due(a, 0, 0)).count(),
            23
        );
    }
    #[test]
    fn catch_is_not_full_rage() {
        let mut a = Rage::default();
        a.extra = 50;
        a.catch(5, 1);
        assert_eq!(a.chance(), 60);
        assert_eq!(a.ready, 185);
        assert!(a.hit(44, Some(1)));
        assert_eq!((a.ready, a.chance(), a.rolls), (0, 10, 0));
        a.catch(10, 2);
        a.hit(31, Some(1));
        assert_eq!(a.ready, 190)
    }
    #[test]
    fn deterministic_realistic_rate() {
        let (mut a, mut b) = (Rage::default(), Rage::default());
        let mut n = 0;
        for _ in 0..100000 {
            let x = a.hit(73, None);
            assert_eq!(b.hit(73, None), x);
            n += usize::from(x);
            assert!(a.chance() <= 60)
        }
        assert!((26200..28200).contains(&n))
    }
    #[test]
    fn path_edge_and_dodge() {
        let p = (14000, 12000);
        assert!(entry(p, (1., 0.), 10000., (16000, 17000), 5000.).is_some());
        assert!(entry(p, (1., 0.), 10000., (16000, 17001), 5000.).is_none());
        assert!(dist(p, (14000, 25001)) > 13000.);
    }
    #[test]
    fn blocked_or_ally_loss() {
        assert!(!positive(None, 55, 45));
        assert!(!positive(Some(0), 55, 45));
        assert!(!positive(Some(3), 55, 55));
        assert!(positive(Some(2), 1, 0))
    }
}
