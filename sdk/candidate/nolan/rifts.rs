//! Ground rift geometry and exact-once activation.
use std::collections::BTreeMap;

pub(super) type Point = (f64, f64);
// The dormant sprite is a diamond, with its luminous tips offset from the atlas pivot.
// TFM2 uses 1,000 world units per art pixel at native scale.
const FOOTPRINT: [Point; 4] = [
    (-21_000., 0.),
    (4_000., -8_000.),
    (29_000., 0.),
    (4_000., 8_000.),
];
const CONTACT_EPSILON: f64 = 0.001;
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

    fn outline(self) -> [Point; 4] {
        let (cos, sin) = self.direction();
        FOOTPRINT.map(|(x, y)| (self.at.0 + x * cos - y * sin, self.at.1 + x * sin + y * cos))
    }

    pub fn touches(self, other: Self) -> Option<Point> {
        if crate::distance(self.at, other.at) > 58_000. {
            return None;
        }
        let footprint = self.outline();
        let other_footprint = other.outline();
        let mut overlap = footprint.to_vec();
        for (start, end) in edges(&other_footprint) {
            overlap = clip_to_edge(&overlap, start, end);
            if overlap.is_empty() {
                return None;
            }
        }

        // Prefer the actual crossing of the bright centerlines when it lies in both diamonds.
        let a = self.direction();
        let b = other.direction();
        let det = cross(a, b);
        if det.abs() > 1e-6 {
            let at = step(self.at, a, cross(sub(other.at, self.at), b) / det);
            if contains(&footprint, at) && contains(&other_footprint, at) {
                return Some(at);
            }
        }
        let middle = midpoint(self.at, other.at);
        if contains(&footprint, middle) && contains(&other_footprint, middle) {
            return Some(middle);
        }
        let sum = overlap
            .iter()
            .fold((0., 0.), |sum, p| (sum.0 + p.0, sum.1 + p.1));
        Some((sum.0 / overlap.len() as f64, sum.1 / overlap.len() as f64))
    }
}

fn edges(outline: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    outline
        .iter()
        .copied()
        .zip(outline.iter().copied().cycle().skip(1))
}

fn contains(outline: &[Point], point: Point) -> bool {
    edges(outline).all(|(a, b)| cross(sub(b, a), sub(point, a)) >= -CONTACT_EPSILON)
}

fn clip_to_edge(outline: &[Point], start: Point, end: Point) -> Vec<Point> {
    let direction = sub(end, start);
    let side = |point| cross(direction, sub(point, start));
    let mut clipped = Vec::with_capacity(outline.len() + 1);
    for (from, to) in edges(outline) {
        let from_side = side(from);
        let to_side = side(to);
        let from_inside = from_side >= -CONTACT_EPSILON;
        let to_inside = to_side >= -CONTACT_EPSILON;
        if from_inside != to_inside {
            let fraction = (from_side / (from_side - to_side)).clamp(0., 1.);
            clipped.push(step(from, sub(to, from), fraction));
        }
        if to_inside {
            clipped.push(to);
        }
    }
    clipped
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

    pub fn hit_recently(&self, victim: usize, now: usize) -> bool {
        self.hits
            .get(&victim)
            .is_some_and(|(start, count)| *count > 0 && now.saturating_sub(*start) < 60)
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
        let b = Rift::new((100_000., 116_001.), (1., 0.), 11);
        let c = Rift::new((100_000., 100_000.), (0., 1.), 251);
        assert!(a.touches(b).is_none());
        s.plant(10, 94, vec![a], false);
        s.plant(11, 94, vec![b], false);
        assert_eq!(s.dormant.len(), 2);
        assert_eq!(s.plant(251, 94, vec![c], false), None);
    }

    #[test]
    fn the_visible_sides_and_tips_can_touch_in_both_facings() {
        for direction in [(1., 0.), (-1., 0.)] {
            let rift = Rift::new((100_000., 100_000.), direction, 10);
            for offset in [(0., 0.), (0., 7_000.), (50_000., 0.)] {
                let other = Rift::new(step(rift.at, offset, 1.), direction, 11);
                let at = rift.touches(other).expect("the visible rifts touch");
                assert!(contains(&rift.outline(), at) && contains(&other.outline(), at));
            }
            assert!(rift
                .touches(Rift::new((150_001., 100_000.), direction, 11))
                .is_none());
        }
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
