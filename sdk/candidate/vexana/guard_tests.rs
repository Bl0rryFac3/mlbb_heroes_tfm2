//! Mock stable host for Guard placement, movement, and combat callbacks.
use super::*;
use std::{ffi::c_void, mem::size_of, ptr};

const OWNER: usize = 0;
const ENEMY: usize = 1;
const MINION: usize = 2;

struct Body {
    position: (u64, u64),
    kind: EntityKindV1,
    team: usize,
    radius: usize,
    hp: usize,
    max_hp: usize,
    visible: bool,
    name: &'static str,
}

impl Body {
    fn new(x: u64, y: u64, kind: EntityKindV1, team: usize) -> Self {
        Self {
            position: (x, y),
            kind,
            team,
            radius: 0,
            hp: 900,
            max_hp: 900,
            visible: true,
            name: "",
        }
    }
}

struct Host {
    tick: usize,
    bodies: Vec<Body>,
    damage: Vec<(usize, usize, usize)>,
    poses: Vec<(usize, String)>,
    guard_cc: Option<CcKindV1>,
    steps: Vec<Point>,
}

impl Host {
    fn new(bodies: Vec<Body>) -> Self {
        Self {
            tick: 0,
            bodies,
            damage: Vec::new(),
            poses: Vec::new(),
            guard_cc: None,
            steps: Vec::new(),
        }
    }

    fn with_sim<T>(&mut self, f: impl FnOnce(&mut StableSim<'_>) -> T) -> T {
        let mut table: SimVtableV1 = unsafe { std::mem::zeroed() };
        table.size = size_of::<SimVtableV1>();
        table.tick = Some(tick);
        table.entity_count = Some(count);
        table.entity_at = Some(at);
        table.entity_is_valid = Some(valid);
        table.entity_pos = Some(position);
        table.entity_hp = Some(hp);
        table.entity_stat = Some(stat);
        table.entity_is_alive = Some(alive);
        table.entity_is_targetable = Some(alive);
        table.entity_team = Some(team);
        table.entity_kind = Some(entity_kind);
        table.entity_radius = Some(radius);
        table.entity_name = Some(name);
        table.entity_cc_count = Some(cc_count);
        table.entity_cc_at = Some(cc_at);
        table.is_visible = Some(visible);
        table.spawn_unit = Some(spawn);
        table.deal_damage_typed = Some(hurt);
        table.apply_cc = Some(animate);
        table.entity_set_pos = Some(set_position);
        table.entity_set_hp = Some(set_hp);
        let mut context = SimCtxV1 {
            size: size_of::<SimCtxV1>(),
            state: ptr::from_mut(self).cast(),
            sim: &table,
            frame: ptr::null(),
        };
        f(&mut unsafe { StableSim::from_raw(&mut context).unwrap() })
    }

    fn summon(&mut self, grid: Grid, at: Point) -> State {
        let mut state = State {
            grid: Some(Arc::new(grid)),
            ..State::default()
        };
        self.with_sim(|sim| {
            let key = entity_key_ro(sim, OWNER);
            spawn_guard(sim, key, &mut state, at, 40);
        });
        assert!(state.guard.is_some());
        self.damage.clear(); // Subsequent assertions measure sword hits only.
        state
    }

    fn advance(&mut self, state: &mut State, to: usize) {
        for t in self.tick + 1..=to {
            self.tick = t;
            if let Some(guard) = state.guard.take() {
                self.with_sim(|sim| update_guard(sim, entity_key_ro(sim, OWNER), state, guard));
            }
        }
    }
}

unsafe fn host<'a>(p: *const c_void) -> &'a Host {
    &*p.cast()
}

unsafe fn edit<'a>(p: *mut c_void) -> &'a mut Host {
    &mut *p.cast()
}

unsafe fn body<'a>(p: *const c_void, h: EntityHandleV1) -> &'a Body {
    &host(p).bodies[h.id().unwrap()]
}

unsafe extern "C" fn tick(p: *const c_void) -> usize {
    host(p).tick
}

unsafe extern "C" fn count(p: *const c_void) -> usize {
    host(p).bodies.len()
}

unsafe extern "C" fn at(p: *const c_void, i: usize) -> EntityHandleV1 {
    if i < count(p) {
        EntityHandleV1::from_id(i)
    } else {
        EntityHandleV1::NULL
    }
}

unsafe extern "C" fn valid(p: *const c_void, h: EntityHandleV1) -> bool {
    h.id().is_some_and(|i| i < count(p))
}

unsafe extern "C" fn position(
    p: *const c_void,
    h: EntityHandleV1,
    x: *mut u64,
    y: *mut u64,
) -> bool {
    (*x, *y) = body(p, h).position;
    true
}

unsafe extern "C" fn set_position(p: *mut c_void, h: EntityHandleV1, x: u64, y: u64) -> bool {
    let fixture = edit(p);
    fixture.bodies[h.id().unwrap()].position = (x, y);
    fixture.steps.push((x as f64, y as f64));
    true
}

unsafe extern "C" fn hp(
    p: *const c_void,
    h: EntityHandleV1,
    hp: *mut usize,
    max: *mut usize,
) -> bool {
    (*hp, *max) = (body(p, h).hp, body(p, h).max_hp);
    true
}

unsafe extern "C" fn set_hp(p: *mut c_void, h: EntityHandleV1, hp: usize) -> bool {
    edit(p).bodies[h.id().unwrap()].hp = hp;
    true
}

unsafe extern "C" fn stat(p: *const c_void, h: EntityHandleV1, out: *mut StatV1) -> bool {
    *out = StatV1 {
        hp: body(p, h).max_hp,
        magic_power: 40,
        ..StatV1::default()
    };
    true
}

unsafe extern "C" fn alive(p: *const c_void, h: EntityHandleV1) -> bool {
    body(p, h).hp > 0
}

unsafe extern "C" fn team(p: *const c_void, h: EntityHandleV1) -> usize {
    body(p, h).team
}

unsafe extern "C" fn entity_kind(p: *const c_void, h: EntityHandleV1) -> u32 {
    body(p, h).kind.code()
}

unsafe extern "C" fn radius(p: *const c_void, h: EntityHandleV1) -> usize {
    body(p, h).radius
}

unsafe extern "C" fn name(
    p: *const c_void,
    h: EntityHandleV1,
    buf: *mut u8,
    cap: usize,
    len: *mut usize,
) -> bool {
    let bytes = body(p, h).name.as_bytes();
    *len = bytes.len();
    if !buf.is_null() && cap >= bytes.len() {
        ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
    }
    true
}

unsafe extern "C" fn cc_count(p: *const c_void, h: EntityHandleV1) -> usize {
    usize::from(body(p, h).name == GUARD && host(p).guard_cc.is_some())
}

unsafe extern "C" fn cc_at(
    p: *const c_void,
    h: EntityHandleV1,
    index: usize,
    out: *mut CcV1,
) -> bool {
    if index >= cc_count(p, h) {
        return false;
    }
    *out = CcV1::of_kind(host(p).guard_cc.unwrap(), 1);
    true
}

unsafe extern "C" fn visible(p: *const c_void, _: usize, id: usize) -> bool {
    host(p).bodies[id].visible
}

unsafe extern "C" fn spawn(
    p: *mut c_void,
    _: *const u8,
    _: usize,
    _: usize,
    team: usize,
    x: u64,
    y: u64,
    _: u64,
    stat: *const StatV1,
    attack: *const UnitAttackV1,
) -> usize {
    let fixture = edit(p);
    let id = fixture.bodies.len();
    let mut body = Body::new(x, y, EntityKindV1::Summon, team);
    body.name = GUARD;
    body.hp = (*stat).hp;
    body.max_hp = (*stat).hp;
    // Any autonomous damage would invalidate the single-authority scenario.
    if (*attack).attack != 0 || (*attack).attack_ratio != 0 || (*attack).range != 0 {
        return usize::MAX;
    }
    fixture.bodies.push(body);
    id
}

unsafe extern "C" fn hurt(
    p: *mut c_void,
    _: usize,
    target: usize,
    damage: usize,
    _: u32,
    _: u32,
) -> bool {
    let fixture = edit(p);
    let unit = &mut fixture.bodies[target];
    unit.hp = unit.hp.saturating_sub(damage);
    fixture.damage.push((fixture.tick, target, damage));
    true
}

unsafe extern "C" fn animate(p: *mut c_void, _: usize, value: *const CcV1) {
    if (*value).kind == CcKindV1::Animation.code() {
        let fixture = edit(p);
        fixture
            .poses
            .push((fixture.tick, (*value).name().to_string()));
    }
}

fn open() -> Grid {
    Grid::from_rows(&["........"; 7])
}

fn remote_cast() -> Host {
    Host::new(vec![
        Body::new(96_000, 112_000, EntityKindV1::Champion, 0),
        Body::new(178_000, 112_000, EntityKindV1::Champion, 1),
        Body::new(160_000, 112_000, EntityKindV1::Minion, 1),
    ])
}

#[test]
fn a_full_range_summon_attacks_the_champion_before_the_closer_minion() {
    let mut host = remote_cast();
    let mut state = host.summon(open(), (166_000.0, 112_000.0));
    host.advance(&mut state, 25);
    assert!(host.damage.is_empty());
    assert_eq!(state.guard.as_ref().unwrap().impact, Some((26, ENEMY)));
    host.advance(&mut state, 97);
    assert_eq!(host.damage, [(26, ENEMY, 53)]);
    host.advance(&mut state, 98);
    assert_eq!(host.damage, [(26, ENEMY, 53), (98, ENEMY, 53)]);
    assert!(state.marks.contains_key(&ENEMY));
    assert!(host.steps.is_empty());
    assert_eq!(
        host.poses,
        [
            (1, "spawn".into()),
            (18, "attack".into()),
            (90, "attack".into())
        ]
    );
}

#[test]
fn a_swing_cancels_if_its_champion_becomes_hidden_or_the_guard_is_stunned() {
    for hide in [true, false] {
        let mut host = remote_cast();
        let mut state = host.summon(open(), (166_000.0, 112_000.0));
        host.advance(&mut state, 18);
        assert_eq!(state.guard.as_ref().unwrap().impact, Some((26, ENEMY)));
        if hide {
            host.bodies[ENEMY].visible = false;
        } else {
            host.guard_cc = Some(CcKindV1::Stun);
        }
        host.advance(&mut state, 26);
        assert!(host.damage.is_empty());
        assert!(state.guard.as_ref().unwrap().impact.is_none());
    }
}

#[test]
fn it_approaches_a_champion_around_walkable_terrain() {
    let grid = Grid::from_rows(&["........", "...#....", "........", "........"]);
    let mut host = Host::new(vec![
        Body::new(80_000, 40_000, EntityKindV1::Champion, 0),
        Body::new(130_000, 40_000, EntityKindV1::Champion, 1),
    ]);
    host.bodies[ENEMY].radius = 5_000;
    let mut state = host.summon(grid.clone(), (91_500.0, 40_000.0));
    host.advance(&mut state, 125);
    assert!(!host.steps.is_empty());
    assert!(host.steps.iter().all(|&p| sun::clear(&grid, p)));
    assert!(host.steps.iter().any(|p| p.1 < 32_000.0 || p.1 > 64_000.0));
    assert!(
        host.damage
            .first()
            .is_some_and(|&(_, id, amount)| id == ENEMY && amount == 53),
        "No valid sword contact after detour: {:?}",
        host.steps.last()
    );
    assert!(host
        .damage
        .windows(2)
        .all(|hits| hits[1].0 - hits[0].0 >= GUARD_SWING));
}

#[test]
fn a_sword_can_connect_when_the_target_is_too_close_to_a_wall_to_walk_into() {
    let grid = Grid::from_rows(&["........", "...#....", "........"]);
    let target = GuardTarget {
        id: ENEMY,
        kind: EntityKindV1::Champion,
        at: (130_000.0, 40_000.0),
        radius: 2_000.0,
    };
    assert!(!sun::clear(&grid, target.at));
    assert!(target.can_hit(&grid, (145_000.0, 40_000.0)));
    assert!(!target.can_hit(&grid, (148_000.0, 40_000.0)));
}

#[test]
fn it_attacks_a_fallback_unit_then_follows_and_expires() {
    let mut host = remote_cast();
    host.bodies[ENEMY].visible = false;
    let mut state = host.summon(open(), (166_000.0, 112_000.0));
    let id = state.guard.as_ref().unwrap().id;
    host.advance(&mut state, 26);
    assert_eq!(host.damage, [(26, MINION, 53)]);
    host.bodies[MINION].hp = 0;
    host.advance(&mut state, 120);
    assert!(host.bodies[id].position.0 < 166_000);
    assert_eq!(host.damage.len(), 1);
    host.advance(&mut state, GUARD_LIFE);
    assert!(state.guard.is_none());
    assert_eq!(host.bodies[id].hp, 0);
}

#[test]
fn owner_death_clears_a_pending_remote_swing() {
    let mut host = remote_cast();
    let mut state = host.summon(open(), (166_000.0, 112_000.0));
    let id = state.guard.as_ref().unwrap().id;
    host.advance(&mut state, 18);
    host.bodies[OWNER].hp = 0;
    host.advance(&mut state, 26);
    assert!(host.damage.is_empty());
    assert!(state.guard.is_none());
    assert_eq!(host.bodies[id].hp, 0);
}
