//! Ground rift geometry and exact-once activation.
use std::collections::BTreeMap;

pub(super) type Point = (f64, f64);
const HALF_LENGTH: f64 = 8_000.;
const CONTACT: f64 = 2_500.;
pub(super) const LIFE: usize = 240;
pub(super) const FUSE: usize = 18;
pub(super) const RADIUS: f64 = 17_000.;
pub(super) const ANGLES: usize = 12;

pub(super) fn sub(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}

pub(super) fn dot(a: Point, b: Point) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

pub(super) fn step(p: Point, d: Point, length: f64) -> Point {
    (p.0 + d.0 * length, p.1 + d.1 * length)
}

pub(super) fn axis(from: Point, to: Point) -> Option<Point> {
    let (x, y) = sub(to, from);
    let length = x.hypot(y);
    (length > 1.).then(|| (x / length, y / length))
}

fn cross(a: Point, b: Point) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn midpoint(a: Point, b: Point) -> Point {
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Rift {
    pub at: Point,
    pub angle: usize,
    pub expires: usize,
}

impl Rift {
    pub fn new(at: Point, dir: Point, now: usize) -> Self {
        let slice = std::f64::consts::PI / ANGLES as f64;
        let angle =
            ((dir.1.atan2(dir.0) / slice).round() as isize).rem_euclid(ANGLES as isize) as usize;
        Self {
            at,
            angle,
            expires: now + LIFE,
        }
    }

    fn direction(self) -> Point {
        let rad = self.angle as f64 * std::f64::consts::PI / ANGLES as f64;
        (rad.cos(), rad.sin())
    }

    fn nearest(self, p: Point) -> Point {
        let d = self.direction();
        step(
            self.at,
            d,
            dot(sub(p, self.at), d).clamp(-HALF_LENGTH, HALF_LENGTH),
        )
    }

    pub fn touches(self, other: Self) -> Option<Point> {
        let a = self.direction();
        let b = other.direction();
        let offset = sub(other.at, self.at);
        let det = cross(a, b);
        if det.abs() > 1e-6 {
            let t = cross(offset, b) / det;
            let u = cross(offset, a) / det;
            if t.abs() <= HALF_LENGTH && u.abs() <= HALF_LENGTH {
                return Some(step(self.at, a, t));
            }
        }
        // Candidate closest points include segment ends and the centers of
        // nearly parallel, overlapping segments.
        [
            (self.at, other.nearest(self.at)),
            (other.at, self.nearest(other.at)),
            (
                step(self.at, a, HALF_LENGTH),
                other.nearest(step(self.at, a, HALF_LENGTH)),
            ),
            (
                step(self.at, a, -HALF_LENGTH),
                other.nearest(step(self.at, a, -HALF_LENGTH)),
            ),
            (
                step(other.at, b, HALF_LENGTH),
                self.nearest(step(other.at, b, HALF_LENGTH)),
            ),
            (
                step(other.at, b, -HALF_LENGTH),
                self.nearest(step(other.at, b, -HALF_LENGTH)),
            ),
        ]
        .into_iter()
        .map(|(p, q)| (crate::distance(p, q), midpoint(p, q)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .and_then(|(gap, at)| (gap <= CONTACT).then_some(at))
    }
}

pub(super) struct Burst {
    pub at: Point,
    pub rifts: Vec<Rift>,
    pub tick: usize,
    pub ad: usize,
}

#[derive(Default)]
pub(super) struct Rifts {
    pub dormant: Vec<Rift>,
    pub bursts: Vec<Burst>,
    hits: BTreeMap<usize, (usize, usize)>,
}

impl Rifts {
    pub fn expire(&mut self, now: usize) {
        self.dormant.retain(|r| now < r.expires);
        self.hits
            .retain(|_, (start, _)| now.saturating_sub(*start) < 60);
    }

    pub fn plant(
        &mut self,
        now: usize,
        ad: usize,
        mut new: Vec<Rift>,
        forced: bool,
    ) -> Option<Point> {
        self.expire(now);
        let first = new.first()?.at;
        let mut contact = None;
        let mut i = 0;
        while i < new.len() {
            let mut old = 0;
            while old < self.dormant.len() {
                if let Some(at) = new[i].touches(self.dormant[old]) {
                    contact.get_or_insert(at);
                    new.push(self.dormant.remove(old));
                } else {
                    old += 1;
                }
            }
            i += 1;
        }
        if !forced && new.len() == 1 {
            if self.dormant.len() == 6 {
                self.dormant.remove(0);
            }
            self.dormant.append(&mut new);
            return None;
        }
        let at = if forced {
            first
        } else {
            contact.unwrap_or(first)
        };
        self.bursts.push(Burst {
            at,
            rifts: new,
            tick: now + FUSE,
            ad,
        });
        Some(at)
    }

    pub fn priority(&self, now: usize, rift: Rift) -> bool {
        self.dormant
            .iter()
            .any(|old| now < old.expires && rift.touches(*old).is_some())
    }

    pub fn packet(&mut self, victim: usize, now: usize, raw: usize) -> Option<usize> {
        let (start, count) = self.hits.entry(victim).or_insert((now, 0));
        if now.saturating_sub(*start) >= 60 {
            (*start, *count) = (now, 0);
        }
        let amount = match *count {
            0 => raw,
            1 => raw * 60 / 100,
            _ => return None,
        };
        *count += 1;
        Some(amount)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossed_rifts_burst_at_the_intersection_and_are_consumed_once() {
        let mut s = Rifts::default();
        let horizontal = Rift::new((100_000., 100_000.), (1., 0.), 10);
        let vertical = Rift::new((105_000., 103_000.), (0., 1.), 14);
        assert_eq!(s.plant(10, 94, vec![horizontal], false), None);
        assert_eq!(
            s.plant(14, 94, vec![vertical], false),
            Some((105_000., 100_000.))
        );
        assert!(s.dormant.is_empty());
        assert_eq!(s.bursts.len(), 1);
        assert_eq!(s.bursts[0].rifts.len(), 2);
        assert_eq!(s.bursts[0].tick, 32);
        assert_eq!(s.plant(15, 94, vec![vertical], false), None);
    }

    #[test]
    fn separated_and_expired_rifts_cannot_arm() {
        let mut s = Rifts::default();
        let a = Rift::new((100_000., 100_000.), (1., 0.), 10);
        let b = Rift::new((100_000., 102_600.), (1., 0.), 11);
        let c = Rift::new((100_000., 100_000.), (0., 1.), 251);
        assert!(a.touches(b).is_none());
        s.plant(10, 94, vec![a], false);
        s.plant(11, 94, vec![b], false);
        assert_eq!(s.dormant.len(), 2);
        assert_eq!(s.plant(251, 94, vec![c], false), None);
    }

    #[test]
    fn ultimate_arms_three_and_falloff_stays_per_target() {
        let mut s = Rifts::default();
        let rifts = [(1., 0.), (0., 1.), (1., 1.)].map(|dir| Rift::new((10., 20.), dir, 1));
        assert_eq!(s.plant(1, 94, rifts.to_vec(), true), Some((10., 20.)));
        assert_eq!(s.bursts[0].rifts.len(), 3);
        assert_eq!(s.packet(5, 20, 100), Some(100));
        assert_eq!(s.packet(5, 30, 100), Some(60));
        assert_eq!(s.packet(5, 31, 100), None);
        assert_eq!(s.packet(6, 31, 100), Some(100));
        assert_eq!(s.packet(5, 80, 100), Some(100));
    }
}
