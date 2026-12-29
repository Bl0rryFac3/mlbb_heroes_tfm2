// All deadlines use host ticks. A cast earns at most one point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    Basic,
    Thrust,
    Dash,
    Pulse,
    Wrath,
}
use Act::*;
#[derive(Default, Debug)]
pub(super) struct Reserve {
    pub points: usize,
    pub expires: usize,
    pub pulse_at: usize,
    pub crystal: usize,
    decay: usize,
    frac: usize,
    heal_frac: usize,
}
impl Reserve {
    pub fn live(&self, t: usize) -> usize {
        if t < self.expires {
            self.points
        } else {
            0
        }
    }
    pub fn permit(&self, skill: Act, t: usize, learned: bool) -> bool {
        match skill {
            Pulse => learned && self.live(t) > 0 && t >= self.pulse_at,
            Wrath => learned && self.live(t) >= 3,
            _ => true,
        }
    }
    pub fn pay(&mut self, skill: Act, t: usize, learned: bool) -> bool {
        if !self.permit(skill, t, learned) {
            return false;
        }
        match skill {
            Wrath => self.points -= 3,
            Pulse => {
                self.points -= 1;
                self.pulse_at = t + 480
            }
            _ => {}
        }
        true
    }
    fn delay(&mut self, t: usize) {
        self.decay = t + 300;
        self.frac = 0
    }
    pub fn gain(&mut self, t: usize) {
        self.points = (self.live(t) + 1).min(4);
        self.expires = t + 300;
        self.delay(t)
    }
    pub fn loss(&mut self, t: usize, n: usize, missing: usize) {
        if n > 0 {
            self.crystal = (self.crystal + n).min(missing);
            self.delay(t)
        }
    }
    pub fn tick(&mut self, t: usize, hp: usize, max: usize) {
        self.points = self.live(t);
        self.crystal = self.crystal.min(max.saturating_sub(hp));
        if self.crystal == 0 {
            self.heal_frac = 0;
            self.frac = 0
        } else if t >= self.decay {
            self.frac += max;
            self.crystal = self.crystal.saturating_sub(self.frac / 600);
            self.frac %= 600;
        }
    }
    pub fn redeem(&mut self, weighted: usize, missing: usize) -> usize {
        self.crystal = self.crystal.min(missing);
        if self.crystal == 0 {
            return 0;
        }
        let sum = self.heal_frac + weighted;
        let n = (sum / 100).min(self.crystal);
        self.crystal -= n;
        self.heal_frac = if self.crystal == 0 { 0 } else { sum % 100 };
        n
    }
}
pub fn refund(cd: usize) -> usize {
    cd * 3 / 4
}
pub fn raw_slam(e: usize, center: bool) -> usize {
    let base = 145 + e * 32 / 100;
    if center {
        base * 175 / 100
    } else {
        base
    }
}
pub fn wrath(e: usize, center: bool, level: usize, epic: bool) -> usize {
    raw_slam(e, center).min(if epic {
        300
    } else {
        460 + 14 * level.saturating_sub(1)
    })
}
pub fn sector(dist: f64, dot: f64) -> Option<bool> {
    if dist > 45000. || dot < dist * 40f64.to_radians().cos() {
        None
    } else {
        Some(dot >= dist * 13f64.to_radians().cos())
    }
}
pub fn confirmed(before: usize, after: usize, ceiling: usize) -> usize {
    before.saturating_sub(after).min(ceiling)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn point_loop() {
        let mut a = Reserve::default();
        assert!(!a.pay(Pulse, 0, true));
        a.gain(16);
        a.gain(72);
        assert!(!a.pay(Wrath, 100, true));
        assert!(!a.pay(Pulse, 114, false));
        assert!(a.pay(Pulse, 114, true));
        a.gain(126);
        assert_eq!(a.points, 2);
        assert!(!a.pay(Pulse, 127, true));
        let ready = 420 - refund(420 - 126);
        assert_eq!(ready, 200);
        a.gain(ready + 12);
        assert!(a.pay(Wrath, 230, true));
        assert!(!a.pay(Wrath, 230, true));
        a.gain(272);
        assert_eq!(a.live(272), 1);
        assert_eq!(a.pulse_at, 594);
        assert_eq!(a.live(572), 0);
    }
    #[test]
    fn no_payment_on_unlearned_slot_or_expired_points() {
        let mut a = Reserve::default();
        for t in 1..=6 {
            a.gain(t)
        }
        assert_eq!(a.points, 4);
        assert!(!a.pay(Wrath, 305, false));
        assert_eq!(a.live(305), 4);
        assert_eq!(a.live(306), 0);
        assert!(!a.pay(Wrath, 307, true));
        a.gain(432);
        assert_eq!(a.points, 1)
    }
    #[test]
    fn independent_and_miss() {
        let mut a = Reserve::default();
        let mut b = Reserve::default();
        a.gain(1);
        b.gain(2);
        assert!(a.pay(Pulse, 3, true));
        assert!(b.pay(Pulse, 4, true));
        assert_eq!(a.points, 0);
        a.gain(482);
        assert!(!a.pay(Pulse, 482, true));
        assert!(a.pay(Pulse, 483, true));
    }
    #[test]
    fn healing_and_decay() {
        let mut a = Reserve::default();
        a.loss(0, 400, 300);
        assert_eq!(a.redeem(100 * 20, 300), 20);
        assert_eq!(a.redeem(200 * 40, 280), 80);
        a.gain(50);
        for t in 1..350 {
            a.tick(t, 800, 1000)
        }
        assert_eq!(a.crystal, 200);
        for t in 350..410 {
            a.tick(t, 800, 1000)
        }
        assert_eq!(a.crystal, 100);
        a.tick(410, 1000, 1000);
        assert_eq!(a.crystal, 0)
    }
    #[test]
    fn damage_witness() {
        assert_eq!(confirmed(87, 0, 120), 87);
        assert_eq!(confirmed(330, 290, 0), 0);
        assert_eq!(confirmed(230, 250, 100), 0);
        assert_eq!(confirmed(450, 300, 30), 30)
    }
    #[test]
    fn center_and_wing() {
        assert_eq!(sector(45000., 45000.), Some(true));
        assert_eq!(sector(20000., 17000.), Some(false));
        assert_eq!(sector(45001., 45001.), None);
        assert_eq!(sector(9000., -9000.), None);
        assert_eq!(wrath(300, true, 1, false), 421);
        assert_eq!(wrath(300, false, 1, false), 241);
        assert_eq!(wrath(600, true, 1, false), 460);
        assert_eq!(wrath(600, true, 11, true), 300)
    }
}
