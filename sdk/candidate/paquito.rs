use mod_api_stable::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use crate::EntityKey;

#[path = "paquito_combat.rs"]
mod combat;

const ID: &str = "mlbb_paquito";
const STANCE: [&str; 3] = [
    "mlbb_paquito_stack_1",
    "mlbb_paquito_stack_2",
    "mlbb_paquito_stack_3",
];
const HASTE: &str = "mlbb_paquito_enhanced_cast";
const MAX_STACKS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skill {
    Punch,
    Jab,
    Knockout,
}

impl Skill {
    fn slot(self) -> SkillSlotV1 {
        match self {
            Self::Punch => SkillSlotV1::Skill,
            Self::Jab => SkillSlotV1::Skill2,
            Self::Knockout => SkillSlotV1::Ult,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Punch => "skill",
            Self::Jab => "skill2",
            Self::Knockout => "ult",
        }
    }

    fn recovery(self) -> usize {
        match self {
            Self::Punch => 18,
            Self::Jab => 19,
            Self::Knockout => 26,
        }
    }

    fn moving(self) -> bool {
        self != Self::Punch
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Stance(u8);

impl Stance {
    fn ready(self) -> bool {
        self.0 == MAX_STACKS
    }

    fn gain(&mut self) {
        self.0 = self.0.saturating_add(1).min(MAX_STACKS);
    }

    fn consume(&mut self) -> bool {
        if !self.ready() {
            return false;
        }
        self.0 = 0;
        true
    }
}

#[derive(Clone, Copy, Debug)]
struct Intent {
    tick: usize,
    skill: Skill,
    aim: InputTargetV1,
}

#[derive(Default)]
struct State {
    stance: Stance,
    intent: Option<Intent>,
    queued: Option<Intent>,
    busy_until: usize,
    cast: Option<combat::Cast>,
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn states() -> MutexGuard<'static, HashMap<EntityKey, State>> {
    STATES.lock().unwrap_or_else(|error| error.into_inner())
}

fn trace(sim: &StableSim<'_>, owner: usize, line: impl std::fmt::Display) {
    if std::env::var_os("MLBB_PAQUITO_TRACE").is_some() {
        let origin = sim.sim_origin().map_or(99, |origin| origin.kind);
        crate::wlog(&format!(
            "[PAQUITO] t={} origin={origin} owner={owner} {line}",
            sim.tick()
        ));
    }
}

fn display_stacks(sim: &mut StableSim<'_>, owner: usize, previous: Stance, current: Stance) {
    if previous.0 == current.0 {
        return;
    }
    if let Some(index) = previous.0.checked_sub(1) {
        sim.entity_remove_buff(owner, STANCE[usize::from(index)]);
    }
    if let Some(index) = current.0.checked_sub(1) {
        sim.add_buff(owner, &BuffV1::named(STANCE[usize::from(index)]));
    }
    if current.ready() {
        combat::cue(sim, owner, "mlbb_paquito_effect_ready");
        sim.play_view_effect(
            "mlbb_paquito_ready",
            owner,
            &InputTargetV1::target(owner),
            0,
            0,
            0,
        );
    }
}

fn unlocked(sim: &StableSim<'_>, owner: usize, skill: Skill) -> bool {
    sim.get_entity(owner)
        .and_then(|e| e.cooldown(skill.slot()))
        .is_some_and(|c| c.unlocked)
}

#[derive(Default)]
struct Passive {
    key: Option<EntityKey>,
}

impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _player: usize, owner: usize) {
        let key = crate::entity_key(sim, owner);
        let mut all = states();
        if let Some(previous) = self.key.replace(key) {
            all.remove(&previous);
        }
        all.insert(key, State::default());
        drop(all);
        for name in STANCE {
            sim.entity_remove_buff(owner, name);
        }
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, player: usize) {
        if let Some(owner) = sim
            .get_player(player)
            .and_then(|p| p.champion())
            .map(|e| e.id())
        {
            states().remove(&crate::entity_key_ro(sim, owner));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _seed: u64, _player: usize, owner: usize) {
        let key = crate::entity_key_ro(sim, owner);
        if sim.is_end() || sim.get_entity(owner).is_none_or(|e| !e.is_alive()) {
            states().remove(&key);
            return;
        }

        let now = sim.tick();
        let active = states().get_mut(&key).and_then(|state| state.cast.take());
        if let Some(mut cast) = active {
            if combat::tick(sim, owner, &mut cast) {
                if let Some(state) = states().get_mut(&key) {
                    state.cast = Some(cast);
                }
            }
        }
        let intent = {
            let mut all = states();
            let Some(state) = all.get_mut(&key) else {
                return;
            };
            if state.queued.is_some_and(|intent| now > intent.tick + 4) {
                state.queued = None;
            }
            if !state.stance.ready() || state.queued.is_some() || now < state.busy_until {
                return;
            }
            state
                .intent
                .take()
                .filter(|intent| intent.tick.abs_diff(now) <= 2)
        };
        let Some(intent) = intent else { return };
        if !unlocked(sim, owner, intent.skill)
            || crate::hanzo::blocked(sim, owner, intent.skill.moving())
        {
            return;
        }

        let pending = Intent {
            tick: now,
            ..intent
        };
        if let Some(state) = states().get_mut(&key) {
            state.queued = Some(pending);
        }
        let effect = format!("mlbb_heroes:paquito_enhanced_{}", intent.skill.name());
        if !sim.queue_effect(&effect, AttackTypeV1::Skill, owner, &intent.aim, 1) {
            if let Some(state) = states().get_mut(&key) {
                state.queued = None;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Start(Skill, bool);

impl StableEffectType for Start {
    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        let (base, ratio) = match self.0 {
            Skill::Punch => (70, 50),
            Skill::Jab => (75, 85),
            Skill::Knockout => (120, 100),
        };
        (base + stat.attack * ratio / 100, 0)
    }

    fn expected_shield(&self, stat: &StatV1) -> usize {
        if self.0 == Skill::Punch {
            75 + stat.attack * 45 / 100
        } else {
            0
        }
    }

    fn expected_cc_time(&self) -> Option<usize> {
        (self.0 == Skill::Knockout).then_some(5)
    }

    fn apply(&self, sim: &mut StableSim<'_>, _seed: u64, owner: usize, aim: InputTargetV1) {
        let (skill, enhanced) = (self.0, self.1);
        let key = crate::entity_key_ro(sim, owner);
        let now = sim.tick();
        if sim
            .get_entity(owner)
            .is_none_or(|e| !e.is_alive() || !e.is_targetable())
        {
            return;
        }
        let Some(cast) = combat::begin(sim, owner, skill, enhanced, aim) else {
            return;
        };

        let (before, after) = {
            let mut all = states();
            let Some(state) = all.get_mut(&key) else {
                return;
            };
            if enhanced {
                let Some(order) = state.queued.take() else {
                    return;
                };
                if order.skill != skill
                    || order.aim != aim
                    || now > order.tick + 4
                    || !unlocked(sim, owner, skill)
                    || crate::hanzo::blocked(sim, owner, skill.moving())
                {
                    return;
                }
            } else if state.stance.ready() || now < state.busy_until {
                return;
            }
            let before = state.stance;
            if enhanced && !state.stance.consume() {
                return;
            }
            if !enhanced {
                state.stance.gain();
            }
            state.busy_until = now + skill.recovery();
            (before, state.stance)
        };
        display_stacks(sim, owner, before, after);
        if enhanced {
            let level = sim.get_entity(owner).map_or(1, |e| e.level());
            let mut buff = BuffV1::timed(HASTE, 72);
            buff.move_speed_mult = 35;
            buff.damaged_reduce = (level * 2).min(16);
            sim.entity_remove_buff(owner, HASTE);
            sim.add_buff(owner, &buff);
        }
        combat::present(sim, owner, &cast);
        if let Some(state) = states().get_mut(&key) {
            state.cast = Some(cast);
        }
        let cooldown = sim
            .get_entity(owner)
            .and_then(|e| e.cooldown(skill.slot()))
            .map(|c| c.remaining);
        trace(
            sim,
            owner,
            format_args!(
                "cast={} enhanced={enhanced} stacks={} ordinary_cd={cooldown:?}",
                skill.name(),
                after.0
            ),
        );
    }
}

#[derive(Clone)]
struct PaquitoAi;

impl StablePlayerAi for PaquitoAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        "mlbb_paquito_combo".to_owned()
    }
    fn priority(&self) -> i32 {
        150
    }
    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == ID
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player = ctx.player_id();
        let sim = ctx.sim()?;
        let actor = sim.get_player(player)?.champion()?;
        if !actor.is_alive() || !actor.is_targetable() {
            return None;
        }

        let owner = actor.id();
        let key = crate::entity_key_ro(&sim, owner);
        let now = sim.tick();
        let (stance, busy) = {
            let all = states();
            let state = all.get(&key)?;
            (
                state.stance,
                now < state.busy_until || state.queued.is_some(),
            )
        };
        let from = actor.pos();
        let stop = || InputV1::move_to(from.0, from.1);
        if busy {
            return Some(stop());
        }
        if !stance.ready() {
            return None;
        }

        let team = actor.team();
        let (hp, max) = actor.hp();
        let threats = combat::foes(&sim, team);
        let closest_champion = threats
            .iter()
            .filter(|e| e.kind == EntityKindV1::Champion)
            .min_by(|a, b| {
                combat::distance(a.at, from)
                    .total_cmp(&combat::distance(b.at, from))
                    .then_with(|| a.id.cmp(&b.id))
            });
        let base_kind = base.and_then(|input| InputKindV1::from_code(input.kind));
        let retreat = base
            .filter(|input| input.kind == InputKindV1::Move.code() && hp * 100 <= max * 38)
            .and_then(|input| {
                let threat = closest_champion?;
                let to = (input.x, input.y);
                let gap = combat::distance(from, threat.at);
                (gap <= 100_000. && combat::distance(to, threat.at) > gap + 15_000.)
                    .then_some((threat, to))
            });
        let order = if let Some((threat, escape)) = retreat {
            let dir = combat::direction(from, escape)?;
            let to = combat::dash_destination(&sim, team, from, dir);
            if combat::distance(to, threat.at) <= combat::distance(from, threat.at) + 13_000.
                || !combat::safe_landing(&sim, team, from, to)
            {
                return None;
            }
            Some((Skill::Jab, escape))
        } else {
            if matches!(base_kind, Some(InputKindV1::Move | InputKindV1::Return)) {
                return None;
            }
            let directed = base
                .filter(|input| input.target.kind == InputTargetKindV1::Target.code())
                .and_then(|input| threats.iter().find(|foe| foe.id == input.target.target_id));
            let foe = directed.or_else(|| {
                threats
                    .iter()
                    .filter(|e| e.kind == EntityKindV1::Champion)
                    .min_by(|a, b| {
                        combat::distance(a.at, from)
                            .total_cmp(&combat::distance(b.at, from))
                            .then_with(|| a.id.cmp(&b.id))
                    })
            })?;
            let gap = combat::distance(from, foe.at);
            let dir = combat::direction(from, foe.at)?;
            let dash = combat::dash_destination(&sim, team, from, dir);
            let safe_dash = combat::safe_landing(&sim, team, from, dash)
                && combat::distance(dash, foe.at) <= 24_000.;
            let safe_r = combat::safe_landing(&sim, team, from, foe.at);
            let threatened = hp * 100 < max * 65
                && closest_champion.is_some_and(|near| combat::distance(from, near.at) <= 54_000.);
            let nearby_ally = (0..sim.champion_count())
                .filter_map(|i| sim.get_entity(sim.champion_id_at(i)))
                .any(|ally| {
                    ally.id() != owner
                        && ally.team() == team
                        && ally.is_alive()
                        && combat::distance(ally.pos(), foe.at) < 78_000.
                });
            let prefer_r = foe.kind == EntityKindV1::Champion && nearby_ally;
            let skills = if threatened {
                [Skill::Punch, Skill::Jab, Skill::Knockout]
            } else if prefer_r {
                [Skill::Knockout, Skill::Jab, Skill::Punch]
            } else {
                [Skill::Jab, Skill::Punch, Skill::Knockout]
            };
            skills
                .into_iter()
                .find(|&skill| {
                    combat::reaches(skill, gap)
                        && unlocked(&sim, owner, skill)
                        && !crate::hanzo::blocked(&sim, owner, skill.moving())
                        && match skill {
                            Skill::Punch => true,
                            Skill::Jab => safe_dash,
                            Skill::Knockout => foe.kind == EntityKindV1::Champion && safe_r,
                        }
                })
                .map(|skill| (skill, foe.at))
        };

        if let Some((skill, aim)) = order {
            if unlocked(&sim, owner, skill) && !crate::hanzo::blocked(&sim, owner, skill.moving()) {
                if let Some(state) = states().get_mut(&key) {
                    state.intent = Some(Intent {
                        tick: now,
                        skill,
                        aim: InputTargetV1::pos(aim.0, aim.1),
                    });
                }
                return Some(stop());
            }
        }

        // Leave a normal attack or retreat in place while banking the enhancement.
        if matches!(
            base_kind,
            Some(InputKindV1::Skill | InputKindV1::Skill2 | InputKindV1::Ult)
        ) {
            return closest_champion
                .filter(|foe| combat::distance(from, foe.at) < 32_000.)
                .map(|foe| InputV1::action(InputKindV1::Attack, InputTargetV1::target(foe.id)))
                .or_else(|| Some(stop()));
        }
        None
    }
}

pub(super) fn sound_for(event: &str) -> (&str, bool, usize) {
    match event {
        "mlbb_paquito_voice_attack" => ("mlbb_gusion_sfx_attack", false, 4470),
        "mlbb_paquito_voice_skill" => ("mlbb_aldous_atk_hit", false, 4471),
        "mlbb_paquito_voice_skill2" => ("mlbb_gusion_sfx_ult_recast", false, 4472),
        "mlbb_paquito_voice_ult" => ("mlbb_gusion_sfx_s1_recast", false, 4473),
        "mlbb_paquito_effect_ready" => ("mlbb_gusion_sfx_s2_recall", false, 4474),
        "mlbb_paquito_effect_shield" => ("mlbb_gusion_sfx_s2_throw", false, 4475),
        "mlbb_paquito_effect_haymaker" => ("mlbb_aldous_atk_hit", false, 4476),
        "mlbb_paquito_effect_uppercut" => ("mlbb_gusion_sfx_ult", false, 4477),
        cue => (cue, false, 4478),
    }
}

#[derive(Clone, Copy)]
struct BasicCue;

impl StableEffectType for BasicCue {
    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (stat.attack, 0)
    }

    fn apply(&self, sim: &mut StableSim<'_>, _seed: u64, owner: usize, aim: InputTargetV1) {
        let Some((team, attack)) = sim.get_entity(owner).map(|e| (e.team(), e.stat().attack))
        else {
            return;
        };
        if aim.kind != InputTargetKindV1::Target.code()
            || sim.get_entity(aim.target_id).is_none_or(|e| {
                e.team() == team
                    || !e.is_alive()
                    || (!e.is_targetable()
                        && !matches!(e.kind(), Some(EntityKindV1::Tower | EntityKindV1::Nexus)))
            })
        {
            return;
        }
        sim.checked_deal_damage(owner, aim.target_id, attack, 0, AttackTypeV1::BaseAttack);
        combat::cue(sim, owner, "mlbb_paquito_voice_attack");
    }
}

pub(crate) fn register(module: &mut StableMod) {
    module.add_native_passive("mlbb_heroes:paquito_stance", Passive::default());
    module.scoped().add_native_effect("mlbb_heroes:paquito_basic", BasicCue);
    for skill in [Skill::Punch, Skill::Jab, Skill::Knockout] {
        module.scoped().add_native_effect(
            &format!("mlbb_heroes:paquito_{}", skill.name()),
            Start(skill, false),
        );
        module.scoped().add_native_effect(
            &format!("mlbb_heroes:paquito_enhanced_{}", skill.name()),
            Start(skill, true),
        );
    }
    module.add_player_input_ai(PaquitoAi);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_committed_casts_prepare_one_enhancement() {
        let mut stance = Stance::default();
        for expected in 1..=3 {
            assert!(!stance.consume());
            stance.gain();
            assert_eq!(stance.0, expected);
        }
        stance.gain();
        assert!(stance.consume());
        assert_eq!(stance.0, 0);
        assert!(!stance.consume());
    }
}

#[cfg(test)]
#[path = "paquito_host_tests.rs"]
mod host_tests;

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
