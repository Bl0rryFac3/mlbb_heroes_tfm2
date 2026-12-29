//! Opt-in pair isolation for MLBB Heroes. Restricted to the public sim ABI.
//! Named timed markers belong to the simulation. Two simultaneous pairs must
//! never become legal targets for one another. No process-wide actor IDs.
use mod_api_stable::*;
use yin_group::{group, Group, PREFIX};
fn token(s: &StableSim, id: usize) -> Option<usize> {
    match group(s, id) {
        Group::Duel(k) => Some(k),
        _ => None,
    }
}
pub fn leave(s: &mut StableSim, id: usize) {
    if let Some(t) = token(s, id) {
        s.entity_remove_buff(id, &format!("{PREFIX}{t}"));
    }
}
pub fn begin(s: &mut StableSim, a: usize, b: usize, ttl: usize) -> bool {
    if ttl == 0
        || a == b
        || [a, b].into_iter().any(|i| {
            token(s, i).is_some()
                || !s
                    .get_entity(i)
                    .is_some_and(|e| e.is_alive() && e.is_champion())
        })
    {
        return false;
    }
    let key = a.min(b);
    let marker = BuffV1::timed(&format!("{PREFIX}{key}"), ttl);
    for id in [a, b] {
        s.add_buff(id, &marker);
    }
    if token(s, a) == Some(key) && token(s, b) == Some(key) {
        return true;
    }
    leave(s, a);
    leave(s, b);
    false
}
pub fn allow(s: &StableSim, a: usize, b: usize, _why: &str) -> bool {
    if a == b {
        return true;
    }
    yin_group::allowed(s, a, b)
}
pub fn inside(s: &StableSim, id: usize) -> bool {
    token(s, id).is_some()
}
pub fn can_summon(s: &StableSim, id: usize) -> bool {
    if !inside(s, id) {
        return true;
    }
    false
}
pub fn summon(s: &StableSim, owner: usize, unit: usize, victim: usize) -> bool {
    allow(s, owner, unit, "owner_body") && allow(s, unit, victim, "body_victim")
}

// The stable ABI has no veto callback. Route only our own invocations.
pub(crate) trait DomainOps {
    fn checked_apply_cc(&mut self, owner: usize, target: usize, cc: &CcV1) -> ();
    fn checked_heal(&mut self, owner: usize, target: usize, amount: usize) -> ();
    fn checked_deal_damage(
        &mut self,
        owner: usize,
        target: usize,
        ad: usize,
        ap: usize,
        ty: AttackTypeV1,
    ) -> ();
    fn checked_deal_damage_typed(
        &mut self,
        owner: usize,
        target: usize,
        amount: usize,
        kind: DamageTypeV1,
        ty: AttackTypeV1,
    ) -> bool;
    fn checked_entity_banish(
        &mut self,
        owner: usize,
        target: usize,
        n: usize,
        lock: &str,
        end: &str,
    ) -> bool;
    fn checked_entity_grab(
        &mut self,
        owner: usize,
        target: usize,
        speed: usize,
        ticks: usize,
    ) -> bool;
    fn checked_entity_pull(
        &mut self,
        owner: usize,
        target: usize,
        speed: usize,
        ticks: usize,
    ) -> bool;
    fn checked_entity_knockback(
        &mut self,
        owner: usize,
        target: usize,
        speed: usize,
        ticks: usize,
    ) -> bool;
}
impl DomainOps for StableSim<'_> {
    fn checked_apply_cc(&mut self, owner: usize, target: usize, cc: &CcV1) -> () {
        if allow(self, owner, target, "apply_cc") {
            self.apply_cc(target, cc)
        }
    }
    fn checked_heal(&mut self, owner: usize, target: usize, amount: usize) -> () {
        if allow(self, owner, target, "heal") {
            self.heal(owner, target, amount)
        }
    }
    fn checked_deal_damage(
        &mut self,
        owner: usize,
        target: usize,
        ad: usize,
        ap: usize,
        ty: AttackTypeV1,
    ) -> () {
        if allow(self, owner, target, "deal_damage") {
            self.deal_damage(owner, target, ad, ap, ty)
        }
    }
    fn checked_deal_damage_typed(
        &mut self,
        owner: usize,
        target: usize,
        amount: usize,
        kind: DamageTypeV1,
        ty: AttackTypeV1,
    ) -> bool {
        if allow(self, owner, target, "deal_damage_typed") {
            self.deal_damage_typed(owner, target, amount, kind, ty)
        } else {
            false
        }
    }
    fn checked_entity_banish(
        &mut self,
        owner: usize,
        target: usize,
        n: usize,
        lock: &str,
        end: &str,
    ) -> bool {
        if allow(self, owner, target, "entity_banish") {
            self.entity_banish(owner, target, n, lock, end)
        } else {
            false
        }
    }
    fn checked_entity_grab(
        &mut self,
        owner: usize,
        target: usize,
        speed: usize,
        ticks: usize,
    ) -> bool {
        if allow(self, owner, target, "entity_grab") {
            self.entity_grab(owner, target, speed, ticks)
        } else {
            false
        }
    }
    fn checked_entity_pull(
        &mut self,
        owner: usize,
        target: usize,
        speed: usize,
        ticks: usize,
    ) -> bool {
        if allow(self, owner, target, "entity_pull") {
            self.entity_pull(owner, target, speed, ticks)
        } else {
            false
        }
    }
    fn checked_entity_knockback(
        &mut self,
        owner: usize,
        target: usize,
        speed: usize,
        ticks: usize,
    ) -> bool {
        if allow(self, owner, target, "entity_knockback") {
            self.entity_knockback(owner, target, speed, ticks)
        } else {
            false
        }
    }
}
