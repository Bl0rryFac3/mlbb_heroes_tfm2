//! Integer combat rules. One time unit is one simulation tick.
pub(super) fn price(level: usize, maximum: usize) -> usize {
    let l = level.max(1);
    let natural = 960 + 115 * (l - 1);
    let base = 9 + l.min(12);
    base - (maximum.saturating_sub(natural) / 50).min(base / 2)
}
#[derive(Debug, PartialEq)]
pub(super) enum Bill {
    Empty,
    Stop,
    Pay(usize),
}
pub(super) fn bill(hp: usize, maximum: usize, level: usize, contacts: usize) -> Bill {
    if contacts == 0 {
        return Bill::Empty;
    }
    match hp.checked_sub(price(level, maximum)) {
        Some(left) if maximum > 0 && left >= maximum.div_ceil(4) => Bill::Pay(left),
        _ => Bill::Stop,
    }
}
pub(super) fn restart(hp: usize, max: usize, stopped: bool) -> bool {
    !stopped || hp * 100 >= 35 * max
}
#[derive(Default, Debug)]
pub(super) struct Clock {
    pub due: Option<usize>,
    pub lock: usize,
    pub stopped: bool,
    pub last: usize,
}
impl Clock {
    pub fn begin(&mut self, now: usize) -> bool {
        if self.due.is_some() || now < self.lock {
            return false;
        }
        self.due = Some(now);
        self.lock = now + 60;
        self.last = now;
        self.stopped = false;
        true
    }
    pub fn pulse(&mut self, now: usize) -> bool {
        if self.due.is_some_and(|t| now >= t) {
            self.due = Some(now + 60);
            true
        } else {
            false
        }
    }
    pub fn stop(&mut self, now: usize, safety: bool) {
        self.due = None;
        self.lock = now + 60;
        self.stopped = safety;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cost_curve() {
        for (bonus, want) in [
            (0, 14),
            (49, 14),
            (50, 13),
            (199, 11),
            (200, 10),
            (350, 7),
            (900, 7),
        ] {
            assert_eq!(price(5, 1420 + bonus), want);
        }
        assert_eq!(price(12, 2225), 21);
        assert_eq!(price(12, 4025), 11);
        assert_eq!(price(1, 1400), 5);
    }
    #[test]
    fn purchase_and_sale() {
        assert_eq!([1420, 1620, 1420].map(|m| price(5, m)), [14, 10, 14]);
        assert_eq!(price(5, 1200), 14)
    }
    #[test]
    fn threshold() {
        assert_eq!(bill(369, 1420, 5, 1), Bill::Pay(355));
        assert_eq!(bill(368, 1420, 5, 1), Bill::Stop);
        assert_eq!(bill(369, 1421, 5, 1), Bill::Stop);
        assert_eq!(bill(370, 1421, 5, 1), Bill::Pay(356));
        assert_eq!(bill(1, 960, 1, 1), Bill::Stop)
    }
    #[test]
    fn one_charge_or_none() {
        assert_eq!(bill(369, 1420, 5, 5), bill(369, 1420, 5, 1));
        assert_eq!(bill(369, 1420, 5, 0), Bill::Empty)
    }
    #[test]
    fn stop_and_rearm() {
        let mut a = Clock::default();
        assert!(a.begin(301));
        assert!(a.pulse(301));
        assert!(!a.pulse(301));
        assert!(!a.pulse(360));
        assert!(a.pulse(361));
        a.stop(362, true);
        assert!(!a.pulse(422));
        assert!(!a.begin(421));
        assert!(!restart(349, 1000, a.stopped));
        assert!(restart(350, 1000, a.stopped));
        assert!(a.begin(422));
        assert!(!a.stopped);
    }
    #[test]
    fn sustained_trade() {
        for (m, end, n) in [(1420, 356, 5), (1620, 406, 8)] {
            let mut hp = m * 30 / 100;
            let mut count = 0;
            for _ in 0..8 {
                if let Bill::Pay(left) = bill(hp, m, 5, 3) {
                    hp = left;
                    count += 1
                } else {
                    break;
                }
            }
            assert_eq!((hp, count), (end, n));
        }
    }
}
pub(super) type Point = (u64, u64);
pub(super) fn distance(a: Point, b: Point) -> u64 {
    a.0.abs_diff(b.0).pow(2) + a.1.abs_diff(b.1).pow(2)
}
pub(super) fn staff(level: usize, ap: usize) -> usize {
    140 + 7 * (level.clamp(1, 12) - 1) + ap * 7 / 10
}
pub(super) fn speed(remaining: usize) -> i32 {
    (remaining.min(180) * 50).div_ceil(180) as i32
}
#[derive(Default, Clone, Copy, Debug)]
pub(super) struct Stack {
    pub count: usize,
    pub until: usize,
}
impl Stack {
    pub fn strike(&mut self, t: usize, l: usize, ap: usize) -> usize {
        let prior = if t < self.until { self.count.min(8) } else { 0 };
        self.count = (prior + 1).min(8);
        self.until = t + 150;
        (30 + 2 * (l.clamp(1, 12) - 1) + ap / 5) * (100 + 5 * prior) / 100
    }
}
#[derive(Clone, Copy)]
pub(super) struct Field {
    pub center: Point,
    pub side: usize,
    pub start: usize,
    pub last_heal: usize,
}
impl Field {
    // The simulation and renderer choose the same one of 16 headings.
    pub fn new(p: Point, q: Point, t: usize) -> Option<Self> {
        if p == q {
            return None;
        }
        let a = (q.1 as f64 - p.1 as f64).atan2(q.0 as f64 - p.0 as f64);
        let side = ((a * 8. / std::f64::consts::PI).round() as i32).rem_euclid(16) as usize;
        Some(Self {
            center: p,
            side,
            start: t,
            last_heal: 0,
        })
    }
    fn coords(&self, a: Point, b: Point) -> (f64, f64) {
        let angle = self.side as f64 * std::f64::consts::PI / 8.;
        let (dy, dx) = angle.sin_cos();
        let (x, y) = (b.0 as f64 - a.0 as f64, b.1 as f64 - a.1 as f64);
        (x * dx + y * dy, x * dy - y * dx)
    }
    pub fn contains(&self, p: Point) -> bool {
        let (u, v) = self.coords(self.center, p);
        (-12000.00001..=118000.00001).contains(&u) && v.abs() <= 23000.00001
    }
    pub fn forward(&self, old: Point, p: Point, dt: usize) -> bool {
        let (u, v) = self.coords(old, p);
        dt > 0 && u > 0. && u * u + v * v >= ((dt * 500).pow(2)) as f64 && 3. * u * u >= v * v
    }
    pub fn heal(&mut self, t: usize) -> bool {
        let age = t.saturating_sub(self.start);
        if age > 0 && age <= 360 && age % 60 == 0 && self.last_heal != age {
            self.last_heal = age;
            true
        } else {
            false
        }
    }
}
#[cfg(test)]
mod combat {
    use super::*;
    #[test]
    fn staff_scaling() {
        assert_eq!(staff(1, 0), 140);
        assert_eq!(staff(5, 100), 238);
        assert_eq!(staff(12, 0), 217);
        assert_eq!([180, 90, 0].map(speed), [50, 25, 0]);
    }
    #[test]
    fn independent_stacks() {
        let mut s = Stack::default();
        let mut other = s;
        let hits: Vec<_> = (0..9).map(|i| s.strike(60 * i, 5, 0)).collect();
        assert_eq!(hits, [38, 39, 41, 43, 45, 47, 49, 51, 53]);
        assert_eq!(s.count, 8);
        assert_eq!(other.strike(480, 5, 0), 38);
        assert_eq!(other.count, 1);
    }
    #[test]
    fn shared_expiry() {
        let mut a = Stack::default();
        a.strike(0, 1, 0);
        assert_eq!(a.strike(149, 1, 0), 31);
        assert_eq!(a.strike(299, 1, 0), 30);
        assert_eq!(a.count, 1)
    }
    #[test]
    fn path_edges() {
        let p = (200000, 200000);
        assert!(Field::new(p, p, 0).is_none());
        let f = Field::new(p, (210000, 200000), 0).unwrap();
        assert!(f.contains((188000, 223000)));
        assert!(f.contains((318000, 177000)));
        assert!(!f.contains((187999, 200000)));
        assert!(!f.contains((200000, 176999)));
        assert!(!f.contains((318001, 200000)));
        let g = Field::new(p, (201000, 201000), 0).unwrap();
        assert!(g.contains((283000, 283000)));
        assert!(!g.contains((284000, 284000)))
    }
    #[test]
    fn direction() {
        for q in [
            (201000, 200000),
            (199000, 200000),
            (200000, 199000),
            (200000, 201000),
            (201000, 201000),
        ] {
            let p = (200000, 200000);
            let f = Field::new(p, q, 0).unwrap();
            assert!(f.forward(p, q, 1));
            assert!(!f.forward(q, p, 1));
            assert!(!f.forward(p, p, 1));
            assert!(!f.forward(p, (400000 - q.1, q.0), 1));
        }
    }
    #[test]
    fn six_heals() {
        let mut f = Field::new((0, 0), (0, 1), 50).unwrap();
        let mut h = 0;
        for t in 50..=480 {
            if f.heal(t) {
                h += 1;
                assert!(!f.heal(t))
            }
        }
        assert_eq!(h, 6);
    }
}
