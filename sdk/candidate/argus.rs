//! Argus roster entry, Warmonger, and Eternal Evil.
use crate::{audio, entity_key, entity_key_ro, EntityKey};
use mod_api_stable::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

mod skills;
mod warmonger;
mod walk;

const ID: &str = "mlbb_argus";

const ACTIVE: &str = "mlbb_argus_eternal_evil";
const WINGS: &str = "mlbb_argus_active_wings";
const SUPPRESSION: &str = "mlbb_franco_ult_grip";
const VOICE: &str = "mlbb_argus_voice_ult";
const ULT_ENTRY_TICKS: u64 = 13;
const PROTECTION_TICKS: usize = 4 * 60;
const COOLDOWN_TICKS: usize = 45 * 60;
const PULSE_RANGE: u64 = 38_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Manual,
    Lethal(usize),
}

#[derive(Default)]
struct EternalEvil {
    ready_at: usize,
    active_until: usize,
    wings_at: Option<usize>,
    sync_native_cooldown: bool,
    heal_bank: usize,
    pending_hits: BTreeMap<usize, Hit>,
}

#[derive(Clone, Copy)]
struct Hit {
    tick: usize,
    before: usize,
    max_loss: usize,
}

impl Hit {
    fn new(tick: usize, damage: usize, hp: usize, shield: usize, undying: bool) -> Self {
        let max_loss = damage
            .saturating_sub(shield)
            .min(hp.saturating_sub(usize::from(undying)));
        Self {
            tick,
            before: hp,
            max_loss,
        }
    }

    fn confirmed_loss(self, tick: usize, after: usize) -> usize {
        if tick > self.tick.saturating_add(1) {
            return 0;
        }
        self.before.saturating_sub(after).min(self.max_loss)
    }
}

impl EternalEvil {
    fn enter(&mut self, now: usize, cooldown: CooldownV1, entry: Entry) -> bool {
        if now < self.ready_at || !cooldown.unlocked || cooldown.cooltime == 0 {
            return false;
        }
        let duration = match entry {
            Entry::Manual if cooldown.remaining > 0 => cooldown.remaining,
            Entry::Manual => cooldown.cooltime,
            Entry::Lethal(_) if cooldown.remaining == 0 && cooldown.charges > 0 => {
                cooldown.cooltime
            }
            Entry::Lethal(_) => return false,
        };
        self.ready_at = now.saturating_add(duration);
        self.active_until = now.saturating_add(PROTECTION_TICKS);
        self.wings_at = Some(now.saturating_add(ULT_ENTRY_TICKS as usize));
        self.heal_bank = 0;
        self.pending_hits.clear();
        true
    }

    fn settle(&mut self, target: usize, now: usize, after: usize) {
        if let Some(hit) = self.pending_hits.remove(&target) {
            self.heal_bank = self
                .heal_bank
                .saturating_add(hit.confirmed_loss(now, after));
        }
    }
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, EternalEvil>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn lock() -> std::sync::MutexGuard<'static, HashMap<EntityKey, EternalEvil>> {
    STATES.lock().unwrap_or_else(|err| err.into_inner())
}

fn suppressed(entity: &StableEntity<'_, '_>) -> bool {
    (0..entity.buff_count())
        .filter_map(|i| entity.buff_at(i))
        .any(|buff| buff.name() == SUPPRESSION)
}

fn guarded(entity: &StableEntity<'_, '_>) -> bool {
    (0..entity.buff_count())
        .filter_map(|i| entity.buff_at(i))
        .any(|buff| buff.undying)
}

fn lethal(hp: usize, shield: usize, damage: usize) -> bool {
    hp > 0 && damage.saturating_sub(shield) >= hp
}

fn clean_control(sim: &mut StableSim<'_>, owner: usize) {
    let Some(entity) = sim.get_entity(owner) else {
        return;
    };
    let mut has_removable = false;
    for cc in (0..entity.cc_count())
        .filter_map(|i| entity.cc_at(i))
        .filter(|cc| cc.tick > 0)
    {
        match CcKindV1::from_code(cc.kind) {
            // clear_cc is all-or-nothing. Keep forced motion intact, even
            // when it overlaps a status this skill could otherwise remove.
            Some(CcKindV1::ForceMove) | None => return,
            Some(CcKindV1::Animation) => (),
            Some(_) => has_removable = true,
        }
    }
    if has_removable {
        sim.entity_clear_cc(owner);
    }
}

fn pulse(sim: &mut StableSim<'_>, owner: usize) {
    let Some(entity) = sim.get_entity(owner) else {
        return;
    };
    let (hp, max) = entity.hp();
    let team = entity.team();
    let attack = entity.stat().attack;
    let missing = max.saturating_sub(hp);
    // Full missing-HP bonus begins at 30% HP.
    let bonus = (missing.saturating_mul(50) / (max * 70 / 100).max(1)).min(50);
    let raw = (90 + attack * 45 / 100) * (100 + bonus) / 100;
    let targets: Vec<_> = (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter(|e| {
            e.team() != team
                && e.is_alive()
                && e.is_targetable()
                && !e.is_tower()
                && e.kind() != Some(EntityKindV1::Nexus)
                && sim.distance_sq(owner, e.id()) <= PULSE_RANGE * PULSE_RANGE
        })
        .map(|e| e.id())
        .collect();
    for target in targets {
        sim.checked_deal_damage_typed(owner, target, raw, DamageTypeV1::Ad, AttackTypeV1::Skill);
    }
}

fn activate(sim: &mut StableSim<'_>, owner: usize, cooldown: CooldownV1, entry: Entry) -> bool {
    let Some(entity) = sim.get_entity(owner) else {
        return false;
    };
    if !entity.is_alive() || !entity.is_targetable() || suppressed(&entity) {
        return false;
    }
    if let Entry::Lethal(damage) = entry {
        if guarded(&entity) || !lethal(entity.hp().0, entity.shield(), damage) {
            return false;
        }
    }
    let now = sim.tick();
    let key = entity_key_ro(sim, owner);
    {
        let mut states = lock();
        let state = states.entry(key).or_default();
        if !state.enter(now, cooldown, entry) {
            if entry == Entry::Manual && now < state.ready_at {
                state.sync_native_cooldown = true;
            }
            return false;
        }
    }
    sim.add_buff(
        owner,
        &BuffV1 {
            undying: true,
            ..BuffV1::timed(ACTIVE, PROTECTION_TICKS)
        },
    );
    if entry == Entry::Manual {
        clean_control(sim, owner);
        pulse(sim, owner);
    }
    warmonger::trace(sim, owner, format_args!("eternal_evil entry={entry:?}"));
    crate::sun::animate(sim, owner, "ult", ULT_ENTRY_TICKS);
    if audio::voice_in_match_view(sim) {
        audio::play_priority_voice(sim, owner, VOICE);
    }
    true
}

#[derive(Clone, Copy)]
pub(crate) struct EternalEvilCast;

impl StableEffectType for EternalEvilCast {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, _: InputTargetV1) {
        let key = entity_key_ro(sim, owner);
        if skills::busy(key) || warmonger::busy(key) {
            return;
        }
        if let Some(cooldown) = sim
            .get_entity(owner)
            .and_then(|e| e.cooldown(SkillSlotV1::Ult))
        {
            activate(sim, owner, cooldown, Entry::Manual);
        }
    }

    fn on_caster(&self) -> bool {
        true
    }
}

impl StableAction for EternalEvilCast {
    fn clone_box(&self) -> Box<dyn StableAction> {
        Box::new(*self)
    }
    fn action_name(&self) -> String {
        "ult".into()
    }
    fn duration(&self) -> usize {
        ULT_ENTRY_TICKS as usize
    }
    fn cooltime(&self, _: &StatV1, _: usize) -> usize {
        COOLDOWN_TICKS
    }
    fn casting_target(&self) -> CastingTargetV1 {
        CastingTargetV1::EnemyWithoutTower
    }
    fn can_use_with_move(&self) -> bool {
        true
    }
    fn description(&self) -> String {
        "#asset/base/text/champion?description.mlbb_argus.ult".into()
    }
    fn effect(&self) -> Option<StableEffectSpec> {
        Some(StableEffectSpec {
            range: PULSE_RANGE,
            growth_range: 0,
            start_timing: 0,
            casting: CastingTypeV1::None,
            target: self.casting_target(),
            attack_type: AttackTypeV1::Skill,
            effect: Box::new(*self),
        })
    }

    fn can_activate(&self, sim: &StableSim<'_>, owner: usize) -> bool {
        let Some(entity) = sim.get_entity(owner) else {
            return false;
        };
        let (hp, max) = entity.hp();
        let key = entity_key_ro(sim, owner);
        hp <= max / 2
            && !skills::busy(key)
            && !warmonger::busy(key)
            && !suppressed(&entity)
            && lock()
                .get(&entity_key_ro(sim, owner))
                .is_none_or(|s| sim.tick() >= s.ready_at)
    }
}

#[derive(Default)]
pub(crate) struct Passive {
    owner: Option<EntityKey>,
    ready_at: usize,
    grip_ready_at: usize,
    walk: walk::Visual,
}

impl Drop for Passive {
    fn drop(&mut self) {
        if let Some(key) = self.owner.take() {
            lock().remove(&key);
            warmonger::forget(key);
            skills::forget(key);
        }
    }
}

impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize) {
        self.walk = walk::Visual::default();
        let key = entity_key(sim, owner);
        let mut states = lock();
        if let Some(previous) = self.owner.replace(key).filter(|old| *old != key) {
            warmonger::forget(previous);
            self.grip_ready_at = self.grip_ready_at.max(skills::forget(previous));
            if let Some(state) = states.remove(&previous) {
                self.ready_at = state.ready_at;
            }
        }
        if self.grip_ready_at > sim.tick() {
            skills::restore(key, self.grip_ready_at);
        }
        if self.ready_at > sim.tick() {
            states.entry(key).or_default().ready_at = self.ready_at;
        }
    }

    fn on_damaged(
        &mut self,
        sim: &mut StableSim<'_>,
        _: usize,
        owner: usize,
        _: usize,
        damage: usize,
    ) {
        if let Some(cooldown) = sim
            .get_entity(owner)
            .and_then(|e| e.cooldown(SkillSlotV1::Ult))
        {
            activate(sim, owner, cooldown, Entry::Lethal(damage));
        }
    }

    fn on_attack(
        &mut self,
        sim: &mut StableSim<'_>,
        _: usize,
        owner: usize,
        target: usize,
        damage: &mut usize,
    ) {
        let Some(key) = self.owner else { return };
        warmonger::receipt(sim, key, owner, target, *damage);
        skills::receipt(sim, owner, key, target, *damage);
        let Some(caster) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
            return;
        };
        let Some(victim) = sim
            .get_entity(target)
            .filter(|e| e.is_champion() && e.is_alive() && e.team() != caster.team())
        else {
            return;
        };
        let now = sim.tick();
        let (hp, _) = victim.hp();
        let mut states = lock();
        let Some(state) = states.get_mut(&key).filter(|s| now < s.active_until) else {
            return;
        };
        // The host reports mitigated damage before spending shields and HP.
        // Close a prior receipt before recording a second hit on the same tick.
        state.settle(target, now, hp);
        let hit = Hit::new(now, *damage, hp, victim.shield(), guarded(&victim));
        if hit.max_loss > 0 {
            state.pending_hits.insert(target, hit);
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let Some(key) = self.owner else { return };
        warmonger::update(sim, key, owner);
        skills::update(sim, key, owner);
        self.walk.update(sim, key, owner);
        let now = sim.tick();
        let mut heal_bank = 0;
        let mut add_wings = 0;
        let mut closing = false;
        let mut cooldown_limit = None;
        {
            let mut states = lock();
            let Some(state) = states.get_mut(&key) else {
                return;
            };
            if state.sync_native_cooldown {
                cooldown_limit = Some(state.ready_at.saturating_sub(now));
                state.sync_native_cooldown = false;
            }
            state.pending_hits.retain(|&target, hit| {
                if now <= hit.tick {
                    return true;
                }
                if let Some(entity) = sim.get_entity(target) {
                    state.heal_bank = state
                        .heal_bank
                        .saturating_add(hit.confirmed_loss(now, entity.hp().0));
                }
                false
            });
            if state.wings_at.is_some_and(|at| now >= at) {
                add_wings = state.active_until.saturating_sub(now);
                state.wings_at = None;
            }
            if state.active_until != 0 && now >= state.active_until {
                closing = true;
                state.active_until = 0;
                heal_bank = std::mem::take(&mut state.heal_bank);
            }
            if now >= state.ready_at && state.active_until == 0 {
                states.remove(&key);
            }
        }
        if add_wings > 0 {
            sim.add_buff(owner, &BuffV1::timed(WINGS, add_wings));
        }
        if closing {
            sim.entity_remove_buff(owner, WINGS);
            if !skills::busy(key)
                && !warmonger::busy(key)
                && !crate::sun::blocked(sim, owner, false)
            {
                crate::sun::animate(sim, owner, "ult_close", 18);
            }
            warmonger::trace(
                sim,
                owner,
                format_args!("eternal_evil_exit bank={heal_bank}"),
            );
        }
        if let Some(limit) = cooldown_limit {
            if let Some(cd) = sim
                .get_entity(owner)
                .and_then(|e| e.cooldown(SkillSlotV1::Ult))
            {
                if cd.remaining > limit {
                    sim.entity_reduce_cooldown(owner, SkillSlotV1::Ult, cd.remaining - limit);
                }
            }
        }
        if heal_bank > 0 {
            if let Some(entity) = sim.get_entity(owner).filter(|e| e.is_alive()) {
                let (hp, max) = entity.hp();
                let heal = heal_bank.min(max.saturating_sub(hp));
                if heal > 0 {
                    sim.checked_heal(owner, owner, heal);
                }
            }
        }
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        if let Some(key) = self.owner.take() {
            self.walk.clear(sim, key.entity_id);
            warmonger::forget(key);
            self.grip_ready_at = skills::forget(key);
            if let Some(state) = lock().remove(&key) {
                self.ready_at = state.ready_at;
            }
        }
    }
}

struct Argus;

impl StableChampion for Argus {
    fn id(&self) -> String {
        ID.into()
    }
    fn name(&self) -> String {
        format!("#asset/base/text/champion?description.{ID}.name")
    }
    fn category(&self) -> ChampionCategoryV1 {
        ChampionCategoryV1::Melee
    }
    fn tags(&self) -> Vec<ChampionTagV1> {
        vec![ChampionTagV1::Ad, ChampionTagV1::Melee]
    }
    fn skill_icon(&self, index: usize) -> (String, String) {
        let slot = ["attack", "skill", "skill2", "ult"]
            .get(index)
            .unwrap_or(&"passive");
        (
            format!("asset/mlbb_heroes/icons/{ID}_{slot}"),
            String::new(),
        )
    }
    fn stat(&self) -> StatV1 {
        StatV1 {
            hp: 860,
            attack: 105,
            defence: 26,
            magic_resistance: 22,
            move_speed: 1090,
            hp_regen: 6,
            crit_chance: 30,
            ..StatV1::default()
        }
    }
    fn growth(&self) -> StatV1 {
        StatV1 {
            hp: 96,
            attack: 6,
            defence: 4,
            magic_resistance: 3,
            move_speed: 4,
            ..StatV1::default()
        }
    }
    fn attack(&self) -> Box<dyn StableAction> {
        Box::new(warmonger::Basic)
    }
    fn skill(&self) -> Box<dyn StableAction> {
        Box::new(skills::Skill::Grip)
    }
    fn skill2(&self) -> Box<dyn StableAction> {
        Box::new(skills::Skill::Sword)
    }
    fn ult(&self) -> Option<Box<dyn StableAction>> {
        Some(Box::new(EternalEvilCast))
    }
    fn passive(&self) -> Option<Box<dyn StablePassive>> {
        Some(Box::new(Passive::default()))
    }
    fn lane_prior(&self) -> Option<Vec<(LaneV1, usize)>> {
        Some(vec![(LaneV1::Top, 100), (LaneV1::Jungle, 65)])
    }
}

pub(crate) fn register(module: &mut StableMod) {
    module.add_champion(Argus);
    module.scoped().add_native_effect("mlbb_heroes:argus_attack", warmonger::Basic);
    module.scoped().add_native_effect("mlbb_heroes:argus_grip", skills::Skill::Grip);
    module.scoped().add_native_effect("mlbb_heroes:argus_sword", skills::Skill::Sword);
    module.scoped().add_native_effect("mlbb_heroes:argus_ult", EternalEvilCast);
    module.add_native_passive("mlbb_heroes:argus_passive", Passive::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> CooldownV1 {
        CooldownV1 {
            unlocked: true,
            cooltime: COOLDOWN_TICKS,
            charges: 1,
            ..CooldownV1::default()
        }
    }

    #[test]
    fn automatic_and_manual_share_one_deadline() {
        let mut state = EternalEvil::default();
        assert!(state.enter(200, ready(), Entry::Lethal(99)));
        assert!(!state.enter(200, ready(), Entry::Manual));
        assert!(!state.enter(200 + PROTECTION_TICKS, ready(), Entry::Lethal(99)));
        assert!(state.enter(200 + COOLDOWN_TICKS, ready(), Entry::Manual));
        assert!(!state.enter(201 + COOLDOWN_TICKS, ready(), Entry::Lethal(99)));
    }

    #[test]
    fn a_manual_cast_uses_the_engine_clock_already_in_progress() {
        let mut state = EternalEvil::default();
        let spent = CooldownV1 {
            remaining: 1_800,
            charges: 0,
            ..ready()
        };
        assert!(!state.enter(10, spent, Entry::Lethal(200)));
        assert!(state.enter(10, spent, Entry::Manual));
        assert_eq!(state.ready_at, 1_810);
    }

    #[test]
    fn lethal_uses_damage_after_shield_and_requires_actual_zero_hp() {
        assert!(!lethal(100, 120, 110));
        assert!(!lethal(100, 40, 139));
        assert!(lethal(100, 40, 140));
        assert!(!lethal(0, 0, 100));
    }

    #[test]
    fn heal_counts_confirmed_hp_loss_with_caps_for_shields_and_overkill() {
        assert_eq!(Hit::new(40, 110, 100, 120, false).confirmed_loss(41, 0), 0);
        assert_eq!(Hit::new(40, 120, 100, 40, false).confirmed_loss(41, 20), 80);
        assert_eq!(Hit::new(40, 200, 100, 0, false).confirmed_loss(41, 0), 100);
        assert_eq!(Hit::new(40, 200, 100, 0, true).confirmed_loss(41, 1), 99);
        assert_eq!(Hit::new(40, 70, 100, 0, false).confirmed_loss(41, 85), 15);
        assert_eq!(Hit::new(40, 70, 100, 0, false).confirmed_loss(42, 30), 0);
    }

    #[test]
    fn two_hits_in_a_tick_settle_each_once() {
        let mut state = EternalEvil::default();
        state
            .pending_hits
            .insert(9, Hit::new(40, 65, 200, 20, false));
        state.settle(9, 40, 155);
        state
            .pending_hits
            .insert(9, Hit::new(40, 65, 155, 0, false));
        state.settle(9, 41, 90);
        state.settle(9, 41, 90);
        assert_eq!(state.heal_bank, 110);
    }
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
