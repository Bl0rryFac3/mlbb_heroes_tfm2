use super::*;
use crate::hanzo::tests::{add_unit, Host};

mod observations;

fn host() -> Host {
    let mut host = Host::new();
    host.capture_projectiles = true;
    host.set_test_skill2_clock(660, 0);
    host
}

fn at(host: &mut Host, id: usize) -> (u64, u64) {
    host.sim(|sim| sim.get_entity(id).unwrap().pos())
}

fn tick(host: &mut Host, now: usize) {
    host.now = now;
    host.sim(|sim| Passive::default().on_update(sim, 0, 1, 1));
}

fn cast(host: &mut Host, cast: Cast, input: InputTargetV1) {
    host.sim(|sim| cast.apply(sim, 0, 1, input));
}

fn land(host: &mut Host, shot: shots::Shot, id: usize) {
    host.sim(|sim| shot.apply(sim, 0, 1, InputTargetV1::target(id)));
}

fn buff(host: &mut Host, id: usize, name: &str) -> Vec<BuffV1> {
    host.sim(|sim| {
        let entity = sim.get_entity(id).unwrap();
        (0..entity.buff_count())
            .filter_map(|i| entity.buff_at(i))
            .filter(|buff| buff.name() == name)
            .collect()
    })
}

#[test]
fn escape_returns_to_exact_origin_and_keeps_its_first_cooldown() {
    let mut host = host();
    let origin = at(&mut host, 1);
    let aim = InputTargetV1::pos(origin.0 + 20_000, origin.1);
    host.now = 10;
    host.set_test_skill2_clock(660, 654);
    cast(&mut host, Cast::Escape, aim);
    assert_eq!(at(&mut host, 1), (origin.0 + 20_000, origin.1));
    tick(&mut host, 11);
    assert_eq!(host.cooldown_reductions.last().unwrap().2, usize::MAX);
    tick(&mut host, 40);
    let speed = buff(&mut host, 1, "mlbb_harley_escape_speed");
    assert_eq!(speed[0].move_speed_mult, 20);
    host.set_test_skill2_clock(660, 654);
    cast(&mut host, Cast::Escape, aim);
    assert_eq!(at(&mut host, 1), origin);
    assert_eq!(buff(&mut host, 1, "mlbb_harley_escape_speed"), speed);
    host.set_test_skill2_clock(660, 653);
    tick(&mut host, 41);
    assert_eq!(host.cooldown_reductions.last().unwrap().2, 30);
    host.now = 42;
    cast(&mut host, Cast::Escape, aim);
    assert_eq!(at(&mut host, 1), origin);
}

#[test]
fn escape_rejects_rooted_recall_and_rejects_blink_until_expired_cycle_ends() {
    let mut host = host();
    let origin = at(&mut host, 1);
    let aim = InputTargetV1::pos(origin.0 + 20_000, origin.1);
    cast(&mut host, Cast::Escape, aim);
    let outbound = at(&mut host, 1);
    tick(&mut host, 1);
    host.set_test_actor_cc(1, Some(CcV1::of_kind(CcKindV1::Bind, 30)));
    host.now = 5;
    cast(&mut host, Cast::Escape, aim);
    assert_eq!(at(&mut host, 1), outbound);
    tick(&mut host, 6);
    assert_eq!(host.cooldown_reductions.len(), 2);
    host.set_test_actor_cc(1, None);
    tick(&mut host, 210);
    cast(&mut host, Cast::Escape, aim);
    assert_eq!(at(&mut host, 1), outbound);
    tick(&mut host, 660);
    cast(
        &mut host,
        Cast::Escape,
        InputTargetV1::pos(origin.0, origin.1),
    );
    assert_eq!(at(&mut host, 1), origin);
}

#[test]
fn ring_tracks_moving_champion_and_banks_only_confirmed_own_damage_once() {
    let mut host = host();
    add_unit(&mut host, 3, EntityKindV1::Minion, 1, (209_000, 200_000));
    add_unit(&mut host, 4, EntityKindV1::Champion, 0, (207_000, 200_000));
    cast(&mut host, Cast::Ring, InputTargetV1::target(3));
    assert!(host.projectiles.is_empty());
    cast(&mut host, Cast::Ring, InputTargetV1::target(2));
    let spec = &host.projectiles[0].2;
    assert_eq!(spec.move_kind, ProjectileMoveKindV1::Target.code());
    assert_eq!(spec.casting_target, CastingTargetV1::EnemyChampion.code());
    land(&mut host, shots::Shot::Ring, 3);
    assert!(host.damage_packets().is_empty());
    host.now = 7;
    land(&mut host, shots::Shot::Ring, 2);
    land(&mut host, shots::Shot::Ring, 2);
    assert_eq!(host.damage_packets().len(), 1);
    host.set_test_shield(2, 40);
    cast(&mut host, Cast::Basic, InputTargetV1::target(2));
    land(&mut host, shots::Shot::Basic, 2);
    host.sim(|sim| {
        sim.deal_damage(4, 2, 30, 0, AttackTypeV1::Skill);
        sim.heal(4, 2, 50);
    });
    host.set_unit_position(2, (246_000, 201_000));
    tick(&mut host, 246);
    assert_eq!(host.damage_packets().len(), 3);
    tick(&mut host, 247);
    tick(&mut host, 248);
    assert_eq!(host.damage_packets().len(), 4);
    assert_eq!(
        host.damage_packets()[3].1,
        65 + (shots::basic(110, 0) - 40) / 4
    );
    assert!(host.effects.iter().any(|(name, point, _)| {
        name == "mlbb_harley_detonation" && *point == (246_000, 201_000)
    }));
}

#[test]
fn ring_fog_suppresses_view_and_target_death_cancels_mark() {
    let mut host = host();
    cast(&mut host, Cast::Ring, InputTargetV1::target(2));
    land(&mut host, shots::Shot::Ring, 2);
    host.set_test_visibility(false);
    tick(&mut host, 240);
    assert_eq!(host.damage_packets().len(), 2);
    assert!(!host
        .effects
        .iter()
        .any(|(name, _, _)| name == "mlbb_harley_detonation"));
    let mut host = self::host();
    cast(&mut host, Cast::Ring, InputTargetV1::target(2));
    land(&mut host, shots::Shot::Ring, 2);
    host.sim(|sim| sim.deal_damage(1, 2, 1000, 0, AttackTypeV1::Item));
    tick(&mut host, 240);
    assert_eq!(host.damage_packets().len(), 2);
}

#[test]
fn confirmed_loss_excludes_shield_absorption_and_caps_overkill_and_nested_damage() {
    assert_eq!(confirmed_hp_loss(200, 200, 80), 0);
    assert_eq!(confirmed_hp_loss(20, 0, 80), 20);
    assert_eq!(confirmed_hp_loss(200, 100, 30), 30);
    assert_eq!(shots::burst(0, 1000), 175);
}

#[test]
fn magic_basics_use_one_native_packet_while_structure_hits_stay_physical() {
    for (kind, raw, stackable) in [
        (EntityKindV1::Champion, shots::basic(110, 0), true),
        (EntityKindV1::Minion, shots::basic(110, 0), true),
        (EntityKindV1::Jungle, shots::basic(110, 0), true),
        (EntityKindV1::Epic, shots::basic(110, 0), true),
        (EntityKindV1::Serpen, shots::basic(110, 0), true),
        (EntityKindV1::Summon, shots::basic(110, 0), true),
        (EntityKindV1::Tower, 110, false),
        (EntityKindV1::Nexus, 110, false),
    ] {
        let mut host = host();
        host.set_unit_position(2, (252_000, 200_000));
        host.set_unit_kind(2, kind);
        cast(&mut host, Cast::Basic, InputTargetV1::target(2));
        assert_eq!(host.projectiles.len(), 1);
        assert_eq!(
            host.projectiles[0].2.attack_type,
            AttackTypeV1::BaseAttack.code()
        );
        land(&mut host, shots::Shot::Basic, 2);
        land(&mut host, shots::Shot::Basic, 2);
        assert_eq!(
            host.damage_packets(),
            &[(2, raw, AttackTypeV1::BaseAttack.code(), 0)]
        );
        assert_eq!(buff(&mut host, 1, SWIFT).len(), usize::from(stackable));
        assert_eq!(buff(&mut host, 2, EXPOSED).len(), usize::from(stackable));
    }
}

#[test]
fn magic_master_stacks_refresh_at_five_and_ignore_fully_shielded_hits() {
    let mut host = host();
    host.set_test_shield(2, 1000);
    cast(&mut host, Cast::Basic, InputTargetV1::target(2));
    land(&mut host, shots::Shot::Basic, 2);
    assert!(buff(&mut host, 1, SWIFT).is_empty());
    host.set_test_shield(2, 0);
    for _ in 0..6 {
        cast(&mut host, Cast::Basic, InputTargetV1::target(2));
        land(&mut host, shots::Shot::Basic, 2);
    }
    assert_eq!(buff(&mut host, 1, SWIFT).len(), 5);
    assert!(buff(&mut host, 2, EXPOSED)
        .iter()
        .all(|b| b.duration_tick == 180 && b.magic_resistance == -2));
}

#[test]
fn cards_use_first_contacts_for_each_direction_and_reset_falloff_per_target() {
    let mut host = host();
    host.set_unit_position(2, (215_000, 200_000));
    add_unit(&mut host, 3, EntityKindV1::Minion, 1, (260_000, 200_000));
    cast(&mut host, Cast::Cards, InputTargetV1::dir(100_000, 0));
    tick(&mut host, 0);
    // Three cards can hit a close target at once. Moving the target exposes the rear target.
    host.set_unit_position(2, (215_000, 248_000));
    for now in 1..=33 {
        tick(&mut host, now);
    }
    let near: Vec<_> = host.damage_packets().iter().filter(|p| p.0 == 2).collect();
    let far: Vec<_> = host.damage_packets().iter().filter(|p| p.0 == 3).collect();
    assert_eq!(near.len(), 3);
    assert!(far.len() >= 2 && far.iter().take(3).all(|p| p.1 == cards::raw(0)));
    for angle in [
        "mlbb_harley_card_35",
        "mlbb_harley_card_0",
        "mlbb_harley_card_1",
    ] {
        assert!(host.effects.iter().any(|(name, _, _)| name == angle));
    }
}

#[test]
fn cards_fall_off_after_three_hits_and_interrupt_future_waves() {
    let mut host = host();
    cast(&mut host, Cast::Cards, InputTargetV1::dir(100_000, 0));
    for now in 0..=31 {
        tick(&mut host, now);
    }
    let damage: Vec<_> = host.damage_packets().iter().map(|hit| hit.1).collect();
    assert_eq!(damage, [38, 38, 38, 19, 19, 19, 19, 19, 19]);
    let mut host = self::host();
    host.set_test_origin(SimOriginKindV1::ServerPresim);
    cast(&mut host, Cast::Cards, InputTargetV1::dir(100_000, 0));
    tick(&mut host, 0);
    host.set_test_actor_cc(1, Some(CcV1::of_kind(CcKindV1::Stun, 60)));
    for now in 1..=31 {
        tick(&mut host, now);
    }
    assert_eq!(host.damage_packets().len(), 3);
    assert!(host.effects.is_empty());
}

#[test]
fn escape_clears_hat_and_preserves_deadline_after_respawn() {
    let mut host = host();
    let mut passive = Passive::default();
    host.sim(|sim| passive.on_spawn(sim, 0, 1));
    let start = at(&mut host, 1);
    let aim = InputTargetV1::pos(start.0 + 20_000, start.1);
    cast(&mut host, Cast::Escape, aim);
    tick(&mut host, 1);
    host.sim(|sim| passive.on_dead(sim, 1));
    host.respawn_unit(1, start);
    host.now = 120;
    host.sim(|sim| passive.on_spawn(sim, 0, 1));
    cast(&mut host, Cast::Escape, aim);
    assert_eq!(at(&mut host, 1), start);
    host.now = 660;
    cast(&mut host, Cast::Escape, aim);
    assert_ne!(at(&mut host, 1), start);
}

#[test]
fn cards_land_up_close_in_both_directions_and_stop_at_range() {
    for direction in [-1, 1] {
        let mut host = host();
        host.set_unit_position(2, ((200_000 + direction * 800) as u64, 200_000));
        cast(
            &mut host,
            Cast::Cards,
            InputTargetV1::dir(direction * 100_000, 0),
        );
        tick(&mut host, 0);
        assert_eq!(host.damage_packets().len(), 3);
    }
    let mut host = self::host();
    host.set_unit_position(2, (280_000, 200_000));
    cast(&mut host, Cast::Cards, InputTargetV1::dir(100_000, 0));
    for now in 0..=33 {
        tick(&mut host, now);
    }
    assert!(host.damage_packets().is_empty());
}

#[test]
fn audio_gate_separates_cast_wave_impact_and_mark_effects() {
    for origin in [
        SimOriginKindV1::ServerPresim,
        SimOriginKindV1::Tool,
        SimOriginKindV1::ClientMatchView,
        SimOriginKindV1::ClientSpectate,
        SimOriginKindV1::ClientReplay,
    ] {
        let mut host = host();
        host.set_test_origin(origin);
        cast(&mut host, Cast::Ring, InputTargetV1::target(2));
        land(&mut host, shots::Shot::Ring, 2);
        cast(&mut host, Cast::Cards, InputTargetV1::dir(100_000, 0));
        for now in 0..=61 {
            tick(&mut host, now);
        }
        if matches!(
            origin,
            SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool
        ) {
            assert!(host.played_sfx.is_empty());
            continue;
        }
        let count = |cue: &str| {
            host.played_sfx
                .iter()
                .filter(|&played| played == cue)
                .count()
        };
        assert_eq!(count("mlbb_harley_voice_skill") + count("mlbb_gusion_sfx_s2_throw"), 1);
        assert_eq!(count("mlbb_harley_sfx_card_wave"), 2);
        // Contacts are 11 ticks apart. The 15-tick live cooldown blocks the
        // second wave and permits the third. The legacy spectator/replay
        // paths use this test host's buffs, which never age on their own.
        let contacts = if matches!(origin, SimOriginKindV1::ClientMatchView) { 2 } else { 1 };
        assert_eq!(count("mlbb_harley_sfx_card_contact"), contacts);
        assert_eq!(count("mlbb_harley_voice_ult"), 1);
        assert_eq!(count("mlbb_harley_sfx_ring_pulse"), 1);
    }
}

#[test]
fn each_cast_has_a_default_voice_in_a_visible_match() {
    for (action, slot, input) in [
        (Cast::Basic, "basic", InputTargetV1::target(2)),
        (Cast::Cards, "skill", InputTargetV1::dir(100_000, 0)),
        (Cast::Escape, "skill2", InputTargetV1::pos(218_000, 200_000)),
        (Cast::Ring, "ult", InputTargetV1::target(2)),
    ] {
        let mut host = host();
        host.set_test_origin(SimOriginKindV1::ClientMatchView);
        cast(&mut host, action, input);
        let cue = format!("mlbb_harley_voice_{slot}");
        assert_eq!(host.played_sfx.iter().filter(|s| **s == cue).count(), 1, "{slot}");
    }
}

#[test]
fn jungle_ai_casts_cards_at_the_stock_camp_without_champion_combo() {
    for kind in [EntityKindV1::Jungle, EntityKindV1::Epic, EntityKindV1::Serpen] {
        let mut host = host();
        host.set_unit_kind(2, kind);
        let base = InputV1::action(InputKindV1::Attack, InputTargetV1::target(2));
        let input = host.think_with(&mut cards::HarleyAi, Some(base)).unwrap();
        assert_eq!(input.kind, InputKindV1::Skill.code(), "{kind:?}");
        cast(&mut host, Cast::Cards, input.target);
        tick(&mut host, 0);
        assert_eq!(host.damage_packets().len(), 3, "{kind:?}");
        assert!(host.projectiles.is_empty(), "the champion ring must not target {kind:?}");
    }
}

#[test]
fn jungle_ai_preserves_basics_on_card_cooldown_and_does_not_acquire_camps_while_walking() {
    let mut host = host();
    host.set_unit_kind(2, EntityKindV1::Jungle);
    host.set_test_skill1_remaining(100);
    let attack = InputV1::action(InputKindV1::Attack, InputTargetV1::target(2));
    assert_eq!(host.think_with(&mut cards::HarleyAi, Some(attack)), Some(attack));
    host.set_test_skill1_remaining(0);
    let walk = InputV1::move_to(150_000, 200_000);
    assert_eq!(host.think_with(&mut cards::HarleyAi, Some(walk)), Some(walk));
    assert_eq!(host.think_with(&mut cards::HarleyAi, None), None);
}

#[test]
fn jungle_ai_preserves_stock_directional_skill_when_no_champion_is_available() {
    let mut host = host();
    host.set_unit_kind(2, EntityKindV1::Jungle);
    let base = InputV1::action(InputKindV1::Skill, InputTargetV1::dir(100_000, 0));
    let input = host.think_with(&mut cards::HarleyAi, Some(base)).unwrap();
    assert_eq!(input.kind, InputKindV1::Skill.code());
    // A stale/non-contact aim is still the stock AI's decision, never an
    // invented move-to-self order that stalls the clear.
    host.set_unit_position(2, (350_000, 200_000));
    assert_eq!(host.think_with(&mut cards::HarleyAi, Some(base)), Some(base));
}

#[test]
fn healthy_champion_combo_still_opens_with_deadly_magic() {
    let mut host = host();
    let base = InputV1::action(InputKindV1::Attack, InputTargetV1::target(2));
    let input = host.think_with(&mut cards::HarleyAi, Some(base)).unwrap();
    assert_eq!(input, InputV1::action(InputKindV1::Ult, InputTargetV1::target(2)));
}

#[test]
fn deadly_magic_rejects_every_monster_category() {
    for kind in [EntityKindV1::Jungle, EntityKindV1::Epic, EntityKindV1::Serpen] {
        let mut host = host();
        host.set_unit_kind(2, kind);
        cast(&mut host, Cast::Ring, InputTargetV1::target(2));
        land(&mut host, shots::Shot::Ring, 2);
        assert!(host.projectiles.is_empty());
        assert!(host.damage_packets().is_empty());
    }
}

#[test]
fn an_active_champion_ring_combo_takes_priority_over_a_stale_camp_order() {
    let mut host = host();
    add_unit(&mut host, 3, EntityKindV1::Jungle, 1, (200_000, 215_000));
    let camp_attack = InputV1::action(InputKindV1::Attack, InputTargetV1::target(3));
    cast(&mut host, Cast::Ring, InputTargetV1::target(2));
    assert_eq!(host.think_with(&mut cards::HarleyAi, Some(camp_attack)), Some(camp_attack));
    land(&mut host, shots::Shot::Ring, 2);
    let input = host.think_with(&mut cards::HarleyAi, Some(camp_attack)).unwrap();
    assert_eq!(input.kind, InputKindV1::Skill.code());
    assert!(input.target.dir_x > input.target.dir_y.abs(), "cards follow the marked champion to the right, not the camp below");
}
