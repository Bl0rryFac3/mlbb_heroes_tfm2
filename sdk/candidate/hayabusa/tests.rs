use super::*;

fn unit(id: usize, kind: EntityKindV1) -> Enemy {
    Enemy {
        id,
        kind,
        at: (180_000., 176_000.),
        hp: 400,
        shield: 0,
    }
}

#[test]
fn marks_are_per_caster_cap_at_four_and_expire_individually() {
    let mut a = State::default();
    let mut b = State::default();
    let own = a.marks.entry(7).or_default();
    for now in [1, 1, 3, 4, 5, 8] {
        own.add(now);
    }
    b.marks.entry(7).or_default().add(8);
    assert_eq!(own.count(8), 4);
    own.spend(8);
    assert_eq!(own.count(8), 3);
    assert_eq!(own.count(364), 2);
    assert_eq!(own.count(368), 0);
    assert_eq!(b.marks[&7].count(364), 1);
}

#[test]
fn ult_spends_marks_before_distributing_unmarked_strikes() {
    let mut state = State::default();
    let champion = unit(7, EntityKindV1::Champion);
    let minion = unit(8, EntityKindV1::Minion);
    let mut cast = Ultimate {
        center: champion.at,
        last_legal: champion.at,
        last: None,
        next: 12,
        hits: 0,
        ad: 90,
        seed: Some(7),
        opening_guard: true,
        search_until: None,
    };
    state.marks.entry(7).or_default().add(1);
    assert_eq!(
        ult_target(&state, &cast, 12, vec![minion, champion])
            .unwrap()
            .id,
        7
    );
    state.marks.get_mut(&7).unwrap().spend(12);
    cast.last = Some(7);
    cast.hits = 1;
    assert_eq!(
        ult_target(&state, &cast, 20, vec![minion, champion])
            .unwrap()
            .id,
        8
    );
    assert_eq!(ult_target(&state, &cast, 20, vec![champion]).unwrap().id, 7);
    assert!(ult_target(&state, &cast, 20, vec![]).is_none());
}

#[test]
fn sweeps_first_contact_and_allow_both_shuriken_paths() {
    let a = (0., 50.);
    let b = (100., 50.);
    assert_eq!(crossing((45., 50.), a, b, 5.), Some(0.4));
    assert_eq!(crossing((45., 50.), b, a, 5.), Some(0.5));
    assert!(crossing((45., 56.), a, b, 5.).is_none());
    assert_eq!(shuriken::falloff(126, true, false), 126);
    assert_eq!(shuriken::falloff(126, false, false), 37);
    assert_eq!(shuriken::falloff(126, false, true), 63);
}

#[test]
fn basic_and_mark_spend_each_issue_one_physical_packet() {
    let mut host = crate::hanzo::tests::Host::new();
    let mut state = State::default();
    host.now = 12;
    host.sim(|sim| {
        let victim = enemy(sim.get_entity(2).unwrap(), 0, false).unwrap();
        assert!(strike(sim, 1, &mut state, victim, 90, Hit::Basic) > 0);
        assert_eq!(state.marks[&2].count(12), 1);
        let victim = enemy(sim.get_entity(2).unwrap(), 0, false).unwrap();
        assert!(strike(sim, 1, &mut state, victim, 40, Hit::Ultimate) > 0);
        assert_eq!(state.marks[&2].count(12), 0);
    });
    assert_eq!(
        host.typed,
        vec![DamageTypeV1::Ad.code(), DamageTypeV1::Ad.code()]
    );
}

#[test]
fn queued_shuriken_only_assigns_a_mark_after_the_host_reports_hp_loss() {
    let mut host = crate::hanzo::tests::Host::new();
    let mut state = State {
        energy: 55,
        ..State::default()
    };
    host.now = 40;
    host.set_test_deferred_damage(true);
    host.sim(|sim| {
        let victim = enemy(sim.get_entity(2).unwrap(), 0, false).unwrap();
        assert_eq!(strike(sim, 1, &mut state, victim, 90, Hit::Shuriken), 0);
        assert!(state.marks.is_empty());
        assert_eq!(state.energy, 55);
    });
    host.now = 41;
    host.sim(|sim| settle(sim, 1, &mut state));
    assert_eq!(state.receipts.len(), 1);
    host.set_test_victim(2, EntityKindV1::Champion, 630);
    host.now = 42;
    host.sim(|sim| settle(sim, 1, &mut state));
    assert_eq!(state.marks[&2].count(42), 1);
    assert_eq!(state.energy, 65);
    assert!(state.receipts.is_empty());
}

#[test]
fn six_host_packets_spend_one_mark_and_split_afterwards() {
    use crate::hanzo::tests::{add_unit, Host};
    let mut host = Host::new();
    host.set_unit_position(1, (400_000, 500_000));
    host.set_unit_position(2, (414_000, 500_000));
    add_unit(&mut host, 3, EntityKindV1::Minion, 1, (416_000, 503_000));
    let mut s = State::default();
    s.marks.entry(2).or_default().add(1);
    s.ult = Some(Ultimate {
        center: (400_000., 500_000.),
        last_legal: (400_000., 500_000.),
        last: None,
        next: 8,
        hits: 0,
        ad: 90,
        seed: Some(2),
        opening_guard: false,
        search_until: None,
    });
    host.now = 7;
    host.sim(|sim| ult_step(sim, 1, 0, &mut s));
    assert!(s.ult.as_ref().unwrap().opening_guard);
    assert!(host.typed.is_empty());
    host.now = 8;
    host.sim(|sim| ult_step(sim, 1, 0, &mut s));
    assert_eq!(s.ult.as_ref().unwrap().last, Some(2));
    assert_eq!(s.marks[&2].count(8), 0);
    host.now = 19;
    host.sim(|sim| ult_step(sim, 1, 0, &mut s));
    assert_eq!(host.typed.len(), 1);
    host.now = 20;
    host.sim(|sim| ult_step(sim, 1, 0, &mut s));
    assert_eq!(s.ult.as_ref().unwrap().last, Some(3));
    for tick in [32, 44, 56, 68, 72] {
        host.now = tick;
        host.sim(|sim| ult_step(sim, 1, 0, &mut s));
    }
    assert!(s.ult.is_none());
    assert_eq!(host.typed.len(), 6);
    assert_eq!(s.swap_after, 76);
}

#[test]
fn lost_target_has_four_ticks_to_return_then_ultimate_exits() {
    let mut host = crate::hanzo::tests::Host::new();
    host.set_unit_position(1, (400_000, 500_000));
    host.set_unit_position(2, (500_000, 500_000));
    let mut s = State::default();
    s.ult = Some(Ultimate {
        center: (400_000., 500_000.),
        last_legal: (400_000., 500_000.),
        last: Some(2),
        next: 20,
        hits: 1,
        ad: 90,
        seed: Some(2),
        opening_guard: true,
        search_until: None,
    });
    for tick in 20..24 {
        host.now = tick;
        host.sim(|sim| ult_step(sim, 1, 0, &mut s));
        assert_eq!(s.ult.as_ref().unwrap().search_until, Some(24));
    }
    host.now = 24;
    host.sim(|sim| ult_step(sim, 1, 0, &mut s));
    assert!(s.ult.is_none());
    assert!(host.typed.is_empty());
    assert_eq!(s.swap_after, 28);
}
