use super::*;
use crate::distance;

pub(super) const RANGE: f64 = 72_000.;
const MARK_DURATION: usize = 240;
const SLOW: &str = "mlbb_harley_ring_slow";

pub(super) const fn basic(ad: usize, ap: usize) -> usize {
    40 + ad * 40 / 100 + ap * 45 / 100
}
pub(super) const fn impact(ap: usize) -> usize {
    85 + ap * 55 / 100
}
pub(super) fn burst(ap: usize, hp: usize) -> usize {
    65 + ap * 40 / 100 + (hp / 4).min(110)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Shot {
    Basic,
    Ring,
}

impl Shot {
    fn art(self) -> &'static str {
        match self {
            Self::Basic => "mlbb_harley_bolt",
            Self::Ring => "mlbb_harley_ring_flight",
        }
    }

    pub(super) fn contact(self) -> &'static str {
        match self {
            Self::Basic => "mlbb_heroes:mlbb_harley_bolt_contact",
            Self::Ring => "mlbb_heroes:mlbb_harley_ring_contact",
        }
    }

    fn is_basic(self) -> bool {
        self == Self::Basic
    }

    fn attack_type(self) -> AttackTypeV1 {
        if self.is_basic() {
            AttackTypeV1::BaseAttack
        } else {
            AttackTypeV1::Skill
        }
    }
}

struct Flight {
    kind: Shot,
    expires: usize,
    target: EntityKey,
    ad: usize,
    ap: usize,
}

#[derive(Clone, Copy)]
struct Mark {
    target: EntityKey,
    start: usize,
    ap: usize,
    hp: usize,
}

#[derive(Default)]
pub(super) struct Shots {
    flights: Vec<Flight>,
    mark: Option<Mark>,
}

impl Shots {
    pub(super) fn active(&self) -> bool {
        !self.flights.is_empty() || self.mark.is_some()
    }

    pub(super) fn combo(&self) -> (bool, Option<usize>) {
        (
            self.flights.iter().any(|flight| flight.kind == Shot::Ring),
            self.mark.map(|mark| mark.target.entity_id),
        )
    }

    pub(super) fn mark_start(&self, target: EntityKey, now: usize) -> Option<usize> {
        self.mark.filter(|mark| {
            mark.target == target && now >= mark.start && now <= mark.start + MARK_DURATION
        }).map(|mark| mark.start)
    }

    pub(super) fn record(&mut self, target: EntityKey, now: usize, loss: usize, start: usize) {
        if let Some(mark) = self
            .mark
            .as_mut()
            .filter(|mark| mark.target == target && mark.start == start
                && now >= mark.start && now <= mark.start + MARK_DURATION)
        {
            mark.hp = mark.hp.saturating_add(loss).min(440);
        }
    }
}

pub(super) fn spawn(sim: &mut StableSim<'_>, owner: usize, input: InputTargetV1, kind: Shot) {
    if input.kind != InputTargetKindV1::Target.code() {
        return;
    }
    let id = input.target_id;
    let Some(caster) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
        return;
    };
    let team = caster.team();
    let Some(target) = sim
        .get_entity(id)
        .filter(|e| enemy(e, team, kind.is_basic()))
    else {
        return;
    };
    if kind == Shot::Ring && !target.is_champion() {
        return;
    }
    let start = point(&caster);
    let end = point(&target);
    let from = direction(start, end).map_or(start, |d| {
        shift(start, d, (distance(start, end) * 0.8).min(9_000.))
    });
    let StatV1 {
        attack: ad,
        magic_power: ap,
        ..
    } = caster.stat();
    let owner_key = entity_key(sim, owner);
    let target_key = entity_key(sim, id);
    let expires = sim.tick() + 65;
    states()
        .entry(owner_key)
        .or_default()
        .shots
        .flights
        .push(Flight {
            kind,
            expires,
            target: target_key,
            ad,
            ap,
        });
    let launched = sim.spawn_projectile(
        kind.art(),
        kind.contact(),
        &ProjectileSpawnV1 {
            caster_id: owner,
            team,
            x: world_u64(from.0),
            y: world_u64(from.1),
            radius: if kind.is_basic() { 3_000 } else { 5_000 },
            speed: if kind.is_basic() { 8_000 } else { 7_000 },
            move_kind: ProjectileMoveKindV1::Target.code(),
            target_id: id,
            target_x: world_u64(end.0),
            target_y: world_u64(end.1),
            penetrate: false,
            attack_type: kind.attack_type().code(),
            casting_type: CastingTypeV1::Targeting.code(),
            casting_target: if kind.is_basic() {
                CastingTargetV1::Enemy
            } else {
                CastingTargetV1::EnemyChampion
            }
            .code(),
        },
    );
    if launched {
        match kind {
            Shot::Basic => combat_voice(sim, owner, "basic", "mlbb_gusion_sfx_attack", 4000, input),
            Shot::Ring => combat_voice(sim, owner, "ult", "mlbb_gusion_sfx_ult", 4004, input),
        }
        trace(sim, owner, format_args!("launch {kind:?} target={id}"));
    } else if let Some(state) = states().get_mut(&owner_key) {
        if let Some(index) = state
            .shots
            .flights
            .iter()
            .rposition(|flight| flight.kind == kind && flight.target == target_key)
        {
            state.shots.flights.remove(index);
        }
    }
}

impl StableEffectType for Shot {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let id = input.target_id;
        let (Some(actor), Some(target)) = (sim.get_entity(owner), sim.get_entity(id)) else {
            return;
        };
        if !actor.is_alive() || !enemy(&target, actor.team(), self.is_basic()) {
            return;
        }
        let at = point(&target);
        let structure = matches!(
            target.kind(),
            Some(EntityKindV1::Tower | EntityKindV1::Nexus)
        );
        let key = entity_key_ro(sim, owner);
        let target_key = entity_key_ro(sim, id);
        let now = sim.tick();
        let flight = {
            let mut guard = states();
            let Some(state) = guard.get_mut(&key) else {
                return;
            };
            let Some(index) = state.shots.flights.iter().position(|flight| {
                *self == flight.kind && target_key == flight.target && now < flight.expires
            }) else {
                return;
            };
            state.shots.flights.remove(index)
        };
        if self.is_basic() {
            let (ad, ap) = if structure {
                (flight.ad, 0)
            } else {
                (0, basic(flight.ad, flight.ap))
            };
            view(sim, owner, "mlbb_harley_contact", (at.0, at.1 - 9_000.));
            sound(sim, owner, "mlbb_harley_sfx_card_contact", 4006, pos(at));
            damage(sim, owner, id, ad, ap, AttackTypeV1::BaseAttack, true);
        } else {
            damage(
                sim,
                owner,
                id,
                0,
                impact(flight.ap),
                AttackTypeV1::Skill,
                false,
            );
            if !sim.get_entity(id).is_some_and(|e| e.is_alive())
                || !sim.get_entity(owner).is_some_and(|e| e.is_alive())
            {
                return;
            }
            if let Some(state) = states().get_mut(&key) {
                state.shots.mark = Some(Mark {
                    target: target_key,
                    start: now,
                    ap: flight.ap,
                    hp: 0,
                });
            }
            slow(sim, id, 30, 45);
            view(sim, owner, "mlbb_harley_ring_attached_0", at);
            trace(
                sim,
                owner,
                format_args!("ring_mark target={id} ends={}", now + MARK_DURATION),
            );
        }
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (
            0,
            if self.is_basic() {
                basic(stat.attack, stat.magic_power)
            } else {
                impact(stat.magic_power)
            },
        )
    }
}

fn slow(sim: &mut StableSim<'_>, victim: usize, amount: i32, duration: usize) {
    let mut debuff = BuffV1::timed(SLOW, duration);
    debuff.move_speed_mult = -amount;
    sim.entity_remove_buff(victim, SLOW);
    sim.add_buff(victim, &debuff);
}

pub(super) fn update(sim: &mut StableSim<'_>, owner: usize, team: usize, key: EntityKey) {
    let now = sim.tick();
    let mark = {
        let mut guard = states();
        let Some(state) = guard.get_mut(&key) else {
            return;
        };
        state.shots.flights.retain(|flight| now < flight.expires);
        state.shots.mark
    };
    let Some(mark) = mark else { return };
    let id = mark.target.entity_id;
    let victim = sim
        .get_entity(id)
        .filter(|victim| victim.is_alive() && entity_key_ro(sim, id) == mark.target);
    let age = now.saturating_sub(mark.start);
    if age >= MARK_DURATION || victim.is_none() {
        if let Some(state) = states().get_mut(&key) {
            state.shots.mark = None;
        }
    }
    let Some(victim) = victim else { return };
    let at = point(&victim);
    if age >= MARK_DURATION {
        if sim.is_visible(team, id) {
            view(sim, owner, "mlbb_harley_detonation", at);
            sound(sim, owner, "mlbb_gusion_sfx_s2_recall", 4005, pos(at));
        }
        trace(
            sim,
            owner,
            format_args!("ring_burst target={id} bank={}", mark.hp),
        );
        damage(
            sim,
            owner,
            id,
            0,
            burst(mark.ap, mark.hp),
            AttackTypeV1::Skill,
            false,
        );
    } else {
        if age == 45 {
            slow(sim, id, 15, 45);
        }
        if age > 0 && age % 3 == 0 && sim.is_visible(team, id) {
            if age % 60 == 0 {
                sound(sim, owner, "mlbb_harley_sfx_ring_pulse", 4007, pos(at));
            }
            view(
                sim,
                owner,
                &format!("mlbb_harley_ring_attached_{}", (age / 6) % 6),
                at,
            );
        }
    }
}
