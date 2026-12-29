//! Nana on the 0.7.4 host, using the existing ABI 10 contract.
use crate::{
    audio, distance, entity_key, entity_key_ro, path_is_clear, units, world_u64, EntityKey, Grid,
};
use mod_api_stable::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex};

const GIFT_FORM: usize = 90;
const GIFT_HEAL_INTERVAL: usize = 15;
const GIFT_COOLDOWN: usize = 90 * 60;
const GIFT_ACTIVE: &str = "mlbb_nana_gift_active";
const GIFT_READY: &str = "mlbb_nana_gift_ready";
const GIFT_IDLE: &str = "mlbb_nana_gift_idle";
const GIFT_LEFT: &str = "mlbb_nana_gift_left";
const GIFT_RIGHT: &str = "mlbb_nana_gift_right";

#[derive(Default)]
struct Gift {
    ready_at: usize,
    active: Option<Form>,
}

struct Form {
    end: usize,
    recovery: usize,
    paid: usize,
}

impl Gift {
    fn trigger(&mut self, now: usize, hp: usize, shield: usize, damage: usize) -> bool {
        if hp == 0 || now < self.ready_at || damage.saturating_sub(shield) < hp {
            return false;
        }
        self.ready_at = now.saturating_add(GIFT_COOLDOWN);
        true
    }
}

impl Form {
    fn due_healing(&mut self, now: usize) -> usize {
        let elapsed = GIFT_FORM.saturating_sub(self.end.saturating_sub(now));
        let paid_through = elapsed / GIFT_HEAL_INTERVAL * GIFT_HEAL_INTERVAL;
        let earned = self.recovery * paid_through / GIFT_FORM;
        let due = earned.saturating_sub(self.paid);
        self.paid = earned;
        due
    }
}

#[derive(Default)]
struct Nana {
    gift: Gift,
    owner: Option<EntityKey>,
    body: body::Body,
}

fn has_buff(entity: &StableEntity<'_, '_>, name: &str) -> bool {
    (0..entity.buff_count())
        .filter_map(|index| entity.buff_at(index))
        .any(|buff| buff.name() == name)
}

fn visual_context(sim: &StableSim<'_>) -> bool {
    !matches!(
        sim.sim_origin()
            .and_then(|origin| SimOriginKindV1::from_code(origin.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    )
}

fn view(sim: &mut StableSim<'_>, owner: usize, name: &str, pos: (u64, u64), ticks: u64) {
    if visual_context(sim) {
        sim.play_view_effect(name, owner, &InputTargetV1::pos(pos.0, pos.1), 0, 0, ticks);
    }
}

fn sound(sim: &mut StableSim<'_>, owner: usize, name: &str, cue: usize) {
    if audio::voice_in_visible_match(sim) {
        audio::play_throttled_sfx(sim, owner, name, cue, &InputTargetV1::target(owner));
    }
}

fn trace(sim: &StableSim<'_>, message: std::fmt::Arguments<'_>) {
    use std::io::Write;
    use std::sync::LazyLock;
    static ENABLED: LazyLock<bool> =
        LazyLock::new(|| std::env::var_os("MLBB_NANA_TRACE").is_some());
    if *ENABLED {
        if let Ok(mut out) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("mlbb_nana_trace.log")
        {
            let origin = sim.sim_origin().map(|origin| origin.kind);
            let _ = writeln!(out, "{} origin={origin:?} {message}", sim.tick());
        }
    }
}

impl StablePassive for Nana {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize) {
        self.gift.active = None;
        let key = entity_key(sim, owner);
        if let Some(previous) = self.owner.replace(key) {
            take_actions(previous);
        }
        take_actions(key);
        if let Some(actor) = sim.get_entity(owner) {
            let (position, left) = (actor.pos(), actor.team() != 0);
            self.body.spawn(sim, owner, position, left);
        }
        if sim.tick() >= self.gift.ready_at {
            sim.add_buff(owner, &BuffV1::named(GIFT_READY));
        }
    }

    fn on_damaged(
        &mut self,
        sim: &mut StableSim<'_>,
        _: usize,
        owner: usize,
        attacker: usize,
        damage: usize,
    ) {
        let now = sim.tick();
        let Some(actor) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
            return;
        };
        let (hp, max_hp) = actor.hp();
        let shield = actor.shield();
        let position = actor.pos();
        // Existing saves and suppression retain their own priority.
        if (0..actor.buff_count())
            .filter_map(|i| actor.buff_at(i))
            .any(|buff| buff.undying || buff.name() == "mlbb_franco_ult_grip")
            || !self.gift.trigger(now, hp, shield, damage)
        {
            if self.gift.active.is_none() && damage > shield {
                self.body.hit(now);
            }
            return;
        }

        self.gift.active = Some(Form {
            end: now.saturating_add(GIFT_FORM),
            recovery: max_hp / 10,
            paid: 0,
        });
        sim.entity_remove_buff(owner, GIFT_READY);
        sim.entity_clear_cc(owner);
        sim.apply_cc(
            owner,
            &CcV1::of_kind(CcKindV1::BlockAttack, GIFT_FORM as u64),
        );
        sim.apply_cc(
            owner,
            &CcV1::of_kind(CcKindV1::BlockSkill, GIFT_FORM as u64),
        );
        self.body.entered_gift(sim, owner);
        sim.add_buff(
            owner,
            &BuffV1 {
                undying: true,
                damaged_reduce: 100,
                move_speed_mult: 30,
                ..BuffV1::timed(GIFT_ACTIVE, GIFT_FORM)
            },
        );
        view(sim, owner, "nana_transform", position, 20);
        sound(sim, owner, "mlbb_nana_sfx_gift", 3700);
        trace(sim, format_args!("gift entry owner={owner} attacker={attacker} hp={hp}/{max_hp} shield={shield} hit={damage} at={position:?}"));
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        self.gift.active = None;
        if let Some(key) = self.owner.take() {
            self.body.clear(sim, key.entity_id);
            take_actions(key);
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let now = sim.tick();
        let Some(actor) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
            return;
        };
        let position = actor.pos();
        let serialized_form = has_buff(&actor, GIFT_ACTIVE);
        let ready = has_buff(&actor, GIFT_READY);
        let mut transformed = serialized_form;
        if let Some(form) = &mut self.gift.active {
            let amount = form.due_healing(now);
            if amount > 0 {
                let (hp, max_hp) = actor.hp();
                let applied = amount.min(max_hp.saturating_sub(hp));
                if applied > 0 {
                    sim.checked_heal(owner, owner, applied);
                    trace(sim, format_args!("gift heal owner={owner} before={hp}/{max_hp} applied={applied}"));
                }
            }
            transformed = now < form.end;
            if !transformed {
                self.gift.active = None;
                view(sim, owner, "nana_transform", position, 20);
                let hp = sim.get_entity(owner).map(|actor| actor.hp());
                trace(sim, format_args!("gift exit owner={owner} hp={hp:?}"));
            }
        } else if now >= self.gift.ready_at && !ready {
            sim.add_buff(owner, &BuffV1::named(GIFT_READY));
        }
        let cue = skills::take_cue(sim, owner);
        self.body.update(sim, owner, position, transformed, cue);
        update_actions(sim, owner);
    }
}

mod body;
mod skills;
use skills::{take_actions, update_actions};

pub(crate) fn register(module: &mut StableMod) {
    module.add_native_passive("mlbb_heroes:mlbb_nana_passive", Nana::default());
    skills::register(module);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gift_spends_once_on_unshielded_lethal_damage() {
        let mut gift = Gift::default();
        assert!(!gift.trigger(25, 80, 20, 99));
        assert!(gift.trigger(25, 80, 20, 100));
        assert!(!gift.trigger(25, 1, 0, 100));
        assert!(!gift.trigger(25 + GIFT_COOLDOWN - 1, 1, 0, 100));
        assert!(!gift.trigger(25 + GIFT_COOLDOWN, 0, 0, 100));
        assert!(gift.trigger(25 + GIFT_COOLDOWN, 1, 0, 100));
    }

    #[test]
    fn recovery_does_not_pay_extra_on_duplicate_or_late_ticks() {
        let mut form = Form {
            end: 100 + GIFT_FORM,
            recovery: 83,
            paid: 0,
        };
        assert_eq!(form.due_healing(100), 0);
        let first = form.due_healing(145);
        assert_eq!(form.due_healing(145), 0);
        assert_eq!(first + form.due_healing(196), 83);
        assert_eq!(form.due_healing(197), 0);
    }

    #[test]
    fn gift_pays_the_exact_snapshot_in_six_pulses() {
        let mut form = Form { end: 190, recovery: 108, paid: 0 };
        let pulses: Vec<_> = (100..=190).filter_map(|tick| {
            let amount = form.due_healing(tick);
            (amount > 0).then_some((tick, amount))
        }).collect();
        assert_eq!(pulses, [(115, 18), (130, 18), (145, 18), (160, 18), (175, 18), (190, 18)]);
    }

    use crate::hanzo::tests::Host;

    fn body_names(host: &mut Host, owner: usize) -> Vec<String> {
        host.sim(|sim| {
            let entity = sim.get_entity(owner).unwrap();
            (0..entity.buff_count())
                .filter_map(|i| entity.buff_at(i))
                .filter_map(|buff| {
                    let name = buff.name();
                    (name.starts_with("mlbb_nana_body_")
                        || [GIFT_IDLE, GIFT_LEFT, GIFT_RIGHT].contains(&name))
                    .then(|| name.to_owned())
                })
                .collect()
        })
    }

    #[test]
    fn gift_swaps_the_only_body_until_expiry_and_does_not_bind_movement() {
        let mut host = Host::new();
        let mut nana = Nana::default();
        host.now = 100;
        host.sim(|sim| {
            nana.on_spawn(sim, 0, 1);
            sim.entity_set_hp(1, 28);
        });
        assert_eq!(body_names(&mut host, 1), ["mlbb_nana_body_idle"]);
        host.sim(|sim| nana.on_damaged(sim, 0, 1, 2, 111));
        assert_eq!(body_names(&mut host, 1), [GIFT_IDLE]);
        assert_eq!(
            host.cc.iter().map(|(_, c)| c.kind).collect::<Vec<_>>(),
            [CcKindV1::BlockAttack.code(), CcKindV1::BlockSkill.code()]
        );
        assert!(host.sim(|sim| {
            let nana = sim.get_entity(1).unwrap();
            nana.is_targetable() && has_buff(&nana, GIFT_ACTIVE)
        }));

        host.now = 101;
        host.set_unit_position(1, (204_000, 200_000));
        host.sim(|sim| {
            nana.on_update(sim, 0, 0, 1);
            nana.on_update(sim, 0, 0, 1);
        });
        assert_eq!(body_names(&mut host, 1), [GIFT_RIGHT]);
        host.now = 102;
        host.set_unit_position(1, (201_500, 200_000));
        host.sim(|sim| nana.on_update(sim, 0, 0, 1));
        assert_eq!(body_names(&mut host, 1), [GIFT_LEFT]);

        host.now = 189;
        host.sim(|sim| nana.on_update(sim, 0, 0, 1));
        assert_eq!(body_names(&mut host, 1), [GIFT_IDLE]);
        host.now = 190;
        host.sim(|sim| nana.on_update(sim, 0, 0, 1));
        assert_eq!(body_names(&mut host, 1), ["mlbb_nana_body_idle_left"]);
        assert!(nana.gift.active.is_none());
        assert_eq!(host.sim(|sim| sim.get_entity(1).unwrap().hp().0), 98);
    }

    #[test]
    fn the_normal_release_draws_one_body_and_the_death_handler_cleans_it() {
        let mut host = Host::new();
        let mut nana = Nana::default();
        let mut body = body::Body::default();
        host.now = 40;
        host.sim(|sim| {
            nana.on_spawn(sim, 0, 1);
            body.update(
                sim,
                1,
                (200_000, 200_000),
                false,
                Some(body::Cue {
                    motion: body::Motion::Skill,
                    left: Some(true),
                    tick: 40,
                }),
            );
        });
        assert_eq!(
            body_names(&mut host, 1),
            ["mlbb_nana_body_skill_release_left"]
        );
        nana.body = body;
        host.now = 54;
        host.sim(|sim| nana.on_update(sim, 0, 0, 1));
        assert_eq!(body_names(&mut host, 1), ["mlbb_nana_body_idle_left"]);
        host.sim(|sim| nana.on_dead(sim, 1));
        assert!(body_names(&mut host, 1).is_empty());
    }
}

use crate::domain::DomainOps as _;
