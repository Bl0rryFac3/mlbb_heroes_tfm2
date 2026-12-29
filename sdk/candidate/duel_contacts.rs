//! Public StableEffectType composition. Check targeted work again at resolution,
//! since a projectile or queued cast can predate an eight-second duel.
//! Positional/area effects still run. Their individual hits need a separate check.
use crate::domain::allow;
use mod_api_stable::*;
pub(crate) struct Grouped<'a>(&'a mut StableMod);
pub(crate) trait Scoped {
    fn scoped(&mut self) -> Grouped<'_>;
}
impl Scoped for StableMod {
    fn scoped(&mut self) -> Grouped<'_> {
        Grouped(self)
    }
}
impl Grouped<'_> {
    pub(crate) fn add_native_effect(self, name: impl Into<String>, effect: impl StableEffectType) {
        self.0.add_native_effect(name, ScopedEffect(effect));
    }
}
struct ScopedEffect<T>(T);
impl<T: StableEffectType> StableEffectType for ScopedEffect<T> {
    fn apply(&self, s: &mut StableSim, rng: u64, c: usize, i: InputTargetV1) {
        if i.kind == InputTargetKindV1::Target.code() && !allow(s, c, i.target_id, "callback") {
            return;
        }
        self.0.apply(s, rng, c, i);
    }
    fn expected_damage(&self, x: &StatV1) -> (usize, usize) {
        self.0.expected_damage(x)
    }
    fn expected_heal(&self, x: &StatV1) -> usize {
        self.0.expected_heal(x)
    }
    fn expected_shield(&self, x: &StatV1) -> usize {
        self.0.expected_shield(x)
    }
    fn expected_cc_time(&self) -> Option<usize> {
        self.0.expected_cc_time()
    }
    fn expected_buff(&self, x: &StatV1) -> Option<BuffV1> {
        self.0.expected_buff(x)
    }
    fn expected_move_distance(&self) -> Option<(usize, u64)> {
        self.0.expected_move_distance()
    }
    fn expected_rush_effect(&self) -> bool {
        self.0.expected_rush_effect()
    }
    fn auto_target(&self) -> bool {
        self.0.auto_target()
    }
    fn on_caster(&self) -> bool {
        self.0.on_caster()
    }
    fn can_move(&self) -> bool {
        self.0.can_move()
    }
    fn linear_move_speed(&self) -> Option<usize> {
        self.0.linear_move_speed()
    }
    fn may_adjust_range(&self) -> bool {
        self.0.may_adjust_range()
    }
    fn range_adjust(&self, a: &StableEntityView, b: &StableEntityView) -> u64 {
        self.0.range_adjust(a, b)
    }
    fn may_bonus_range(&self) -> bool {
        self.0.may_bonus_range()
    }
    fn range_bonus(&self, a: &StableEntityView) -> u64 {
        self.0.range_bonus(a)
    }
}
struct Hit(bool, AttackTypeV1, usize, usize);
impl StableEffectType for Hit {
    fn apply(&self, s: &mut StableSim, _: u64, c: usize, i: InputTargetV1) {
        if i.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let t = i.target_id;
        if !allow(s, c, t, "data_hit") {
            return;
        }
        let Some(stat) = s.get_entity(c).map(|e| e.stat()) else {
            return;
        };
        if !s.get_entity(t).is_some_and(|e| e.is_alive()) {
            return;
        }
        let (ad, ap) = self.expected_damage(&stat);
        s.deal_damage(c, t, ad, ap, self.1)
    }
    fn expected_damage(&self, x: &StatV1) -> (usize, usize) {
        if self.0 {
            (self.2 + x.attack * self.3 / 100, 0)
        } else {
            (0, self.2 + x.magic_power * self.3 / 100)
        }
    }
}
include!("duel_hits.rs");
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_components_preserved() {
        let x = StatV1 {
            attack: 123,
            magic_power: 99,
            ..Default::default()
        };
        assert_eq!(
            Hit(true, AttackTypeV1::BaseAttack, 0, 100).expected_damage(&x),
            (123, 0)
        );
        assert_eq!(
            Hit(false, AttackTypeV1::Skill, 55, 50).expected_damage(&x),
            (0, 104)
        );
    }
}
