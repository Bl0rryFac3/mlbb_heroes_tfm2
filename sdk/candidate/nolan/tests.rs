use super::*;
use crate::hanzo::tests::Host;

#[test]
fn overlap_pulls_toward_rift_instead_of_caster_and_bursts_once() {
    let mut host = Host::new();
    host.set_unit_position(2, (214_000, 201_000));
    host.now = 20;
    let mut state = State {
        energy: 0,
        ..State::default()
    };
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
    assert_eq!(host.damage_packets().len(), 2);
    assert_eq!(state.energy, 18 * 60);
    assert!(state.rifts.dormant.is_empty() && state.rifts.bursts.is_empty());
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
fn spending_and_regeneration_are_bounded() {
    let mut state = State::default();
    assert!(state.spend() && state.spend() && state.spend());
    assert!(!state.spend());
    assert_eq!(state.energy, 600);
    state.replenish(150 * REGEN);
    assert!(state.spend());
    state.replenish(7_000);
    assert_eq!(state.energy, CAPACITY);
}

#[test]
fn legal_travel_stops_before_the_first_wall() {
    let grid = crate::Grid::from_rows(&["..#.", "...."]);
    let at = (50_000., 16_000.);
    let to = legal(&grid, at, (1., 0.), 50_000.);
    assert!((60_000. ..64_000.).contains(&to.0));
    assert!(crate::path_is_clear(&grid, at, to));
}
