//! ABI timing fixtures, not live-game evidence. This host can report a
//! scoped attack now and expose its HP result on a later tick.
use super::*;
use std::{ffi::c_void, mem::size_of, sync::atomic::{AtomicU64, Ordering}};

static SEED: AtomicU64 = AtomicU64::new(230_000_000);

struct DelayedHost {
    seed: u64,
    now: usize,
    hp: [usize; 3],
    shield: [usize; 3],
    buffs: [Vec<BuffV1>; 3],
    target_kind: EntityKindV1,
    deferred: bool,
    reports: bool,
    pending: Vec<(usize, usize)>,
    calls: Vec<(usize, usize, u32)>,
}

impl DelayedHost {
    fn new() -> Self {
        Self {
            seed: SEED.fetch_add(1, Ordering::Relaxed), now: 0,
            hp: [0, 700, 700], shield: [0; 3], buffs: std::array::from_fn(|_| Vec::new()),
            target_kind: EntityKindV1::Jungle, deferred: true, reports: true,
            pending: Vec::new(), calls: Vec::new(),
        }
    }

    fn sim<T>(&mut self, f: impl FnOnce(&mut StableSim<'_>) -> T) -> T {
        let mut table: SimVtableV1 = unsafe { std::mem::zeroed() };
        table.size = size_of::<SimVtableV1>();
        table.tick = Some(now);
        table.seed = Some(seed);
        table.entity_is_valid = Some(valid);
        table.entity_hp = Some(hp);
        table.entity_shield = Some(shield);
        table.entity_is_alive = Some(alive);
        table.entity_is_targetable = Some(alive);
        table.entity_kind = Some(kind);
        table.entity_is_champion = Some(champion);
        table.entity_team = Some(team);
        table.entity_pos = Some(position);
        table.entity_stat = Some(stat);
        table.entity_buff_count = Some(buff_count);
        table.entity_buff_at = Some(buff_at);
        table.add_buff = Some(add_buff);
        table.entity_stack_buff = Some(stack_buff);
        table.deal_damage = Some(hurt);
        table.spawn_projectile = Some(projectile);
        let mut ctx = SimCtxV1 { size: size_of::<SimCtxV1>(), sim: &table,
            state: self as *mut _ as *mut c_void, frame: std::ptr::null() };
        f(&mut unsafe { StableSim::from_raw(&mut ctx) }.unwrap())
    }

    fn strike(&mut self, amount: usize, bank: bool) {
        self.sim(|sim| damage(sim, 1, 2, 0, amount, AttackTypeV1::Skill, bank));
    }

    fn apply(&mut self, target: usize, amount: usize) {
        let absorbed = amount.min(self.shield[target]);
        self.shield[target] -= absorbed;
        self.hp[target] = self.hp[target].saturating_sub(amount - absorbed);
    }

    fn flush(&mut self, count: usize) {
        let count = count.min(self.pending.len());
        for (target, amount) in self.pending.drain(..count).collect::<Vec<_>>() {
            self.apply(target, amount);
        }
    }

    fn tick(&mut self, now: usize) {
        self.now = now;
        self.sim(|sim| Passive::default().on_update(sim, 0, 0, 1));
    }

    fn stacks(&self, id: usize, name: &str) -> usize {
        self.buffs[id].iter().filter(|buff| buff.name() == name).count()
    }

    fn pending_count(&mut self) -> usize {
        self.sim(|sim| states().get(&entity_key_ro(sim, 1)).map_or(0, |s| s.pending_hits.len()))
    }

    fn ring(&mut self) {
        self.target_kind = EntityKindV1::Champion;
        self.deferred = false;
        self.sim(|sim| {
            Cast::Ring.apply(sim, 0, 1, InputTargetV1::target(2));
            shots::Shot::Ring.apply(sim, 0, 1, InputTargetV1::target(2));
        });
        self.deferred = true;
    }
}

unsafe fn host<'a>(state: *const c_void) -> &'a mut DelayedHost { &mut *(state as *mut DelayedHost) }
fn id(entity: EntityHandleV1) -> usize { entity.id().unwrap() }
unsafe extern "C" fn now(state: *const c_void) -> usize { host(state).now }
unsafe extern "C" fn seed(state: *const c_void) -> u64 { host(state).seed }
unsafe extern "C" fn valid(_: *const c_void, entity: EntityHandleV1) -> bool { matches!(entity.id(), Some(1 | 2)) }
unsafe extern "C" fn hp(state: *const c_void, entity: EntityHandleV1, current: *mut usize, max: *mut usize) -> bool {
    *current = host(state).hp[id(entity)]; *max = 700; true
}
unsafe extern "C" fn shield(state: *const c_void, entity: EntityHandleV1) -> usize { host(state).shield[id(entity)] }
unsafe extern "C" fn alive(state: *const c_void, entity: EntityHandleV1) -> bool { host(state).hp[id(entity)] > 0 }
unsafe extern "C" fn kind(state: *const c_void, entity: EntityHandleV1) -> u32 {
    if id(entity) == 1 { EntityKindV1::Champion.code() } else { host(state).target_kind.code() }
}
unsafe extern "C" fn champion(state: *const c_void, entity: EntityHandleV1) -> bool { kind(state, entity) == EntityKindV1::Champion.code() }
unsafe extern "C" fn team(_: *const c_void, entity: EntityHandleV1) -> usize { id(entity) - 1 }
unsafe extern "C" fn position(_: *const c_void, entity: EntityHandleV1, x: *mut u64, y: *mut u64) -> bool {
    *x = if id(entity) == 1 { 200_000 } else { 215_000 }; *y = 200_000; true
}
unsafe extern "C" fn stat(_: *const c_void, _: EntityHandleV1, out: *mut StatV1) -> bool { *out = StatV1 { hp: 700, attack: 110, ..Default::default() }; true }
unsafe extern "C" fn buff_count(state: *const c_void, entity: EntityHandleV1) -> usize { host(state).buffs[id(entity)].len() }
unsafe extern "C" fn buff_at(state: *const c_void, entity: EntityHandleV1, index: usize, out: *mut BuffV1) -> bool {
    let Some(buff) = host(state).buffs[id(entity)].get(index) else { return false };
    *out = *buff; true
}
unsafe extern "C" fn add_buff(state: *mut c_void, entity: usize, buff: *const BuffV1) { host(state).buffs[entity].push(*buff); }
unsafe extern "C" fn stack_buff(state: *mut c_void, entity: EntityHandleV1, value: *const BuffV1, cap: usize, refresh: u32) -> usize {
    let buffs = &mut host(state).buffs[id(entity)];
    let value = *value;
    let mut count = 0;
    for buff in buffs.iter_mut().filter(|buff| buff.name() == value.name()) {
        if refresh != 0 { buff.duration_tick = value.duration_tick; }
        count += 1;
    }
    if count < cap { buffs.push(value); count += 1; }
    count
}
unsafe extern "C" fn hurt(state: *mut c_void, owner: usize, target: usize, ad: usize, ap: usize, attack: u32) {
    let mut amount = ad + ap;
    host(state).calls.push((target, amount, attack));
    if host(state).reports {
        host(state).sim(|sim| Passive::default().on_attack(sim, 0, owner, target, &mut amount));
    }
    if host(state).deferred { host(state).pending.push((target, amount)); }
    else { host(state).apply(target, amount); }
}
unsafe extern "C" fn projectile(_: *mut c_void, _: *const u8, _: usize, _: *const u8, _: usize, _: *const ProjectileSpawnV1) -> bool { true }

#[test]
fn a_scoped_camp_hit_settles_next_tick_without_reapplying_damage() {
    let mut host = DelayedHost::new();
    host.strike(84, true);
    assert_eq!(host.hp[2], 700);
    assert_eq!(host.pending_count(), 1);
    assert_eq!(host.stacks(1, SWIFT), 0);
    host.flush(1);
    host.tick(1);
    host.tick(1);
    host.tick(2);
    assert_eq!(host.hp[2], 616);
    assert_eq!(host.calls.len(), 1);
    assert_eq!(host.stacks(1, SWIFT), 1);
    assert_eq!(host.stacks(2, EXPOSED), 1);
    assert_eq!(host.pending_count(), 0);
}

#[test]
fn sibling_packets_do_not_reuse_the_same_hp_drop_on_a_later_tick() {
    let mut host = DelayedHost::new();
    for _ in 0..3 { host.strike(50, true); }
    host.flush(1);
    host.tick(1);
    assert_eq!(host.stacks(1, SWIFT), 1);
    host.tick(2);
    assert_eq!(host.stacks(1, SWIFT), 1);
    assert_eq!(host.calls.len(), 3);
    assert_eq!(host.pending_count(), 0);
}

#[test]
fn three_confirmed_cards_share_a_hp_budget_but_each_awards_once() {
    let mut host = DelayedHost::new();
    for _ in 0..3 { host.strike(38, true); }
    host.flush(3);
    host.tick(1);
    host.tick(2);
    assert_eq!(host.hp[2], 586);
    assert_eq!(host.stacks(1, SWIFT), 3);
    assert_eq!(host.calls.len(), 3);
}

#[test]
fn unrelated_hp_changes_without_a_scoped_witness_do_not_grant_credit() {
    let mut host = DelayedHost::new();
    host.reports = false;
    host.strike(84, true);
    assert_eq!(host.pending_count(), 0);
    host.apply(2, 100); // Another actor, with no Harley packet callback.
    host.tick(1);
    host.flush(1);
    host.tick(2);
    assert_eq!(host.stacks(1, SWIFT), 0);
    assert_eq!(host.stacks(2, EXPOSED), 0);
    assert_eq!(host.calls.len(), 1);
}

#[test]
fn fully_shielded_and_expired_observations_never_award_passive() {
    let mut host = DelayedHost::new();
    host.shield[2] = 100;
    host.strike(84, true);
    host.flush(1);
    host.tick(1);
    assert_eq!(host.stacks(1, SWIFT), 0);
    host.shield[2] = 0;
    host.strike(84, true);
    host.flush(1);
    host.tick(4);
    assert_eq!(host.stacks(1, SWIFT), 0);
    assert_eq!(host.pending_count(), 0);
}

#[test]
fn death_and_recycled_targets_clear_pending_credit() {
    let mut host = DelayedHost::new();
    host.strike(84, true);
    host.sim(|sim| Passive::default().on_dead(sim, 1));
    assert_eq!(host.pending_count(), 0);
    host.flush(1);
    host.tick(1);
    assert_eq!(host.stacks(1, SWIFT), 0);

    let mut host = DelayedHost::new();
    host.sim(|sim| { entity_key(sim, 2); });
    host.strike(84, true);
    host.buffs[2].clear();
    host.sim(|sim| { entity_key(sim, 2); });
    host.flush(1);
    host.tick(1);
    assert_eq!(host.stacks(1, SWIFT), 0);
    assert_eq!(host.pending_count(), 0);
}

#[test]
fn deferred_ring_credit_is_capped_and_applied_once() {
    let mut host = DelayedHost::new();
    host.ring();
    host.shield[2] = 30;
    host.strike(84, true);
    host.flush(1);
    host.tick(1);
    host.tick(2);
    host.tick(240);
    assert_eq!(host.calls.last().unwrap().1, 65 + (84 - 30) / 4);
    assert_eq!(host.calls.len(), 3); // Ring impact, one hit, one burst.
}

#[test]
fn a_hit_issued_before_a_ring_cannot_enter_that_rings_bank() {
    let mut host = DelayedHost::new();
    host.strike(84, true);
    host.ring();
    host.flush(1);
    host.tick(1);
    host.tick(240);
    assert_eq!(host.calls.last().unwrap().1, 65);
}

#[test]
fn immediate_credit_cannot_be_reused_by_an_older_pending_hit() {
    let mut host = DelayedHost::new();
    host.strike(20, true); // Pending A; HP is still 700.
    host.deferred = false;
    host.strike(20, true); // Immediate B; HP becomes 680 and B is credited.
    assert_eq!(host.stacks(1, SWIFT), 1);
    host.tick(1);
    assert_eq!(host.stacks(1, SWIFT), 1);
    host.flush(1);
    host.tick(2);
    assert_eq!(host.stacks(1, SWIFT), 2);
    assert_eq!(host.calls.len(), 2);
}

#[test]
fn current_tick_receipt_inherits_hp_budget_spent_on_an_older_hit() {
    let mut host = DelayedHost::new();
    host.strike(20, true);
    host.now = 1;
    host.strike(20, true);
    host.flush(1);
    host.tick(1);
    assert_eq!(host.stacks(1, SWIFT), 1);
    host.tick(2);
    assert_eq!(host.stacks(1, SWIFT), 1);
    host.flush(1);
    host.tick(3);
    assert_eq!(host.stacks(1, SWIFT), 2);
    assert_eq!(host.calls.len(), 2);
}

#[test]
fn expiry_tick_hit_keeps_original_detonation_time_and_cannot_credit_a_new_ring() {
    let mut host = DelayedHost::new();
    host.ring();
    host.now = 240;
    host.strike(84, true);
    host.tick(240);
    assert_eq!(host.calls.last().unwrap().1, 65, "detonate at the original tick");
    host.now = 241;
    host.ring();
    host.flush(usize::MAX);
    host.tick(241);
    host.tick(481);
    assert_eq!(host.calls.last().unwrap().1, 65, "old receipt cannot enter the new ring");
}
