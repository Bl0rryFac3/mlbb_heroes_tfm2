//! A public-SDK effect producer can adopt this crate without linking the hero DLL.
//! The group is read from each actor, so there is no cross-match registry.
//! Re-create the source at impact and check each hit separately.
use mod_api_stable::{AttackTypeV1, BuffV1, CcV1, DamageTypeV1, StableSim};
pub const PREFIX: &str = "mlbb_yin_duel_";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Outside,
    Duel(usize),
    Invalid,
}
impl Group {
    fn add(self, name: &str, ticks: usize) -> Self {
        if ticks == 0 {
            return self;
        }
        let Some(t) = name.strip_prefix(PREFIX) else {
            return self;
        };
        if t.is_empty() || !t.bytes().all(|c| c.is_ascii_digit()) {
            return Group::Invalid;
        }
        let Ok(id) = t.parse() else {
            return Group::Invalid;
        };
        match self {
            Group::Outside => Group::Duel(id),
            Group::Duel(i) if i == id => self,
            _ => Group::Invalid,
        }
    }
    pub fn matches(self, other: Group) -> bool {
        self != Self::Invalid && self == other
    }
}
pub fn group(s: &StableSim, id: usize) -> Group {
    let Some(e) = s.get_entity(id) else {
        return Group::Invalid;
    };
    let mut seen = Group::Outside;
    for j in 0..e.buff_count() {
        let Some(b) = e.buff_at(j) else {
            return Group::Invalid;
        };
        seen = seen.add(b.name(), b.duration_tick);
    }
    seen
}
pub fn allowed(s: &StableSim, source: usize, recipient: usize) -> bool {
    group(s, source).matches(group(s, recipient))
}
/// A summon is a distinct body. A master in the Domain must not operate
/// through an outside body even against a target outside.
pub fn summon_allowed(s: &StableSim, owner: usize, body: usize, target: usize) -> bool {
    allowed(s, owner, body) && allowed(s, body, target)
}
/// Every public mutation below requires explicit source attribution. There is
/// deliberately no raw Sim access or DerefMut on this capability.
pub struct Source<'a, 'host> {
    sim: &'a mut StableSim<'host>,
    actor: usize,
    owner: Option<usize>,
}
impl<'a, 'host> Source<'a, 'host> {
    pub fn new(sim: &'a mut StableSim<'host>, actor: usize) -> Self {
        Self {
            sim,
            actor,
            owner: None,
        }
    }
    pub fn summon(sim: &'a mut StableSim<'host>, owner: usize, body: usize) -> Self {
        Self {
            sim,
            actor: body,
            owner: Some(owner),
        }
    }
    pub fn permits(&self, to: usize) -> bool {
        match self.owner {
            Some(owner) => summon_allowed(self.sim, owner, self.actor, to),
            None => allowed(self.sim, self.actor, to),
        }
    }
    // 'true' means submitted to the host, not that a particular amount landed.
    pub fn damage(&mut self, to: usize, ad: usize, ap: usize, kind: AttackTypeV1) -> bool {
        if !self.permits(to) {
            return false;
        }
        self.sim.deal_damage(self.actor, to, ad, ap, kind);
        true
    }
    pub fn raw(&mut self, to: usize, ad: usize, ap: usize, kind: AttackTypeV1) -> bool {
        if !self.permits(to) {
            return false;
        }
        self.sim.deal_damage_raw(self.actor, to, ad, ap, kind);
        true
    }
    pub fn typed(&mut self, to: usize, n: usize, ty: DamageTypeV1, kind: AttackTypeV1) -> bool {
        self.permits(to) && self.sim.deal_damage_typed(self.actor, to, n, ty, kind)
    }
    pub fn heal(&mut self, to: usize, n: usize) -> bool {
        if !self.permits(to) {
            return false;
        }
        self.sim.heal(self.actor, to, n);
        true
    }
    pub fn cc(&mut self, to: usize, c: &CcV1) -> bool {
        if !self.permits(to) {
            return false;
        }
        self.sim.apply_cc(to, c);
        true
    }
    pub fn buff(&mut self, to: usize, b: &BuffV1) -> bool {
        if !self.permits(to) || b.name().starts_with(PREFIX) {
            return false;
        }
        self.sim.add_buff(to, b);
        true
    }
}
#[cfg(test)]
mod tests {
    use super::Group::*;
    #[test]
    fn both_directions() {
        for i in 0..100 {
            assert!(!Outside.matches(Duel(i)));
            assert!(!Duel(i).matches(Outside))
        }
    }
    #[test]
    fn independent_groups() {
        for i in 0..8 {
            for j in 0..8 {
                assert_eq!(Duel(i).matches(Duel(j)), i == j)
            }
        }
    }
    #[test]
    fn invalid_denies_even_invalid() {
        for g in [Invalid, Outside, Duel(0)] {
            assert!(!g.matches(Invalid));
            assert!(!Invalid.matches(g));
        }
    }
    #[test]
    fn expiry_and_duplicates() {
        let d = "mlbb_yin_duel_12";
        assert!(Outside.matches(Outside.add(d, 0)));
        assert_eq!(Outside.add(d, 480).add(d, 1), Duel(12));
        assert_eq!(Duel(2).add(d, 1), Invalid);
    }
    #[test]
    fn names_and_ticks() {
        assert_eq!(Outside.add("other_12", 31), Outside);
        assert_eq!(Outside.add("mlbb_yin_duel_0", 2), Duel(0));
        assert_eq!(Outside.add("mlbb_yin_duel_x", 3), Invalid);
        assert_eq!(Outside.add("mlbb_yin_duel_+1", 3), Invalid);
    }
}
