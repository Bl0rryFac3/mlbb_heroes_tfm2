//! Harley's four native actions and simulation-scoped combat state.
mod cards;
mod escape;
mod shots;

use crate::{audio, entity_key, entity_key_ro, world_u64, EntityKey};
use mod_api_stable::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

type Point = (f64, f64);
const ID: &str = "mlbb_harley";
const SWIFT: &str = "mlbb_harley_magic_master_speed";
const EXPOSED: &str = "mlbb_harley_magic_master_resist";

#[derive(Default)]
struct State {
    escape: escape::Escape,
    shots: shots::Shots,
    cards: cards::Cards,
    pending_hits: Vec<PendingHit>,
    updated: Option<usize>,
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Mutex::default);
struct Packet {
    target: EntityKey,
    ceiling: Option<usize>,
}

/// An observation, never another damage request. Only a host callback made
/// inside our native packet's scope can authorize deferred credit.
struct PendingHit {
    target: EntityKey,
    tick: usize,
    hp: usize,
    ceiling: usize,
    mark_start: Option<usize>,
}

const HIT_CONFIRM_TICKS: usize = 2;
const MAX_PENDING_HITS: usize = 32;

static PACKETS: LazyLock<Mutex<HashMap<EntityKey, Packet>>> = LazyLock::new(Mutex::default);
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_HARLEY_TRACE").is_some());

fn states() -> std::sync::MutexGuard<'static, HashMap<EntityKey, State>> {
    STATES.lock().unwrap_or_else(|e| e.into_inner())
}

fn packets() -> std::sync::MutexGuard<'static, HashMap<EntityKey, Packet>> {
    PACKETS.lock().unwrap_or_else(|e| e.into_inner())
}

fn trace(sim: &StableSim<'_>, owner: usize, event: std::fmt::Arguments<'_>) {
    if *TRACE {
        crate::wlog(format!("HARLEY tick={} caster={owner} {event}", sim.tick()));
    }
}

fn point(entity: &StableEntity<'_, '_>) -> Point {
    let (x, y) = entity.pos();
    (x as f64, y as f64)
}

fn shift(p: Point, direction: Point, distance: f64) -> Point {
    (p.0 + direction.0 * distance, p.1 + direction.1 * distance)
}

fn direction(from: Point, to: Point) -> Option<Point> {
    let (x, y) = (to.0 - from.0, to.1 - from.1);
    let len = x.hypot(y);
    (len > 1.).then(|| (x / len, y / len))
}

fn aim(sim: &StableSim<'_>, at: Point, input: InputTargetV1) -> Option<Point> {
    match InputTargetKindV1::from_code(input.kind)? {
        InputTargetKindV1::Target => direction(at, point(&sim.get_entity(input.target_id)?)),
        InputTargetKindV1::Pos => direction(at, (input.x as f64, input.y as f64)),
        InputTargetKindV1::Dir => direction((0., 0.), (input.dir_x as f64, input.dir_y as f64)),
        _ => None,
    }
}

fn organic(kind: EntityKindV1) -> bool {
    matches!(
        kind,
        EntityKindV1::Champion
            | EntityKindV1::Minion
            | EntityKindV1::Jungle
            | EntityKindV1::Epic
            | EntityKindV1::Serpen
            | EntityKindV1::Summon
    )
}

fn enemy(e: &StableEntity<'_, '_>, team: usize, allow_structure: bool) -> bool {
    let Some(kind) = e.kind() else { return false };
    let structure = matches!(kind, EntityKindV1::Tower | EntityKindV1::Nexus);
    e.team() != team
        && e.is_alive()
        && (e.is_targetable() || allow_structure && structure)
        && (organic(kind) || allow_structure && structure)
}

fn pos(at: Point) -> InputTargetV1 {
    InputTargetV1::pos(world_u64(at.0), world_u64(at.1))
}

fn art_visible(sim: &StableSim<'_>) -> bool {
    !matches!(
        sim.sim_origin()
            .and_then(|origin| SimOriginKindV1::from_code(origin.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    )
}

fn view(sim: &mut StableSim<'_>, owner: usize, name: &str, at: Point) {
    if art_visible(sim) {
        sim.play_view_effect(name, owner, &pos(at), 0, 0, 0);
    }
}

fn sound(sim: &mut StableSim<'_>, owner: usize, name: &str, cue: usize, input: InputTargetV1) {
    if audio::voice_in_visible_match(sim) {
        audio::play_throttled_sfx(sim, owner, name, cue, &input);
    }
}

fn combat_voice(sim: &mut StableSim<'_>, owner: usize, slot: &str, fallback: &str, cue: usize, input: InputTargetV1) {
    if !audio::voice_in_visible_match(sim) { return; }
    let name = format!("{ID}_voice_{slot}");
    let played = if slot == "ult" { audio::play_priority_voice(sim, owner, &name) }
                 else { audio::play_voice(sim, owner, &name) };
    if !played { sound(sim, owner, fallback, cue, input); }
}

fn confirmed_hp_loss(before: usize, after: usize, ceiling: usize) -> usize {
    before.saturating_sub(after).min(ceiling)
}

/// This scope surrounds only the native packet for this one attack. HP can
/// become visible after the callback returns; never resend the packet.
fn damage(
    sim: &mut StableSim<'_>,
    owner: usize,
    victim: usize,
    ad: usize,
    ap: usize,
    kind: AttackTypeV1,
    bank: bool,
) {
    let Some(target) = sim.get_entity(victim).filter(|target| target.is_alive()) else {
        return;
    };
    let key = entity_key_ro(sim, victim);
    let hp = target.hp().0;
    let shield = target.shield();
    let organic = target.kind().is_some_and(organic);
    let owner_key = entity_key_ro(sim, owner);
    let now = sim.tick();
    let mark_start = if bank {
        states().get(&owner_key).and_then(|s| s.shots.mark_start(key, now))
    } else {
        None
    };
    let previous = if organic {
        packets().insert(
            owner_key,
            Packet {
                target: key,
                ceiling: None,
            },
        )
    } else {
        None
    };
    sim.checked_deal_damage(owner, victim, ad, ap, kind);
    let witness = if organic {
        let mut guard = packets();
        let witness = guard.remove(&owner_key).and_then(|receipt| receipt.ceiling);
        if let Some(previous) = previous {
            guard.insert(owner_key, previous);
        }
        witness
    } else {
        None
    };
    let ceiling = witness.unwrap_or_else(|| (ad + ap).saturating_sub(shield));
    let Some(target) = sim
        .get_entity(victim)
        .filter(|_| entity_key_ro(sim, victim) == key)
    else {
        return;
    };
    let loss = confirmed_hp_loss(hp, target.hp().0, ceiling);
    trace(
        sim,
        owner,
        format_args!(
            "packet target={victim} raw={} hp_loss={loss} bank_eligible={bank}",
            ad + ap
        ),
    );
    if !organic {
        return;
    }
    if loss == 0 {
        if let Some(ceiling) = witness.filter(|&ceiling| ceiling > 0) {
            let mut guard = states();
            let pending = &mut guard.entry(owner_key).or_default().pending_hits;
            pending.retain(|hit| now.saturating_sub(hit.tick) <= HIT_CONFIRM_TICKS);
            if pending.len() == MAX_PENDING_HITS {
                pending.remove(0);
            }
            pending.push(PendingHit { target: key, tick: now, hp, ceiling, mark_start });
        } else {
            trace(sim, owner, format_args!("unconfirmed target={victim} scoped_witness={witness:?}; no deferred credit"));
        }
        return;
    }
    if let Some(state) = states().get_mut(&owner_key) {
        // An immediately confirmed packet must not leave its HP interval
        // available to an older deferred observation of this target.
        let floor = hp.saturating_sub(loss);
        for pending in state.pending_hits.iter_mut().filter(|hit| hit.target == key) {
            let overlap = pending.hp.min(hp).saturating_sub(floor).min(loss);
            pending.hp = pending.hp.saturating_sub(overlap);
        }
        if let Some(mark_start) = mark_start {
            state.shots.record(key, now, loss, mark_start);
        }
    }
    award_passive(sim, owner, victim);
}

fn award_passive(sim: &mut StableSim<'_>, owner: usize, victim: usize) {
    if sim.get_entity(owner).is_some_and(|e| e.is_alive()) {
        let mut buff = BuffV1::timed(SWIFT, 180);
        buff.attack_speed_mult = 5;
        sim.entity_stack_buff(owner, &buff, 5, true);
    }
    if sim.get_entity(victim).is_some_and(|e| e.is_alive()) {
        let mut buff = BuffV1::timed(EXPOSED, 180);
        buff.magic_resistance = -2;
        sim.entity_stack_buff(victim, &buff, 5, true);
    }
}

fn settle_hits(sim: &mut StableSim<'_>, owner: usize, state: &mut State) {
    let now = sim.tick();
    // Same-tick cards may share the same before-HP snapshot. Spend each
    // observed HP interval once, including across repeated update calls.
    let mut remaining_hp = HashMap::<EntityKey, usize>::new();
    state.pending_hits.sort_by_key(|hit| hit.tick);
    for mut hit in std::mem::take(&mut state.pending_hits) {
        let age = now.saturating_sub(hit.tick);
        if age == 0 {
            if let Some(&remaining) = remaining_hp.get(&hit.target) {
                hit.hp = hit.hp.min(remaining);
            }
            state.pending_hits.push(hit);
            continue;
        }
        if age > HIT_CONFIRM_TICKS {
            trace(sim, owner, format_args!("confirmation_expired target={} impact={}", hit.target.entity_id, hit.tick));
            continue;
        }
        let id = hit.target.entity_id;
        let Some(target) = sim.get_entity(id).filter(|_| entity_key_ro(sim, id) == hit.target) else {
            continue;
        };
        let hp = target.hp().0;
        let ceiling_hp = remaining_hp.entry(hit.target).or_insert(hit.hp);
        hit.hp = hit.hp.min(*ceiling_hp);
        let loss = confirmed_hp_loss(hit.hp, hp, hit.ceiling);
        *ceiling_hp = hit.hp.saturating_sub(loss);
        if loss > 0 {
            if let Some(mark_start) = hit.mark_start {
                state.shots.record(hit.target, hit.tick, loss, mark_start);
            }
            award_passive(sim, owner, id);
            trace(sim, owner, format_args!("confirmed target={id} impact={} hp_loss={loss}", hit.tick));
        } else if age < HIT_CONFIRM_TICKS {
            // Carry the reduced budget forward. A later observation must
            // not reuse HP loss already assigned to a sibling packet.
            state.pending_hits.push(hit);
        } else {
            trace(sim, owner, format_args!("confirmation_expired target={id} impact={}", hit.tick));
        }
    }
}

#[derive(Clone, Copy)]
enum Cast {
    Basic,
    Cards,
    Escape,
    Ring,
}

impl StableEffectType for Cast {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        match self {
            Self::Basic => shots::spawn(sim, owner, input, shots::Shot::Basic),
            Self::Cards => cards::cast(sim, owner, input),
            Self::Escape => escape::cast(sim, owner, input),
            Self::Ring => shots::spawn(sim, owner, input, shots::Shot::Ring),
        }
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        let ap = match self {
            Self::Basic => shots::basic(stat.attack, stat.magic_power),
            Self::Cards => cards::raw(stat.magic_power) * 3,
            Self::Escape => 0,
            Self::Ring => shots::impact(stat.magic_power) + shots::burst(stat.magic_power, 0),
        };
        (0, ap)
    }
}

#[derive(Default)]
struct Passive {
    owner: Option<EntityKey>,
    escape_deadline: usize,
}

impl Drop for Passive {
    fn drop(&mut self) {
        if let Some(key) = self.owner.take() {
            states().remove(&key);
        }
    }
}

impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize) {
        let key = entity_key(sim, owner);
        let mut guard = states();
        if let Some(old) = self.owner.replace(key) {
            guard.remove(&old);
        }
        if self.escape_deadline > sim.tick() {
            guard
                .entry(key)
                .or_default()
                .escape
                .restore(self.escape_deadline);
        }
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, owner: usize) {
        let key = entity_key_ro(sim, owner);
        if let Some(state) = states().get_mut(&key) {
            state.cards = cards::Cards::default();
            state.shots = shots::Shots::default();
            state.pending_hits.clear();
            self.escape_deadline = state.escape.deadline();
            state.escape.clear_hat();
        }
    }

    fn on_attack(
        &mut self,
        sim: &mut StableSim<'_>,
        _: usize,
        owner: usize,
        victim: usize,
        damage: &mut usize,
    ) {
        let owner = entity_key_ro(sim, owner);
        let victim_key = entity_key_ro(sim, victim);
        let Some(entity) = sim.get_entity(victim) else {
            return;
        };
        if let Some(packet) = packets().get_mut(&owner).filter(|p| p.target == victim_key) {
            // The host reports damage after mitigation and before shield absorption.
            packet
                .ceiling
                .get_or_insert_with(|| damage.saturating_sub(entity.shield()));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let key = entity_key_ro(sim, owner);
        let now = sim.tick();
        if sim.is_end() {
            states().remove(&key);
            return;
        }
        let Some(mut state) = states().remove(&key) else {
            return;
        };
        if state.updated == Some(now) {
            states().insert(key, state);
            return;
        }
        state.updated = Some(now);
        escape::update(sim, owner, &mut state.escape);
        let Some(actor) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
            state.pending_hits.clear();
            if state.escape.active(now) {
                states().insert(key, state);
            }
            return;
        };
        let team = actor.team();
        settle_hits(sim, owner, &mut state);
        let hits = cards::update(sim, owner, team, &mut state.cards);
        // A card landing on the expiration tick precedes that tick's detonation.
        states().insert(key, state);
        for (id, ap) in hits {
            if sim.get_entity(owner).is_some_and(|actor| actor.is_alive()) {
                damage(sim, owner, id, 0, ap, AttackTypeV1::Skill, true);
            }
        }
        shots::update(sim, owner, team, key);
        let mut guard = states();
        if guard.get(&key).is_some_and(|state| {
            !state.escape.active(now) && !state.cards.active() && !state.shots.active()
                && state.pending_hits.is_empty()
        }) {
            guard.remove(&key);
        }
    }
}

pub(crate) fn register(module: &mut StableMod) {
    for (slot, cast) in [
        ("attack", Cast::Basic),
        ("skill", Cast::Cards),
        ("skill2", Cast::Escape),
        ("ult", Cast::Ring),
    ] {
        module.scoped().add_native_effect(format!("mlbb_heroes:{ID}_{slot}"), cast);
    }
    for shot in [shots::Shot::Basic, shots::Shot::Ring] {
        module.scoped().add_native_effect(shot.contact(), shot);
    }
    module.add_native_passive(format!("mlbb_heroes:{ID}_passive"), Passive::default());
    module.add_player_input_ai(cards::HarleyAi);
}

#[cfg(test)]
mod tests;

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
