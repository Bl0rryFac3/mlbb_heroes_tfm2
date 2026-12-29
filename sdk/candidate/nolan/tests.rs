use super::*;
use crate::hanzo::tests::Host;

#[test]
fn overlap_pulls_toward_rift_instead_of_caster_and_bursts_once() {
    let mut host = Host::new();
    host.set_unit_position(2, (214_000, 201_000));
    host.now = 20;
    host.set_test_skill1_remaining(200);
    host.set_test_skill2_clock(390, 300);
    let mut state = State::default();
    host.sim(|sim| {
        let a = Rift::new((218_000., 200_000.), (1., 0.), 20);
        let b = Rift::new((219_000., 201_000.), (0., 1.), 20);
        plant(sim, &mut state, 1, 0, 94, vec![a], false);
        plant(sim, &mut state, 1, 0, 94, vec![b], false);
    });
    assert_eq!(host.cc.len(), 1);
    assert!(host.cc[0].1.dx > 0 && host.cc[0].1.dy < 0);
    assert!(host.damage_packets().is_empty());
    host.now = 38;
    let group = state.rifts.bursts.pop().unwrap();
    host.sim(|sim| burst(sim, &mut state, 1, 0, group));
    assert_eq!(host.damage_packets().iter().map(|packet| packet.1).collect::<Vec<_>>(), [146, 87]);
    assert_eq!(
        host.cooldown_reductions,
        [
            (1, SkillSlotV1::Skill.code(), 30),
            (1, SkillSlotV1::Skill2.code(), 30)
        ]
    );
    assert!(state.rifts.dormant.is_empty() && state.rifts.bursts.is_empty());
}

#[test]
fn leap_then_expansion_arms_when_the_target_moves_across_the_visible_rift() {
    for sign in [1., -1.] {
        let mut host = Host::new();
        let mut state = State::default();
        host.now = LEAP_DELAY;
        let target_x = world_u64(200_000. + sign * 20_000.);
        host.set_unit_position(2, (target_x, 200_000));
        host.sim(|sim| basic(sim, &mut state, 1, 0, (200_000., 200_000.), 94, 2));
        assert_eq!(state.rifts.dormant.len(), 1);
        host.now += 25;
        host.set_unit_position(2, (target_x, 207_000));
        host.sim(|sim| cut(sim, &mut state, 1, 0, (200_000., 207_000.), (sign, 0.), 94));
        assert!(state.rifts.dormant.is_empty());
        assert_eq!(state.rifts.bursts.len(), 1);
        assert!(host.cc.iter().any(|(id, cc)| *id == 2 && cc.dy < 0));
    }
}

#[test]
fn the_visible_tip_crossing_can_damage_a_target_outside_both_old_centers() {
    let mut host = Host::new();
    host.now = 20;
    host.set_unit_position(2, (244_000, 205_000));
    let mut state = State::default();
    host.sim(|sim| {
        for x in [215_000., 265_000.] {
            plant(
                sim,
                &mut state,
                1,
                0,
                94,
                vec![Rift::new((x, 200_000.), (1., 0.), 20)],
                false,
            );
        }
        assert_eq!(state.rifts.bursts.len(), 1);
        assert!(state.rifts.bursts[0]
            .rifts
            .iter()
            .all(|r| distance(r.at, (244_000., 205_000.)) > RADIUS));
    });
    host.now = 38;
    host.sim(|sim| {
        let group = state.rifts.bursts.pop().unwrap();
        burst(sim, &mut state, 1, 0, group);
    });
    assert_eq!(host.damage_packets().iter().map(|packet| packet.1).collect::<Vec<_>>(), [146]);
}

#[test]
fn a_charged_melee_leap_deals_one_native_basic_and_arms_one_rift() {
    let mut host = Host::new();
    host.now = LEAP_DELAY;
    let mut state = State::default();
    host.sim(|sim| basic(sim, &mut state, 1, 0, (200_000., 200_000.), 94, 2));
    assert_eq!(host.typed, [DamageTypeV1::Ad.code()]);
    assert_eq!(state.rifts.dormant.len(), 1);
    assert_eq!(state.leap_at, 2 * LEAP_DELAY);
    host.sim(|sim| basic(sim, &mut state, 1, 0, (200_000., 200_000.), 94, 2));
    assert_eq!(host.typed, [DamageTypeV1::Ad.code(); 2]);
    assert_eq!(state.rifts.dormant.len(), 1);
}

#[test]
fn deferred_rift_damage_can_refund_only_once_after_the_routed_hp_hit() {
    let mut host = Host::new();
    let mut passive = Passive::default();
    let mut state = State::default();
    host.now = 18;
    host.set_test_skill1_remaining(80);
    host.set_test_deferred_damage(true);
    host.sim(|sim| {
        let at = (215_000., 200_000.);
        let group = Burst {
            at,
            rifts: vec![Rift::new(at, (1., 0.), 0); 2],
            tick: 18,
            ad: 94,
        };
        burst(sim, &mut state, 1, 0, group);
        assert_eq!(state.refunds.len(), 1);
    });
    assert!(host.cooldown_reductions.is_empty());
    host.now += 1;
    host.sim(|sim| {
        passive.on_attack(sim, 0, 1, 2, &mut 146);
        passive.on_attack(sim, 0, 1, 2, &mut 87);
        sim.entity_set_hp(2, 467);
        settle(sim, &mut state, 1, 0);
        settle(sim, &mut state, 1, 0);
    });
    assert_eq!(
        host.cooldown_reductions,
        [(1, SkillSlotV1::Skill.code(), 30)]
    );
}

#[test]
fn shields_and_whiffs_leave_both_cooldowns_alone() {
    for whiff in [false, true] {
        let mut host = Host::new();
        let mut state = State::default();
        host.now = 18;
        host.set_test_skill1_remaining(80);
        host.set_test_skill2_clock(390, 80);
        host.set_test_shield(2, 500);
        if whiff {
            host.set_unit_position(2, (300_000, 200_000));
        }
        host.sim(|sim| {
            let at = (215_000., 200_000.);
            let group = Burst {
                at,
                rifts: vec![Rift::new(at, (1., 0.), 0); 2],
                tick: 18,
                ad: 94,
            };
            burst(sim, &mut state, 1, 0, group);
            sim.entity_set_hp(2, 500); // Unrelated damage cannot confirm a rift receipt.
            settle(sim, &mut state, 1, 0);
        });
        assert!(host.cooldown_reductions.is_empty());
    }
}

#[test]
fn airborne_target_stays_put_while_the_group_arms() {
    let mut host = Host::new();
    let mut state = State::default();
    host.set_test_actor_cc(2, Some(CcV1::of_kind(CcKindV1::Airborne, 30)));
    host.sim(|sim| {
        let at = (221_000., 200_000.);
        for _ in 0..2 {
            plant(
                sim,
                &mut state,
                1,
                0,
                94,
                vec![Rift::new(at, (1., 0.), 0)],
                false,
            );
        }
    });
    assert!(host.cc.is_empty());
    assert_eq!(state.rifts.bursts.len(), 1);
}

#[test]
fn gauge_moves_at_most_once_per_tick_and_plants_only_at_arrival() {
    let mut host = Host::new();
    let mut state = State {
        motion: Some(Motion {
            end: (230_000., 200_000.),
            windup_end: 4,
            remaining: DASH_TICKS,
            last_step: None,
            aim: (1., 0.),
            ad: Some(94),
            struck: BTreeSet::new(),
        }),
        ..State::default()
    };
    for tick in 4..=12 {
        host.now = tick;
        host.sim(|sim| {
            advance_motion(sim, &mut state, 1, 0);
            let at = sim.get_entity(1).unwrap().pos();
            advance_motion(sim, &mut state, 1, 0);
            assert_eq!(at, sim.get_entity(1).unwrap().pos());
        });
        assert_eq!(state.rifts.dormant.len(), usize::from(tick == 12));
    }
    assert!(state.motion.is_none());
    assert_eq!(state.rifts.dormant[0].at, (230_000., 200_000.));
}

#[test]
fn a_duplicate_expansion_callback_does_not_create_its_own_overlap() {
    let mut host = Host::new();
    let mut passive = Passive::default();
    host.now = 80;
    host.sim(|sim| {
        passive.on_spawn(sim, 0, 1);
        Cast::Expansion.apply(sim, 0, 1, InputTargetV1::dir(100_000, 0));
    });
    host.now += 2;
    host.sim(|sim| {
        Cast::Expansion.apply(sim, 0, 1, InputTargetV1::dir(100_000, 0));
        let state = take(entity_key_ro(sim, 1));
        assert_eq!(state.rifts.dormant.len(), 1);
        assert!(state.rifts.bursts.is_empty());
    });
    assert_eq!(host.damage_packets().len(), 1);
}

#[test]
fn legal_travel_stops_before_the_first_wall() {
    let grid = crate::Grid::from_rows(&["..#.", "...."]);
    let at = (50_000., 16_000.);
    let to = legal(&grid, at, (1., 0.), 50_000.);
    assert!((60_000. ..64_000.).contains(&to.0));
    assert!(crate::path_is_clear(&grid, at, to));
}

#[test]
fn combo_damage_matrix() {
    use Cast::{Basic, Expansion, Fracture, Gauge};
    let cases: &[(&str, &[(usize, Cast, i64)])] = &[
        (
            "leap-expansion-gauge",
            &[(7, Basic, 1), (26, Expansion, 1), (41, Gauge, 1)],
        ),
        (
            "expansion-gauge-fracture",
            &[(6, Expansion, 1), (21, Gauge, 1), (39, Fracture, -1)],
        ),
        (
            "gauge-expansion-fracture",
            &[(4, Gauge, 1), (22, Expansion, -1), (39, Fracture, -1)],
        ),
        (
            "full",
            &[
                (7, Basic, 1),
                (26, Expansion, 1),
                (41, Gauge, 1),
                (59, Fracture, -1),
            ],
        ),
        ("fracture-only", &[(6, Fracture, 1)]),
    ];
    for &(label, events) in cases {
        for (target, kind, hp, shield, x) in [
            ("marksman", EntityKindV1::Champion, 780, 0, 215_000),
            ("fighter", EntityKindV1::Champion, 865, 0, 215_000),
            ("tank", EntityKindV1::Champion, 1100, 0, 215_000),
            ("shielded", EntityKindV1::Champion, 780, 200, 215_000),
            ("camp", EntityKindV1::Jungle, 1500, 0, 215_000),
            ("miss", EntityKindV1::Champion, 780, 0, 330_000),
        ] {
            let mut host = Host::new();
            let mut passive = Passive::default();
            host.set_test_attack(1, 94);
            host.set_test_victim(2, kind, hp);
            host.set_test_shield(2, shield);
            host.set_unit_position(2, (x, 200_000));
            host.sim(|sim| passive.on_spawn(sim, 0, 1));
            let mut receipts = Vec::new();
            for tick in 1..=110 {
                host.now = LEAP_DELAY + tick;
                let before = host.damage_packets().len();
                let typed_before = host.typed.len();
                let after_hp = host.sim(|sim| {
                    for &(release, cast, dir) in events {
                        if release == tick {
                            let input = if matches!(cast, Basic) {
                                InputTargetV1::target(2)
                            } else {
                                InputTargetV1::dir(dir * 100_000, 0)
                            };
                            cast.apply(sim, 0, 1, input);
                        }
                    }
                    passive.on_update(sim, 0, 0, 1);
                    sim.get_entity(2).unwrap().hp().0
                });
                if host.typed.len() > typed_before {
                    receipts.push((tick, 94 * 120 / 100, after_hp));
                }
                for packet in &host.damage_packets()[before..] {
                    if packet.0 == 2 {
                        receipts.push((tick, packet.1, after_hp));
                    }
                }
            }
            let total: usize = receipts.iter().map(|&(_, n, _)| n).sum();
            let remaining = host.sim(|sim| sim.get_entity(2).unwrap().hp().0);
            assert_eq!(remaining, hp.saturating_sub(total.saturating_sub(shield)));
            if target == "miss" {
                assert_eq!(total, 0);
            }
            if label == "full" && target == "marksman" {
                assert_eq!(total, 843);
            }
            if label == "full" && target == "camp" {
                assert_eq!(total, 563);
            }
            if label == "fracture-only" && target == "marksman" {
                assert_eq!(total, 383);
            }
            println!(
                "NOLAN_MATRIX {label} {target} raw={total} hp_loss={} receipts={receipts:?}",
                hp - remaining
            );
        }
    }
}

#[test]
fn committed_basic_reaches_the_victims_edge_but_not_a_teleport() {
    for (gap,connected) in [(24_000,true),(28_000,true),(32_000,true),(34_000,true),(39_468,true),(44_000,true),(45_966,true),(48_001,false),(78_000,false)] {
        for sign in [-1.,1.] {
            for kind in [EntityKindV1::Champion,EntityKindV1::Jungle,EntityKindV1::Minion,EntityKindV1::Tower] {
                let mut host=Host::new();
                host.set_test_victim(2,kind,1500);
                host.set_unit_position(2,(world_u64(200_000.+sign*gap as f64),200_000));
                let mut state=State{leap_at:300,..Default::default()};
                host.sim(|sim|basic(sim,&mut state,1,0,(200_000.,200_000.),94,2));
                assert_eq!(host.typed.len(),usize::from(connected),"{gap} {kind:?}");
                if connected {assert_eq!(host.sim(|sim|sim.get_entity(2).unwrap().hp().0),1406);}
                assert!(state.rifts.dormant.is_empty());
            }
        }
    }
}

#[test]
fn a_skill_only_lock_does_not_erase_the_native_attack() {
    for (cc,hits) in [(CcKindV1::BlockSkill,1),(CcKindV1::Bind,1),(CcKindV1::Stun,0),(CcKindV1::BlockAttack,0)] {
        let mut host=Host::new();
        host.set_test_actor_cc(1,Some(CcV1::of_kind(cc,20)));
        host.set_test_attack(1,94);
        let mut passive=Passive::default();
        host.sim(|sim|{
            passive.on_spawn(sim,0,1);
            Cast::Basic.apply(sim,0,1,InputTargetV1::target(2));
            passive.on_dead(sim,0);
        });
        assert_eq!(host.typed.len(),hits,"{cc:?}");
    }
}
