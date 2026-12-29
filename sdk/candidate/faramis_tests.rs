use super::*;
use crate::hanzo::tests::{add_unit, Host};
#[test]
fn owned_hp_and_shield_cannot_disambiguate() {
    // Same reported HP after the tick, different extra HP spent.
    let mut h = Host::new();
    h.sim(|s| {
        s.add_buff(
            1,
            &BuffV1 {
                hp: 200,
                ..BuffV1::timed("far_trial", 360)
            },
        );
        let (_, m) = s.get_entity(1).unwrap().hp();
        assert!(s.entity_set_hp(1, m - 100));
        let a = s.get_entity(1).unwrap().hp();
        assert!(s.entity_set_hp(1, m - 200));
        assert!(s.entity_set_hp(1, m - 100));
        let b = s.get_entity(1).unwrap().hp();
        assert_eq!(a, b);
        let possible_spent = [100, 200];
        assert_ne!(200 - possible_spent[0], 200 - possible_spent[1]); // An exit cannot know whether to withdraw 100 or 0.
    });
    let layers = [(100, 70), (0, 170)];
    assert_eq!(layers[0].0 + layers[0].1, layers[1].0 + layers[1].1);
}
#[test]
fn self_wounded_late_reentry_shield_and_clock() {
    let mut h = Host::new();
    h.set_test_shield(1, 300);
    add_unit(&mut h, 3, EntityKindV1::Champion, 0, (265000, 200000));
    add_unit(&mut h, 4, EntityKindV1::Champion, 0, (265001, 200000));
    let mut r = Realm::new(0, 0, 48);
    h.realm_sim(|s| {
        s.entity_set_hp(3, 2);
        assert!(r.update(s, 1));
        assert_eq!(r.seen, BTreeSet::from([1, 3]));
        let c = s.get_entity(1).unwrap();
        assert_eq!(c.shield(), 300 + amount(0, 48, c.hp().1));
    });
    h.set_unit_position(3, (300000, 200000));
    h.set_unit_position(4, (201000, 200000));
    h.now = 90;
    h.realm_sim(|s| {
        r.update(s, 1);
        assert_eq!(r.seen.len(), 3);
    });
    h.set_test_shield(3, 0);
    h.set_unit_position(3, (202000, 200000));
    h.now = 200;
    h.realm_sim(|s| {
        r.update(s, 1);
        assert_eq!(s.get_entity(3).unwrap().shield(), 0);
    });
    h.now = 360;
    h.realm_sim(|s| assert!(!r.update(s, 1)));
}
#[test]
fn deadly_burst_protects_caster_and_ally_once_then_damage_kills() {
    let mut h = Host::new();
    add_unit(&mut h, 3, EntityKindV1::Champion, 0, (204000, 200000));
    let mut r = Realm::new(0, 0, 48);
    h.realm_sim(|s| {
        s.entity_set_hp(1, 81);
        s.entity_set_hp(3, 42);
        assert!(r.update(s, 1));
        for to in [1, 3] {
            for d in [20, 5000, 9000] {
                s.checked_deal_damage_typed(2, to, d, DamageTypeV1::Ap, AttackTypeV1::Skill);
            }
            let e = s.get_entity(to).unwrap();
            assert!(e.is_alive());
            assert_eq!(e.hp().0, 1);
        }
    });
    h.now = 1;
    h.realm_sim(|s| {
        assert!(r.update(s, 1));
        for (to, hp) in [(1, 81), (3, 42)] {
            let e = s.get_entity(to).unwrap();
            assert_eq!(e.hp().0, hp);
            assert!(!present(&e, &r.floor));
            let fx = (0..e.buff_count())
                .filter_map(|i| e.buff_at(i))
                .find(|b| b.name() == RECOVER)
                .unwrap();
            assert!(fx.undying);
            assert_eq!(fx.damaged_reduce, 100);
            assert_eq!(fx.duration_tick, 78);
        }
        assert!(r.protected.is_empty());
    });
    h.now = 79;
    h.realm_sim(|s| {
        // The mock does not tick native buff timers. Model expiry explicitly.
        for id in [1, 3] {
            assert_eq!(s.entity_remove_buff(id, RECOVER), 1);
        }
        assert!(r.update(s, 1));
        for to in [3, 1] {
            s.checked_deal_damage_typed(2, to, 9000, DamageTypeV1::Ad, AttackTypeV1::BaseAttack);
            assert!(!s.get_entity(to).unwrap().is_alive());
        }
        assert!(!r.update(s, 1));
    })
}
#[test]
fn partial_hit_cannot_refresh_hp_or_trigger_early() {
    let mut h = Host::new();
    let mut r = Realm::new(0, 0, 48);
    h.realm_sim(|s| {
        s.entity_set_hp(1, 50);
        r.update(s, 1);
        s.checked_deal_damage_typed(2, 1, 10, DamageTypeV1::Ad, AttackTypeV1::BaseAttack);
        s.entity_set_hp(1, 67);
        r.update(s, 1);
        assert!(present(&s.get_entity(1).unwrap(), &r.floor));
        let n = s.get_entity(1).unwrap().shield();
        s.checked_deal_damage_typed(2, 1, n, DamageTypeV1::Ad, AttackTypeV1::BaseAttack);
        r.update(s, 1);
        assert!(present(&s.get_entity(1).unwrap(), RECOVER));
        assert_eq!(s.get_entity(1).unwrap().hp().0, 67);
        s.entity_set_hp(1, 48);
        r.update(s, 1);
        assert_eq!(s.get_entity(1).unwrap().hp().0, 67);
    })
}
#[test]
fn leaving_reentering_expiry_and_dead_caster_remove_only_this_floor() {
    for mode in 0..3 {
        let mut h = Host::new();
        add_unit(&mut h, 3, EntityKindV1::Champion, 0, (220000, 200000));
        let mut r = Realm::new(0, 0, 48);
        h.set_test_shield(3, 350);
        h.realm_sim(|s| {
            r.update(s, 1);
            assert!(present(&s.get_entity(3).unwrap(), &r.floor));
        });
        match mode {
            0 => h.set_unit_position(3, (272000, 200000)),
            1 => h.now = 360,
            _ => h.realm_sim(|s| {
                s.entity_remove_buff(1, &r.floor);
                s.checked_deal_damage_typed(2, 1, 5000, DamageTypeV1::Ap, AttackTypeV1::Skill);
            }),
        }
        h.realm_sim(|s| {
            r.update(s, 1);
            let e = s.get_entity(3).unwrap();
            assert!(!present(&e, &r.floor));
            assert!(e.shield() >= 350);
            assert!(!present(&e, RECOVER));
        });
        h.set_unit_position(3, (204000, 200000));
        h.realm_sim(|s| {
            r.update(s, 1);
            s.checked_deal_damage_typed(2, 3, 5000, DamageTypeV1::Ap, AttackTypeV1::Skill);
            assert!(!s.get_entity(3).unwrap().is_alive());
        });
    }
}
#[test]
fn existing_personal_save_and_manual_argus_keep_ownership() {
    for name in ["mlbb_nana_gift_active", "mlbb_argus_eternal_evil"] {
        for during in [false, true] {
            let mut h = Host::new();
            add_unit(&mut h, 3, EntityKindV1::Champion, 0, (210000, 200000));
            let mut r = Realm::new(0, 0, 48);
            h.realm_sim(|s| {
                if during {
                    r.update(s, 1);
                }
                s.add_buff(
                    3,
                    &BuffV1 {
                        undying: true,
                        ..BuffV1::timed(name, 90)
                    },
                );
                r.update(s, 1);
                s.checked_deal_damage_typed(2, 3, 5000, DamageTypeV1::Ap, AttackTypeV1::Skill);
                r.update(s, 1);
                r.close(s);
                let e = s.get_entity(3).unwrap();
                assert!(present(&e, name));
                assert!(!present(&e, RECOVER));
                assert!(!present(&e, &r.floor));
                assert_eq!(e.hp().0, 1);
            });
        }
    }
}
#[test]
fn one_guard_for_two_overlapping_casters() {
    let mut h = Host::new();
    add_unit(&mut h, 3, EntityKindV1::Champion, 0, (202000, 200000));
    let mut r = Realm::new(0, 0, 48);
    let mut b = Realm::new(0, 5, 93);
    h.realm_sim(|s| {
        r.update(s, 1);
        b.update(s, 3);
        assert!(b.protected.is_empty());
        b.close(s);
        assert!(present(&s.get_entity(3).unwrap(), &r.floor));
        s.checked_deal_damage_typed(2, 3, 8000, DamageTypeV1::Ap, AttackTypeV1::Skill);
        r.update(s, 1);
        b.update(s, 3);
        let e = s.get_entity(3).unwrap();
        assert_eq!(
            (0..e.buff_count())
                .filter_map(|i| e.buff_at(i))
                .filter(|f| f.undying)
                .count(),
            1
        );
        assert!(present(&e, RECOVER));
    })
}

#[test]
fn scale() {
    assert_eq!(
        [
            amount(0, 48, 840),
            amount(5, 93, 1310),
            amount(11, 187, 1874)
        ],
        [168, 241, 343]
    );
}

#[test]
fn souls_shield_and_lockout() {
    let mut h = Host::new();
    let mut p = Souls::default();
    h.set_test_shield(2, 100);
    h.sim(|s| {
        hit(s, 1, 2, 80, &mut p, "fan");
        assert!(p.points.is_empty());
        hit(s, 1, 2, 80, &mut p, "fan");
        hit(s, 1, 2, 80, &mut p, "echo");
        p.drop_at(s, 1, 2, (1, 2), true);
        assert_eq!(p.points.len(), 1);
    });
    h.now = 239;
    h.sim(|s| hit(s, 1, 2, 80, &mut p, "fan"));
    assert_eq!(p.points.len(), 1);
    h.now = 240;
    h.sim(|s| hit(s, 1, 2, 80, &mut p, "fan"));
    assert_eq!(p.points.len(), 2);
}
#[test]
fn pickup_distance_and_cap() {
    let mut h = Host::new();
    let mut p = Souls::default();
    h.sim(|s| {
        for i in 2..45 {
            p.drop_at(s, 1, i, (237000, 200000), false)
        }
    });
    h.now = 6;
    h.sim(|s| {
        p.update(s, 1, false);
        assert_eq!(p.count, 0);
        p.update(s, 1, true);
        assert_eq!(p.count, 40);
    });
    h.now = 18;
    h.sim(|s| p.update(s, 1, false));
    assert!(p.points.is_empty());
    assert_eq!(bonus(40), 15);
}
#[test]
fn exact_death_and_expiry() {
    let mut h = Host::new();
    let mut p = Souls::default();
    h.sim(|s| {
        p.drop_at(s, 1, 2, (220000, 200000), true);
        p.drop_at(s, 1, 2, (220000, 200000), true);
        assert_eq!(p.points.len(), 1)
    });
    h.now = 240;
    h.sim(|s| p.update(s, 1, true));
    assert!(p.points.is_empty());
    assert_eq!(p.count, 0);
}

#[test]
fn stamp_multi_expiry_immunity() {
    let mut h = Host::new();
    h.pull_allowed = true;
    add_unit(&mut h, 3, EntityKindV1::Champion, 1, (195000, 190000));
    let mut so = Souls::default();
    let mut a = h.sim(|s| {
        let mut a = start_stamp(s, 1, 0, 48, (200000, 200000));
        a.grid = crate::Grid::from_rows(&[".............................."; 30]);
        s.add_buff(
            3,
            &BuffV1 {
                cc_immune: true,
                ..BuffV1::named("immune")
            },
        );
        a
    });
    for t in [1, 2, 12, 30] {
        h.now = t;
        h.sim(|s| assert!(a.update(s, 1, &mut so)));
    }
    assert_eq!(a.marks.len(), 2);
    assert_eq!(h.typed.len(), 2);
    assert_eq!(h.cooldown_reductions.len(), 1);
    h.now = 180;
    h.sim(|s| {
        assert!(!a.update(s, 1, &mut so));
        a.finish(s, 1, &mut so);
    });
    assert_eq!(h.pulls.len(), 1);
    assert_eq!(h.typed.len(), 4);
    assert_eq!(so.points.len(), 2);
}
#[test]
fn recast_only_refunds_time_already_spent() {
    let mut h = Host::new();
    h.set_test_skill1_remaining(719);
    h.now = 41;
    h.sim(|s| reconcile(s, 1, 720));
    assert_eq!(h.cooldown_reductions.last().unwrap().2, 40);
}
#[test]
fn terrain_returns_to_last_walkable() {
    let mut h = Host::new();
    let mut so = Souls::default();
    let mut a = h.sim(|s| start_stamp(s, 1, 0, 48, (200000, 200000)));
    a.grid = crate::Grid::from_rows(&[".............................."; 30]);
    a.grid.cells[(200000. / crate::CELL) as usize][(253000. / crate::CELL) as usize] = 1;
    h.set_unit_position(1, (253000, 200000));
    h.sim(|s| {
        a.update(s, 1, &mut so);
        a.finish(s, 1, &mut so);
        assert_eq!(point(s, 1), Some((200000, 200000)));
    });
}

fn cast(h: &mut Host, so: &mut Souls) -> Vec<Echo> {
    let mut v = vec![];
    h.sim(|s| {
        Fan {
            pos: (200000, 200000),
            dir: 0.,
            at: 0,
            l: 0,
            ap: 48,
        }
        .commit(s, 1, so, &mut v)
    });
    v
}
#[test]
fn groups() {
    for n in [1, 2, 3, 5] {
        let mut h = Host::new();
        for j in 1..n {
            add_unit(
                &mut h,
                2 + j,
                EntityKindV1::Champion,
                1,
                (215000 + j as u64 * 2000, 201000),
            );
        }
        let mut so = Souls::default();
        let mut v = cast(&mut h, &mut so);
        assert_eq!(h.typed.len(), n);
        for i in 2..2 + n {
            assert!(v.iter().filter(|x| x.victim == i).count() <= 2);
        }
        assert_eq!(
            v.len(),
            match n {
                1 => 0,
                2 => 2,
                3 => 6,
                _ => 9,
            }
        );
        for t in 1..=12 {
            h.now = t;
            h.sim(|s| v.retain_mut(|x| x.update(s, 1, &mut so)));
        }
        assert!(v.is_empty());
        assert_eq!(so.points.len(), n);
        assert!(h.typed.len() <= 3 * n);
    }
}
#[test]
fn cone_edges_and_facing() {
    let p = (200000, 200000);
    assert!(inside(p, (265000, 200000), 0.));
    assert!(!inside(p, (265001, 200000), 0.));
    assert!(!inside(p, (199000, 200000), 0.));
    assert!(inside(p, (135000, 200000), std::f64::consts::PI));
    assert!(inside(p, p, 0.));
    assert!(!inside(p, (220000, 220000), 0.));
}
#[test]
fn mixed_wave_and_moving() {
    for k in [
        EntityKindV1::Minion,
        EntityKindV1::Jungle,
        EntityKindV1::Epic,
        EntityKindV1::Summon,
    ] {
        let mut h = Host::new();
        h.set_unit_kind(2, k);
        add_unit(&mut h, 3, EntityKindV1::Champion, 1, (234000, 201000));
        add_unit(&mut h, 4, EntityKindV1::Tower, 1, (210000, 202000));
        let mut so = Souls::default();
        let mut v = cast(&mut h, &mut so);
        assert_eq!(v.len(), 2);
        assert_eq!(
            so.points.len(),
            if k == EntityKindV1::Summon { 2 } else { 1 }
        );
        h.now = 6;
        h.set_unit_position(3, (244000, 205000));
        h.sim(|s| v.retain_mut(|x| x.update(s, 1, &mut so)));
        assert!(v.is_empty());
        assert_eq!(h.typed.len(), 4);
    }
}
#[test]
fn whiff_and_dead_targets() {
    let mut h = Host::new();
    let mut so = Souls::default();
    h.set_unit_position(2, (190000, 200000));
    assert!(cast(&mut h, &mut so).is_empty());
    assert!(h.typed.is_empty());
    add_unit(&mut h, 3, EntityKindV1::Champion, 1, (212000, 200000));
    let mut v = cast(&mut h, &mut so);
    h.now = 6;
    h.sim(|s| {
        s.checked_deal_damage_typed(1, 2, 5000, DamageTypeV1::Ap, AttackTypeV1::Skill);
        assert!(!v[0].update(s, 1, &mut so))
    });
    assert_eq!(h.typed.len(), 2);
}

#[test]
fn threat_filter() {
    assert!(threatens(200, 1000, 1));
    assert!(threatens(800, 1000, 2));
    assert!(!threatens(120, 1000, 0));
    assert!(!threatens(920, 1000, 1));
}
#[test]
fn runtime_combo_and_death() {
    let mut h = Host::new();
    let mut a = Passive::default();
    h.realm_sim(|s| {
        a.on_spawn(s, 0, 1);
        Cast::Realm.apply(s, 0, 1, InputTargetV1::NONE);
        Cast::Stampede.apply(s, 0, 1, InputTargetV1::NONE);
        a.on_update(s, 0, 0, 1);
    });
    for t in 1..80 {
        h.now = t;
        h.realm_sim(|s| {
            if t == 24 {
                Cast::Fan.apply(s, 0, 1, InputTargetV1::target(2));
            }
            if t == 48 {
                Cast::Stampede.apply(s, 0, 1, InputTargetV1::NONE);
            }
            a.on_update(s, 0, 0, 1);
        });
    }
    assert_eq!(h.typed.len(), 3);
    let k = a.key.unwrap();
    assert!(states()[&k].stamp.is_none());
    assert_eq!(states()[&k].so.count, 1);
    h.realm_sim(|s| a.on_dead(s, 0));
    assert!(!states().contains_key(&k));
}

#[test]
fn delayed_receipt_only_for_own_hp_loss() {
    for (signal, shielded, expected) in [(false, false, 0), (true, true, 0), (true, false, 1)] {
        let mut h = Host::new();
        h.set_test_deferred_damage(true);
        let mut a = Passive::default();
        let mut so = Souls::default();
        h.sim(|s| {
            a.on_spawn(s, 0, 1);
            hit(s, 1, 2, 100, &mut so, "fan");
        });
        if shielded {
            h.set_test_shield(2, 110);
        }
        h.sim(|s| {
            if signal {
                a.on_attack(s, 0, 1, 2, &mut 100);
            }
            s.entity_set_hp(2, 500);
        });
        h.now = 1;
        h.sim(|s| so.update(s, 1, false));
        assert_eq!(so.points.len(), expected);
    }
}

#[test]
fn realm_domain_nonchampions_and_second_caster() {
    let mut h = Host::new();
    for (i, k) in [
        (3, EntityKindV1::Champion),
        (4, EntityKindV1::Summon),
        (5, EntityKindV1::Champion),
        (6, EntityKindV1::Minion),
    ] {
        add_unit(&mut h, i, k, 0, (200000, 205000));
    }
    let mut r = Realm::new(0, 0, 48);
    let mut z = Realm::new(0, 5, 110);
    h.realm_sim(|s| {
        assert!(domain::begin(s, 3, 2, 120));
        assert!(r.update(s, 1));
        assert_eq!(r.seen, BTreeSet::from([1, 5]));
        let first = s.get_entity(1).unwrap().shield();
        z.update(s, 5);
        assert_eq!(z.seen, BTreeSet::from([1, 5]));
        assert_eq!(
            s.get_entity(1).unwrap().shield(),
            first + amount(5, 110, s.get_entity(1).unwrap().hp().1)
        );
        assert_eq!(s.get_entity(3).unwrap().shield(), 0);
    });
}
#[test]
fn realm_keeps_other_saves_and_cc() {
    let mut h = Host::new();
    add_unit(&mut h, 3, EntityKindV1::Champion, 0, (202000, 207000));
    h.set_test_shield(3, 350);
    h.set_test_actor_cc(3, Some(CcV1::stun(40)));
    let mut r = Realm::new(0, 5, 93);
    h.realm_sim(|s| {
        for to in [1, 3] {
            s.add_buff(
                to,
                &BuffV1 {
                    undying: true,
                    ..BuffV1::timed("other_save", 120)
                },
            );
        }
        let before = s.get_entity(3).unwrap().cc_count();
        r.update(s, 1);
        assert_eq!(s.get_entity(3).unwrap().cc_count(), before);
        for to in [1, 3] {
            s.checked_deal_damage_typed(2, to, 8000, DamageTypeV1::Ad, AttackTypeV1::Skill);
            assert!(s.get_entity(to).unwrap().is_alive());
            assert_eq!(s.get_entity(to).unwrap().hp().0, 1);
        }
        r.update(s, 1);
        assert_eq!(s.get_entity(3).unwrap().shield(), 0);
    });
}
#[test]
fn activation_through_five_damage_packets() {
    let mut h = Host::new();
    let mut r = Realm::new(0, 0, 48);
    h.realm_sim(|s| {
        r.update(s, 1);
        let initial = s.get_entity(1).unwrap().shield();
        for _ in 0..5 {
            s.checked_deal_damage_typed(2, 1, 20, DamageTypeV1::Ap, AttackTypeV1::Skill);
        }
        assert_eq!(s.get_entity(1).unwrap().shield(), initial - 100);
        s.checked_deal_damage_typed(2, 1, initial, DamageTypeV1::Ad, AttackTypeV1::BaseAttack);
        assert_eq!(s.get_entity(1).unwrap().hp().0, 600);
    });
}
#[test]
fn offscreen_does_not_emit_render_work() {
    for origin in [SimOriginKindV1::ServerPresim, SimOriginKindV1::Tool] {
        let mut h = Host::new();
        h.set_test_origin(origin);
        h.realm_sim(|s| {
            let mut r = Realm::new(0, 0, 48);
            r.update(s, 1);
            assert!(!show(s));
            assert!(!crate::audio::voice_sim_is_audible(s));
        });
        assert!(h.effects.is_empty());
        assert!(h.played_sfx.is_empty());
    }
}
#[test]
fn time_and_accuracy() {
    assert_eq!(direct(0, 48), 146);
    assert_eq!(echo(5, 105), 106);
    assert_eq!(heal(187), 61);
    assert_eq!(bucket((3, 4), (3, 1), 16), 12);
    assert_eq!(bucket((3, 4), (0, 4), 16), 8);
    assert_eq!(bucket((3, 4), (8, 9), 32), 4);
}

#[test]
fn recovery_preserves_heals_and_covers_last_second_without_rearming() {
    let mut h = Host::new();
    let mut r = Realm::new(0, 0, 48);
    h.realm_sim(|s| {
        s.entity_set_hp(1, 50);
        r.update(s, 1);
    });
    h.now = 350;
    h.realm_sim(|s| {
        s.checked_deal_damage_typed(2, 1, 5000, DamageTypeV1::Ap, AttackTypeV1::Skill);
        r.update(s, 1);
        assert_eq!(s.get_entity(1).unwrap().hp().0, 50);
    });
    h.now = 360;
    h.realm_sim(|s| {
        s.entity_set_hp(1, 75);
        assert!(r.update(s, 1));
    });
    h.now = 427;
    h.realm_sim(|s| {
        s.entity_set_hp(1, 1);
        assert!(r.update(s, 1));
        assert_eq!(s.get_entity(1).unwrap().hp().0, 75);
    });
    h.now = 428;
    h.realm_sim(|s| {
        s.entity_remove_buff(1, RECOVER);
        s.entity_set_hp(1, 10);
        assert!(!r.update(s, 1));
        assert_eq!(s.get_entity(1).unwrap().hp().0, 10);
    });
}
#[test]
fn recovery_stops_when_marker_is_gone() {
    let mut h = Host::new();
    let mut r = Realm::new(0, 0, 48);
    h.realm_sim(|s| {
        r.update(s, 1);
        s.checked_deal_damage_typed(2, 1, 8000, DamageTypeV1::Ap, AttackTypeV1::Skill);
        r.update(s, 1);
        s.entity_remove_buff(1, RECOVER);
        s.entity_set_hp(1, 22);
        r.update(s, 1);
        assert!(r.recovery.is_empty());
        assert_eq!(s.get_entity(1).unwrap().hp().0, 22);
    });
}
