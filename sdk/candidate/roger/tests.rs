use super::*;
use crate::hanzo::tests::Host;

#[test]
fn damage_and_defeat_use_the_current_form_and_last_facing() {
    for (form, left) in [(Form::Human, false), (Form::Human, true), (Form::Wolf, false), (Form::Wolf, true)] {
        let mut host = Host::new();
        let mut passive = Passive::default();
        host.sim(|sim| {
            passive.on_spawn(sim, 0, 1);
            if form == Form::Wolf {
                sim.add_buff(1, &BuffV1::named(WOLF));
            }
        });
        let x = if left { 190_000 } else { 210_000 };
        host.set_unit_position(1, (x, 200_000));
        let hit = format!("{ID}_body_{}_hit{}", form.tag(), if left { "_left" } else { "" });
        host.now = 1;
        host.sim(|sim| {
            passive.on_damaged(sim, 0, 1, 2, 10);
            passive.on_update(sim, 0, 0, 1);
            assert!(has_buff(&sim.get_entity(1).unwrap(), &hit));
        });
        host.now += body::HIT_TICKS - 1;
        host.sim(|sim| {
            passive.on_update(sim, 0, 0, 1);
            assert!(has_buff(&sim.get_entity(1).unwrap(), &hit));
        });
        host.now += 1;
        host.sim(|sim| {
            passive.on_update(sim, 0, 0, 1);
            assert!(!has_buff(&sim.get_entity(1).unwrap(), &hit));
        });

        host.set_unit_position(1, (x, 198_000));
        host.sim(|sim| {
            sim.deal_damage_typed(2, 1, 1_000, DamageTypeV1::Ad, AttackTypeV1::Skill);
            passive.on_update(sim, 0, 0, 1);
            passive.on_dead(sim, 0);
            passive.on_dead(sim, 0);
        });
        let facing = if left { "left" } else { "right" };
        assert_eq!(host.effects, [(format!("{ID}_defeat_{}_{facing}", form.tag()), (x, 198_000), 0)]);
    }
}

#[test]
fn combat_voice_uses_native_events_and_the_shared_gate() {
    for (origin, allowed) in [
        (SimOriginKindV1::Unknown, true),
        (SimOriginKindV1::ClientMatchView, true),
        (SimOriginKindV1::ClientSpectate, true),
        (SimOriginKindV1::ClientReplay, true),
        (SimOriginKindV1::ServerPresim, false),
        (SimOriginKindV1::Tool, false),
    ] {
        let mut host = Host::new();
        host.set_test_origin(origin);
        host.now = 120;
        host.sim(|sim| {
            voice(sim, 1, "skill", "archer_attack", 1098);
            voice(sim, 1, "skill", "archer_attack", 1098);
        });
        assert_eq!(
            host.played_sfx.iter().filter(|cue| cue.as_str() == "mlbb_roger_voice_skill").count(),
            usize::from(allowed),
            "{origin:?}"
        );
        if !allowed {
            assert!(host.played_sfx.is_empty(), "{origin:?}");
        }
    }
}

#[test]
fn both_forms_use_the_same_entity_and_keep_the_native_clocks() {
    let mut host = Host::new();
    let mut passive = Passive::default();
    host.set_test_skill1_remaining(310);
    host.set_test_skill2_clock(600, 420);
    host.sim(|sim| {
        sim.entity_set_hp(1, 497);
        passive.on_spawn(sim, 0, 1);
        assert_eq!(form(sim, 1), Form::Human);
        Cast::Switch.apply(sim, 0, 1, InputTargetV1::dir(100_000, 0));
    });
    let key = passive.owner.unwrap();
    for now in 1..=6 {
        host.now = now;
        host.sim(|sim| passive.on_update(sim, 0, 0, 1));
    }
    host.sim(|sim| {
        assert_eq!(form(sim, 1), Form::Wolf);
        assert_eq!(entity_key_ro(sim, 1), key);
        let e = sim.get_entity(1).unwrap();
        assert_eq!(e.hp().0, 497);
        assert_eq!(e.cooldown(SkillSlotV1::Skill).unwrap().remaining, 310);
        assert_eq!(e.cooldown(SkillSlotV1::Skill2).unwrap().remaining, 420);
    });
    host.now = 480;
    host.sim(|sim| Cast::Switch.apply(sim, 0, 1, InputTargetV1::dir(-100_000, 0)));
    for now in 481..=486 {
        host.now = now;
        host.sim(|sim| passive.on_update(sim, 0, 0, 1));
    }
    host.sim(|sim| {
        assert_eq!(form(sim, 1), Form::Human);
        assert_eq!(entity_key_ro(sim, 1), key);
        assert_eq!(sim.get_entity(1).unwrap().hp().0, 497);
        assert_eq!(
            sim.get_entity(1)
                .unwrap()
                .cooldown(SkillSlotV1::Skill)
                .unwrap()
                .remaining,
            310
        );
    });
}

#[test]
fn human_flight_applies_one_basic_and_wolf_cannot_attack_from_gun_range() {
    let mut host = Host::new();
    host.capture_projectiles = true;
    host.set_test_attack(1, 92);
    host.set_unit_position(2, (252_000, 200_000));
    let mut passive = Passive::default();
    host.now = 40;
    host.sim(|sim| {
        passive.on_spawn(sim, 0, 1);
        Cast::Basic.apply(sim, 0, 1, InputTargetV1::target(2));
        assert_eq!(sim.get_entity(2).unwrap().hp().0, 700);
    });
    assert_eq!(host.projectiles.len(), 1);
    assert_eq!(host.projectiles[0].0, "mlbb_roger_projectile_basic");
    host.now += 8;
    host.sim(|sim| {
        for _ in 0..2 {
            Cast::BasicImpact.apply(sim, 0, 1, InputTargetV1::target(2));
        }
        assert_eq!(sim.get_entity(2).unwrap().hp().0, 587);
        sim.add_buff(1, &BuffV1::named(WOLF));
    });
    host.now += 62;
    host.sim(|sim| {
        Cast::Basic.apply(sim, 0, 1, InputTargetV1::target(2));
        assert_eq!(sim.get_entity(2).unwrap().hp().0, 587);
    });
    host.set_unit_position(2, (223_000, 200_000));
    host.now += 62;
    host.sim(|sim| {
        Cast::Basic.apply(sim, 0, 1, InputTargetV1::target(2));
        assert_eq!(sim.get_entity(2).unwrap().hp().0, 492);
    });
    assert_eq!(host.typed.len(), 2);
}

#[test]
fn open_fire_releases_two_shots_and_applies_the_curse_once_per_target() {
    let mut host = Host::new();
    host.capture_projectiles = true;
    host.set_test_attack(1, 92);
    let mut passive = Passive::default();
    host.now = 50;
    host.sim(|sim| {
        passive.on_spawn(sim, 0, 1);
        Cast::Skill.apply(sim, 0, 1, InputTargetV1::dir(100_000, 0));
    });
    assert_eq!(host.projectiles.len(), 1);
    host.now = 55;
    host.sim(|sim| {
        passive.on_update(sim, 0, 0, 1);
        Cast::NetImpact.apply(sim, 0, 1, InputTargetV1::target(2));
        assert_eq!(sim.get_entity(2).unwrap().hp().0, 611);
        assert!(has_buff(&sim.get_entity(2).unwrap(), "mlbb_roger_net"));
    });
    assert_eq!(host.projectiles.len(), 1);
    host.now = 56;
    host.sim(|sim| passive.on_update(sim, 0, 0, 1));
    assert_eq!(host.projectiles.len(), 2);
    host.now = 60;
    host.sim(|sim| {
        for _ in 0..2 {
            Cast::BulletImpact.apply(sim, 0, 1, InputTargetV1::target(2));
        }
        assert_eq!(sim.get_entity(2).unwrap().hp().0, 414);
        assert!(has_buff(&sim.get_entity(2).unwrap(), "mlbb_roger_shred"));
    });
}

#[test]
fn pounce_lands_once_and_howl_checks_vision_and_real_health() {
    let mut host = Host::new();
    host.set_test_attack(1, 92);
    host.set_unit_position(2, (233_000, 200_000));
    let mut passive = Passive::default();
    host.now = 40;
    host.sim(|sim| {
        passive.on_spawn(sim, 0, 1);
        sim.add_buff(1, &BuffV1::named(WOLF));
        sim.entity_set_hp(2, 270);
        Cast::Skill2.apply(sim, 0, 1, InputTargetV1::NONE);
        assert!(has_buff(&sim.get_entity(1).unwrap(), HUNT));
        Cast::Skill.apply(sim, 0, 1, InputTargetV1::dir(100_000, 0));
        assert!(has_buff(&sim.get_entity(1).unwrap(), GUARD));
    });
    host.now += 4;
    host.sim(|sim| {
        passive.on_update(sim, 0, 0, 1);
        passive.on_update(sim, 0, 0, 1);
        assert_eq!(sim.get_entity(2).unwrap().hp().0, 13);
    });
    host.set_test_visibility(false);
    host.now += 4;
    host.sim(|sim| {
        update_hunt(sim, 1, 0, (200_000., 200_000.));
        assert!(!has_buff(&sim.get_entity(1).unwrap(), HUNT));
    });
}

#[test]
fn wolf_entry_and_pounce_apply_their_separate_hit_values() {
    let mut host = Host::new();
    let mut passive = Passive::default();
    host.set_test_attack(1, 116);
    host.set_unit_position(2, (231_000, 200_000));
    host.now = 10;
    host.sim(|sim| {
        passive.on_spawn(sim, 0, 1);
        Cast::Switch.apply(sim, 0, 1, InputTargetV1::dir(100_000, 0));
    });
    for now in 11..=16 {
        host.now = now;
        host.sim(|sim| passive.on_update(sim, 0, 0, 1));
    }
    host.sim(|sim| {
        assert_eq!(form(sim, 1), Form::Wolf);
        assert_eq!(sim.get_entity(2).unwrap().hp().0, 550);
        sim.entity_set_hp(2, 700);
    });

    host.set_unit_position(2, (250_000, 200_000));
    crate::hanzo::tests::add_unit(&mut host, 3, EntityKindV1::Champion, 1, (265_000, 200_000));
    host.now = 40;
    host.sim(|sim| Cast::Skill.apply(sim, 0, 1, InputTargetV1::dir(100_000, 0)));
    for now in [44, 47] {
        host.now = now;
        host.sim(|sim| passive.on_update(sim, 0, 0, 1));
    }
    host.sim(|sim| {
        assert_eq!(sim.get_entity(2).unwrap().hp().0, 425);
        assert_eq!(sim.get_entity(3).unwrap().hp().0, 508);
    });
}

#[test]
fn curse_scales_in_opposite_directions_and_caps_non_champion_damage() {
    assert_eq!(curse(Form::Human, EntityKindV1::Champion, (750, 1000)), 22);
    assert_eq!(curse(Form::Wolf, EntityKindV1::Champion, (750, 1000)), 7);
    assert_eq!(curse(Form::Human, EntityKindV1::Jungle, (5000, 5000)), 30);
    assert_eq!(curse(Form::Wolf, EntityKindV1::Minion, (100, 900)), 18);
    assert_eq!(curse(Form::Human, EntityKindV1::Tower, (5000, 5000)), 0);
}
