pub(super) fn dist(a: (u64, u64), b: (u64, u64)) -> f64 {
    (a.0.abs_diff(b.0) as f64).hypot(a.1.abs_diff(b.1) as f64)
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
pub(super) fn heading(d: Dir) -> i32 {
    ((d.1.atan2(d.0) * 16. / std::f64::consts::PI).round() as i32).rem_euclid(32)
}
pub(super) const PULSES: [usize; 6] = [10, 30, 50, 70, 90, 110];
pub(super) fn tier(path: usize) -> usize {
    (path / 25000).min(8)
}
pub(super) fn pulse(level: usize, ap: usize) -> usize {
    8 + level.saturating_sub(1) + ap * 12 / 100
}
pub(super) fn collapse(level: usize, ap: usize, h: usize, hero: bool) -> usize {
    52 + 3 * level.saturating_sub(1)
        + ap * 45 / 100
        + (h * 4 / 100).min(if hero { usize::MAX } else { 60 })
}
pub(super) fn shatter(level: usize, ap: usize, h: usize, path: usize) -> usize {
    (62 + 4 * level.saturating_sub(1) + ap * 55 / 100 + h * 5 / 100) * (100 + 15 * tier(path)) / 100
}
pub(super) fn haste(age: usize) -> i32 {
    80 - (age.min(119) * 50 / 119) as i32
}
pub(super) fn width(age: usize) -> f64 {
    12000. + age.min(20) as f64 * 1700.
}
/// First entry of an oriented segment into a circle, measured along the segment.
pub(super) fn entry(a: Point, d: Dir, len: f64, p: Point, r: f64) -> Option<f64> {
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
pub(super) fn wave(a: Point, d: Dir, age: usize, p: Point, r: f64) -> bool {
    let (x, y) = (p.0 as f64 - a.0 as f64, p.1 as f64 - a.1 as f64);
    let n = x * d.0 + y * d.1;
    let h = (x * d.1 - y * d.0).abs();
    let front = age as f64 * 7250.;
    n + r >= front - 7250. && n - r <= front && h <= width(age) + r
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn meteor() {
        assert_eq!(PULSES.map(|t| t + 20), [30, 50, 70, 90, 110, 130]);
        assert_eq!(pulse(5, 92), 23);
        assert_eq!(collapse(5, 92, 1140, true), 150);
        assert_eq!(collapse(1, 0, 99999, false), 112);
    }
    #[test]
    fn maximum() {
        assert_eq!(tier(24999), 0);
        for n in 1..=8 {
            assert_eq!(tier(25000 * n), n)
        }
        assert_eq!(tier(300000), 8);
        assert_eq!(shatter(5, 92, 1140, 200000), 407);
        assert_eq!(shatter(5, 92, 1140, 125000), 323);
    }
    #[test]
    fn first_entry() {
        let a = (100000, 100000);
        let d = (1., 0.);
        assert_eq!(entry(a, d, 6000., (110000, 100000), 5000.), Some(5000.));
        assert_eq!(entry(a, d, 6000., (110000, 100000), 3999.), None);
        assert_eq!(entry(a, d, 6000., (92000, 100000), 5000.), None);
        assert_eq!(entry(a, d, 6000., a, 5000.), Some(0.));
    }
    #[test]
    fn edge() {
        for radius in [10000., 15000., 20000., 25000.] {
            assert_eq!(
                entry((0, 0), (1., 0.), 6000., (3000, 20000), radius + 3500.).is_some(),
                radius >= 20000.
            )
        }
    }
    #[test]
    fn expands() {
        assert_eq!(width(0), 12000.);
        assert_eq!(width(20), 46000.);
        assert!(wave((0, 0), (1., 0.), 20, (145000, 46000), 0.));
        assert!(!wave((0, 0), (1., 0.), 20, (120000, 0), 0.));
        assert!(wave((150000, 0), (-1., 0.), 20, (5000, 46000), 0.))
    }
    #[test]
    fn speed() {
        assert_eq!(haste(0), 80);
        assert_eq!(haste(119), 30);
        assert!((1..120).all(|n| haste(n) <= haste(n - 1)));
    }
}

pub(super) fn effective_radius(radius: usize, marked: bool) -> f64 {
    radius as f64 * if marked { 2.5 } else { 1.0 }
}
