//! A native basic attack and a separate, non-recursive Demonic Slash.
use super::{guarded, Hit, ID};
use crate::{audio, entity_key_ro, sun, EntityKey};
use mod_api_stable::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const BASIC_VOICE: &str = "mlbb_argus_voice_basic";
const CRIT_SCOPE: &str = "mlbb_argus_basic_crit";
const STAT_REFRESH: &str = "mlbb_argus_refresh_stats";
const SLASH_ANIMATION: &str = "demonic_slash";
const BASIC_CONTACT: usize = 13; // The host lands the packet on frame 8, tick 14.
const BASIC_RECOVERY: usize = 6;
const SLASH_CONTACT: usize = 6;
const ANIMATION_TICKS: u64 = 20;
const MELEE_RANGE: u64 = 26_000;

#[derive(Clone, Copy)]
enum Strike {
    Basic {
        submitted: usize,
        slash: Option<usize>,
        adjusted_crit: bool,
    },
    FollowUp {
        begins: usize,
        raw: usize,
    },
    Windup {
        contact: usize,
        raw: usize,
    },
    Slash {
        submitted: usize,
    },
    Heal(Hit),
}

#[derive(Clone, Copy)]
struct Sequence {
    target: usize,
    strike: Strike,
}

static SEQUENCES: LazyLock<Mutex<HashMap<EntityKey, Sequence>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn trace(sim: &StableSim<'_>, owner: usize, detail: std::fmt::Arguments<'_>) {
    static ENABLED: LazyLock<bool> =
        LazyLock::new(|| std::env::var_os("MLBB_ARGUS_TRACE").is_some());
    if *ENABLED {
        let kind = sim.sim_origin().map(|origin| origin.kind);
        crate::wlog(format!(
            "[ARGUS] tick={} owner={owner} origin={kind:?} {detail}",
            sim.tick()
        ));
    }
}

fn pending() -> std::sync::MutexGuard<'static, HashMap<EntityKey, Sequence>> {
    SEQUENCES
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

fn target_kind(sim: &StableSim<'_>, owner: usize, target: usize) -> Option<EntityKindV1> {
    let caster = sim.get_entity(owner).filter(|e| e.is_alive())?;
    let victim = sim
        .get_entity(target)
        .filter(|e| e.is_alive() && e.team() != caster.team())?;
    let kind = victim.kind()?;
    // Host structure targeting uses a different flag from ordinary unit lookup.
    if !matches!(kind, EntityKindV1::Tower | EntityKindV1::Nexus)
        && (!victim.is_targetable() || !sim.is_visible(caster.team(), target))
    {
        return None;
    }
    let reach = MELEE_RANGE.saturating_add(victim.radius() as u64);
    (sim.distance_sq(owner, target) <= reach.saturating_mul(reach)).then_some(kind)
}

fn can_trigger_slash(kind: EntityKindV1) -> bool {
    matches!(
        kind,
        EntityKindV1::Champion
            | EntityKindV1::Minion
            | EntityKindV1::Jungle
            | EntityKindV1::Epic
            | EntityKindV1::Serpen
    )
}

fn rolls_crit(seed: u64, chance: usize) -> bool {
    // The action's deterministic seed belongs to this one committed swing.
    let mixed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((mixed ^ (mixed >> 31)) % 100) < chance.min(100) as u64
}

fn clear_crit(sim: &mut StableSim<'_>, owner: usize) {
    sim.entity_remove_buff(owner, CRIT_SCOPE);
    // In 0.7.4 a removal alone can leave computed stats cached until a
    // subsequent addition. Refresh as soon as the host has read the crit roll.
    sim.add_buff(owner, &BuffV1::timed(STAT_REFRESH, 1));
}

fn packet_is_current(submitted: usize, now: usize) -> bool {
    now == submitted || now == submitted.saturating_add(1)
}

pub(super) fn busy(key: EntityKey) -> bool {
    pending().contains_key(&key)
}

pub(super) fn forget(key: EntityKey) {
    pending().remove(&key);
}

pub(super) fn receipt(
    sim: &mut StableSim<'_>,
    key: EntityKey,
    owner: usize,
    target: usize,
    damage: usize,
) {
    let now = sim.tick();
    let mut clear_scope = false;
    let mut voice = false;
    {
        let mut states = pending();
        let Some(sequence) = states.get(&key).copied().filter(|s| s.target == target) else {
            return;
        };
        match sequence.strike {
            Strike::Basic {
                submitted,
                slash,
                adjusted_crit,
            } if packet_is_current(submitted, now) => {
                trace(
                    sim,
                    owner,
                    format_args!(
                        "basic_hit target={target} damage={damage} followup={}",
                        slash.is_some()
                    ),
                );
                clear_scope = adjusted_crit;
                voice = damage > 0;
                if let Some(raw) = slash.filter(|_| damage > 0) {
                    states.insert(
                        key,
                        Sequence {
                            target,
                            strike: Strike::FollowUp {
                                begins: now + BASIC_RECOVERY,
                                raw,
                            },
                        },
                    );
                } else {
                    states.remove(&key);
                }
            }
            Strike::Slash { submitted } if packet_is_current(submitted, now) => {
                if let Some(victim) = sim.get_entity(target) {
                    trace(
                        sim,
                        owner,
                        format_args!(
                            "slash_hit target={target} damage={damage} shield={}",
                            victim.shield()
                        ),
                    );
                    let hit = Hit::new(
                        now,
                        damage,
                        victim.hp().0,
                        victim.shield(),
                        guarded(&victim),
                    );
                    states.insert(
                        key,
                        Sequence {
                            target,
                            strike: Strike::Heal(hit),
                        },
                    );
                } else {
                    states.remove(&key);
                }
            }
            _ => return,
        }
    }
    if clear_scope {
        clear_crit(sim, owner);
        let chance = sim.get_entity(owner).map(|e| e.stat().crit_chance);
        trace(sim, owner, format_args!("crit_restored chance={chance:?}"));
    }
    if voice {
        let in_view = audio::voice_in_match_view(sim);
        let played = in_view && audio::play_voice(sim, owner, BASIC_VOICE);
        trace(
            sim,
            owner,
            format_args!("basic_voice view={in_view} played={played}"),
        );
    }
}

pub(super) fn update(sim: &mut StableSim<'_>, key: EntityKey, owner: usize) {
    let now = sim.tick();
    let Some(sequence) = pending().get(&key).copied() else {
        return;
    };
    let target = sequence.target;
    match sequence.strike {
        Strike::Basic {
            submitted,
            adjusted_crit,
            ..
        } if !packet_is_current(submitted, now) => {
            forget(key);
            if adjusted_crit {
                clear_crit(sim, owner);
            }
        }
        Strike::FollowUp { begins, raw } if now >= begins => {
            if sun::blocked(sim, owner, false) || target_kind(sim, owner, target).is_none() {
                forget(key);
                return;
            }
            pending().insert(
                key,
                Sequence {
                    target,
                    strike: Strike::Windup {
                        contact: now + SLASH_CONTACT - 1,
                        raw,
                    },
                },
            );
            trace(sim, owner, format_args!("slash_start target={target}"));
            sun::animate(sim, owner, SLASH_ANIMATION, ANIMATION_TICKS);
        }
        Strike::Windup { contact, raw } => {
            if sun::blocked(sim, owner, false) {
                forget(key);
            } else if now >= contact {
                if target_kind(sim, owner, target).is_none() {
                    forget(key);
                    return;
                }
                // Record before submitting. Skill damage never feeds a second basic.
                pending().insert(
                    key,
                    Sequence {
                        target,
                        strike: Strike::Slash { submitted: now },
                    },
                );
                if !sim.checked_deal_damage_typed(owner, target, raw, DamageTypeV1::Ad, AttackTypeV1::Skill)
                {
                    forget(key);
                }
            }
        }
        Strike::Slash { submitted } if !packet_is_current(submitted, now) => forget(key),
        Strike::Heal(hit) if now > hit.tick => {
            forget(key);
            let Some(victim) = sim.get_entity(target) else {
                return;
            };
            let heal = (hit.confirmed_loss(now, victim.hp().0) / 2).min(35);
            if let Some(caster) = sim.get_entity(owner).filter(|e| e.is_alive()) {
                let (hp, max) = caster.hp();
                let heal = heal.min(max.saturating_sub(hp));
                if heal > 0 {
                    trace(
                        sim,
                        owner,
                        format_args!("slash_heal target={target} amount={heal}"),
                    );
                    sim.checked_heal(owner, owner, heal);
                }
            }
        }
        _ => (),
    }
}

#[derive(Clone, Copy)]
pub(super) struct Basic;

impl StableEffectType for Basic {
    fn apply(&self, sim: &mut StableSim<'_>, seed: u64, owner: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() || sun::blocked(sim, owner, false) {
            return;
        }
        let target = input.target_id;
        let Some(kind) = target_kind(sim, owner, target) else {
            return;
        };
        let Some(stat) = sim.get_entity(owner).map(|e| e.stat()) else {
            return;
        };
        let key = entity_key_ro(sim, owner);
        if super::skills::busy(key) {
            return;
        }
        let adjusted_crit = can_trigger_slash(kind);
        let crit = adjusted_crit && rolls_crit(seed, stat.crit_chance);
        {
            let mut states = pending();
            // The previous swing and any queued follow-up own this action slot.
            if states.contains_key(&key) {
                return;
            }
            states.insert(
                key,
                Sequence {
                    target,
                    strike: Strike::Basic {
                        submitted: sim.tick(),
                        slash: crit.then(|| 30 + stat.attack * 45 / 100),
                        adjusted_crit,
                    },
                },
            );
        }
        if adjusted_crit {
            sim.add_buff(
                owner,
                &BuffV1 {
                    crit_chance: if crit { 100 } else { -1_000 },
                    ..BuffV1::timed(CRIT_SCOPE, 3)
                },
            );
        }
        // Native physical basics double on crit in the supported host.
        // Keep that flag for items while moving the bonus into the follow-up.
        trace(
            sim,
            owner,
            format_args!(
                "basic_submit target={target} kind={kind:?} chance={} crit={crit} attack={}",
                stat.crit_chance, stat.attack
            ),
        );
        let raw = if crit {
            stat.attack.div_ceil(2)
        } else {
            stat.attack
        };
        if !sim.checked_deal_damage_typed(
            owner,
            target,
            raw,
            DamageTypeV1::Ad,
            AttackTypeV1::BaseAttack,
        ) {
            forget(key);
            if adjusted_crit {
                clear_crit(sim, owner);
            }
        }
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (stat.attack, 0)
    }
}

impl StableAction for Basic {
    fn clone_box(&self) -> Box<dyn StableAction> {
        Box::new(*self)
    }
    fn duration(&self) -> usize {
        ANIMATION_TICKS as usize
    }
    fn cooltime(&self, _: &StatV1, _: usize) -> usize {
        62
    }
    fn casting_target(&self) -> CastingTargetV1 {
        CastingTargetV1::Enemy
    }
    fn description(&self) -> String {
        format!("#asset/base/text/champion?description.{ID}.attack")
    }
    fn effect(&self) -> Option<StableEffectSpec> {
        Some(StableEffectSpec {
            range: MELEE_RANGE,
            growth_range: 0,
            start_timing: BASIC_CONTACT,
            casting: CastingTypeV1::Targeting,
            target: self.casting_target(),
            attack_type: AttackTypeV1::BaseAttack,
            effect: Box::new(*self),
        })
    }

    fn can_activate(&self, sim: &StableSim<'_>, owner: usize) -> bool {
        let key = entity_key_ro(sim, owner);
        !busy(key) && !super::skills::busy(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_seed_rolls_once_at_the_effective_crit_chance() {
        assert!(!rolls_crit(0, 0));
        assert!(rolls_crit(0, 100));
        assert!(rolls_crit(u64::MAX, 100));
        let landed = (0..10_000).filter(|seed| rolls_crit(*seed, 30)).count();
        assert!((2_800..=3_200).contains(&landed));
    }
    #[test]
    fn delayed_damage_cannot_claim_an_old_swing() {
        assert!(packet_is_current(9, 9));
        assert!(packet_is_current(9, 10));
        assert!(!packet_is_current(9, 11));
    }
    #[test]
    fn lane_and_jungle_targets_allow_the_slash_without_enabling_structure_procs() {
        assert!(can_trigger_slash(EntityKindV1::Champion));
        assert!(can_trigger_slash(EntityKindV1::Minion));
        assert!(can_trigger_slash(EntityKindV1::Jungle));
        assert!(!can_trigger_slash(EntityKindV1::Tower));
        assert!(!can_trigger_slash(EntityKindV1::Nexus));
    }
}

use crate::domain::DomainOps as _;
