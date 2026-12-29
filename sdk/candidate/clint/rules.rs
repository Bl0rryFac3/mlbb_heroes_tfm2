//! Tick-ordered, host-independent rules. All positions are in world units.
pub type Pos = (u64, u64);
pub type Axis = (f64, f64);
pub const WINDOW: usize = 240;
pub const NORMAL: u64 = 70000;
pub const BONUS: u64 = 17000;
pub const LINE: f64 = (NORMAL + BONUS) as f64;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Basic,
    Rifle,
    Volley,
    Net,
    Grenade,
}
use Act::*;
#[derive(Debug, Default, Clone, Copy)]
pub struct Chamber {
    pub deadline: usize,
}
impl Chamber {
    pub fn prime(&mut self, t: usize) {
        self.deadline = t + WINDOW
    }
    pub fn live(self, t: usize) -> bool {
        t < self.deadline
    }
    pub fn release(&mut self, t: usize, organic: bool) -> Act {
        if organic && self.live(t) {
            self.deadline = 0;
            Rifle
        } else {
            Basic
        }
    }
}
pub fn crit(seed: u64, chance: usize) -> bool {
    let r = (seed ^ (seed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    let r = (r ^ (r >> 27)).wrapping_mul(0x94d049bb133111eb);
    (r ^ (r >> 31)) % 100 < chance.min(100) as u64
}
// Engine doubles a critical BaseAttack. The half bonus becomes +40 exactly once.
pub fn rifle(ad: usize, critical: bool, selected: bool) -> usize {
    match (critical, selected) {
        (true, true) => ad + 20,
        (true, false) => ad * 2 + 40,
        _ => ad + 40,
    }
}
pub fn intersection(a: Pos, b: Pos, p: Pos, r: f64) -> Option<f64> {
    let x = b.0 as f64 - a.0 as f64;
    let y = b.1 as f64 - a.1 as f64;
    let u = p.0 as f64 - a.0 as f64;
    let v = p.1 as f64 - a.1 as f64;
    let s = x * x + y * y;
    let c = u * u + v * v - r * r;
    if c <= 0. {
        return Some(0.);
    }
    if s == 0. {
        return None;
    }
    let z = u * x + v * y;
    let det = z * z - s * c;
    if det < 0. {
        return None;
    }
    let t = (z - det.sqrt()) / s;
    (0.0..=1.0).contains(&t).then_some(t)
}
#[cfg(test)]
mod shot_tests {
    use super::*;
    #[test]
    fn one_chamber() {
        let mut c = Chamber::default();
        c.prime(0);
        assert!(c.live(239));
        assert!(!c.live(240));
        c.prime(239);
        assert!(c.live(478));
        assert!(!c.live(479));
        assert_eq!(c.release(248, false), Basic);
        assert_eq!(c.release(250, true), Rifle);
        assert_eq!(c.release(251, true), Basic);
    }
    #[test]
    fn crit_only_ad() {
        for i in 0..512 {
            assert!(crit(i as u64, 100));
            assert!(!crit(i as u64, 0));
            for b in [true, false] {
                assert_eq!(
                    rifle(i, b, true) * if b { 2 } else { 1 },
                    rifle(i, b, false)
                );
            }
        }
        assert_eq!(rifle(96, true, true) * 2, 232);
        assert_eq!(rifle(96, false, true), 136)
    }
    #[test]
    fn sweep() {
        let h = |v| intersection((0, 5000), (9000, 5000), v, 1000.);
        assert!(h((4500, 6000)).is_some());
        assert!(h((4500, 6001)).is_none());
        assert_eq!(h((10000, 5000)), Some(1.));
        assert_eq!(h((0, 5000)), Some(0.));
        assert_eq!(h((10001, 5000)), None);
        assert!(h((4000, 5000)) < h((8000, 5000)));
    }
}
pub const TIMES: [usize; 5] = [5, 10, 15, 20, 25];
pub fn packet(ad: usize, n: usize) -> usize {
    let percent = match n {
        0 => 100,
        1 => 40,
        _ => 5,
    };
    ((4500 + 55 * ad) * percent + 5000) / 10000
}
pub fn in_fan(d: Axis, q: Axis) -> bool {
    d.0 * q.0 + d.1 * q.1 >= 0.86602540378
}
pub fn pick(candidates: &[(usize, Pos, f64)], served: &[usize]) -> Option<usize> {
    candidates
        .iter()
        .enumerate()
        .min_by_key(|(i, (id, _, _))| (served.iter().filter(|v| **v == *id).count(), *i))
        .map(|(_, v)| v.0)
}
#[cfg(test)]
mod volley_tests {
    use super::*;
    #[test]
    fn totals() {
        for (n, total) in [152, 279, 372, 431, 490, 490].into_iter().enumerate() {
            let targets = (0..=n).map(|i| (i, (0, 0), 0.)).collect::<Vec<_>>();
            let mut sent = vec![];
            let mut sum = 0;
            for _ in TIMES {
                let id = pick(&targets, &sent).unwrap();
                sum += packet(96, sent.iter().filter(|x| **x == id).count());
                sent.push(id)
            }
            assert_eq!(sum, total);
            assert_eq!(sent.len(), 5)
        }
    }
    #[test]
    fn cone() {
        assert!(in_fan((1., 0.), (30f64.to_radians().cos(), 0.5)));
        assert!(!in_fan((1., 0.), (0.86, 0.51)));
        assert!(in_fan((-1., 0.), (-1., 0.)));
        assert_eq!(pick(&[], &[1]), None);
        assert_eq!(pick(&[(3, (0, 0), 1.)], &[1, 2, 3]), Some(3))
    }
}
pub fn net(ad: usize, ap: usize) -> usize {
    45 + (30 * ad + 150 * ap + 50) / 100
}
pub fn refund(full: usize, remain: usize) -> usize {
    (full * 40 / 100).min(remain)
}
pub fn escape(p: Pos, end: Pos, threat: Pos) -> bool {
    let dist = |q: Pos| (q.0.abs_diff(threat.0) as f64).hypot(q.1.abs_diff(threat.1) as f64);
    dist(end) > dist(p) + 4500.
}
#[cfg(test)]
mod recoil_tests {
    use super::*;
    #[test]
    fn cd() {
        assert_eq!(refund(600, 590), 240);
        assert_eq!(refund(480, 420), 192);
        assert_eq!(refund(600, 20), 20);
        assert_eq!(net(96, 0), 74);
        assert_eq!(net(100, 10), 90)
    }
    #[test]
    fn exit() {
        assert!(escape((30000, 2), (11000, 2), (42000, 2)));
        assert!(!escape((30000, 2), (31000, 2), (42000, 2)));
        assert!(!escape((30000, 2), (30000, 2), (42000, 2)))
    }
}
pub fn grenade(ad: usize) -> usize {
    70 + (75 * ad + 50) / 100
}
pub fn available(unlocked: bool, stock: usize, tick: usize, next: usize) -> bool {
    unlocked && stock > 0 && tick >= next
}
#[cfg(test)]
mod grenade_tests {
    use super::*;
    #[test]
    fn spacing() {
        let mut debt: usize = 0;
        let mut next = 0;
        let mut fired = vec![];
        for t in 0..=1440 {
            debt = debt.saturating_sub(1);
            let stock = 3 - debt.div_ceil(480);
            if t <= 180 && available(true, stock, t, next) {
                fired.push(t);
                debt += 480;
                next = t + 60
            }
            if t > 0 && t % 480 == 0 {
                assert_eq!(stock, t / 480)
            }
        }
        assert_eq!(fired, [0, 60, 120]);
        assert!(!available(false, 3, 600, 0));
        assert_eq!(grenade(116), 157);
    }
}

pub fn charge_cost(full: usize, max_charges: usize, debt: usize) -> usize {
    (full / max_charges.max(1)).min(debt)
}
#[cfg(test)]
#[test]
fn rejected_release_keeps_the_previous_recharge_deadline() {
    for full in [1440, 1152, 1008] {
        for elapsed in 1..60 {
            let old = full / 3 - elapsed;
            let after = old + full / 3;
            assert_eq!(after - charge_cost(full, 3, after), old);
            assert!(!available(true, 1, elapsed, 60));
        }
        assert!(available(true, 1, 60, 60));
    }
}
