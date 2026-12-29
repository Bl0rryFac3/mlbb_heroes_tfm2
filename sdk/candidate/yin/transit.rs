//! Only the two candidate effects with arbitrary victim destinations use
//! the entry gate. Foreign SDK callers can skip it. Watch discrete crossings
//! with consecutive observations scoped to a single active duel.
use super::arena::{clearance, neutral};
use super::*;

#[derive(Clone, Copy, Debug)]
struct Sample {
    id: usize,
    kind: EntityKindV1,
    team: usize,
    pos: Point,
    radius: u64,
}
#[derive(Default)]
pub(super) struct Watch {
    start: usize,
    tick: usize,
    last: Vec<Sample>,
    jump_seen: bool,
}
fn blocks(kind: Option<EntityKindV1>, dest: Point, center: Point, radius: u64) -> bool {
    neutral(kind) && clearance(dest, center, radius) <= 0
}
/// Reject before writing. Read the owner in this simulation copy and check
/// the current timed membership. A stale state cannot reserve a room.
pub(crate) fn move_victim(s: &mut StableSim, v: usize, dest: Point) -> bool {
    let Some(e) = s.get_entity(v) else {
        return false;
    };
    let kind = e.kind();
    if neutral(kind) && e.is_alive() {
        let radius = e.radius() as u64;
        for i in 0..s.player_count() {
            let Some(owner) = s.player_at(i).and_then(|p| p.champion()).map(|a| a.id()) else {
                continue;
            };
            if !domain::inside(s, owner) {
                continue;
            }
            let key = crate::entity_key_ro(s, owner);
            let d = states().actors.get(&key).and_then(|st| st.duel);
            if let Some(d) = d {
                if s.tick() >= d.start
                    && s.tick() - d.start < 480
                    && blocks(kind, dest, d.center, radius)
                {
                    trace(
                        s,
                        owner,
                        format!("teleport_rejected monster={v} dest={dest:?}"),
                    );
                    return false;
                }
            }
        }
    }
    s.entity_set_pos(v, dest.0, dest.1)
}
// Normal mobile camps in 0.8.0 walked ~800 raw units/tick. Use a
// deliberately high jump threshold. A visible warp from outside the art
// margin is distinct from a creep already inside or walking at its edge.
fn recovery(
    old: Sample,
    new: Sample,
    center: Point,
    previous_tick: usize,
    tick: usize,
) -> Option<Point> {
    if previous_tick.checked_add(1) != Some(tick) {
        return None;
    }
    crossing(old, new, center)
}
fn crossing(old: Sample, new: Sample, center: Point) -> Option<Point> {
    if old.id != new.id
        || old.kind != new.kind
        || old.team != new.team
        || !blocks(Some(new.kind), new.pos, center, new.radius)
        || clearance(old.pos, center, old.radius.max(new.radius)) <= 0
        || old
            .pos
            .0
            .abs_diff(new.pos.0)
            .max(old.pos.1.abs_diff(new.pos.1))
            <= 8000
    {
        return None;
    }
    Some(old.pos)
}
// Only inspect a second time if the normal arena check already took
// a snapshot in this same step. Do not advance the normal sample clock.
fn current_snapshot(w: &Watch, start: usize, now: usize) -> bool {
    w.start == start && w.tick == now && now.checked_sub(start).is_some_and(|age| age < 480)
}
// Public SDK callbacks only. The check following normal mod updates handles
// jumps before a queued effect tests proximity. The queued sweep also covers
// later end-check writers. The host decides ordering, so keep the old fallback.
const SWEEP: &str = "mlbb_heroes:yin_neutral_sweep";
pub(super) fn register(module: &mut StableMod) {
    module.add_native_effect(SWEEP, Sweep);
}
// Even an empty queued effect can change the match sequence. Run this
// additional queue check only after a proven jump in this very duel.
fn queue_needed(w: &Watch, start: usize, now: usize) -> bool {
    w.jump_seen && current_snapshot(w, start, now)
}
pub(super) fn schedule(s: &mut StableSim, id: usize, start: usize) {
    let key = crate::entity_key_ro(s, id);
    let t = s.tick();
    if !states()
        .watches
        .get(&key)
        .is_some_and(|w| queue_needed(w, start, t))
    {
        return;
    }

    s.queue_effect(
        SWEEP,
        AttackTypeV1::Skill,
        id,
        &InputTargetV1::target(id),
        0,
    );
}
struct Sweep;
impl StableEffectType for Sweep {
    fn apply(&self, s: &mut StableSim, _: u64, owner: usize, i: InputTargetV1) {
        if i.kind == InputTargetKindV1::Target.code() && owner == i.target_id {
            inspect(s, owner, "queue");
        }
    }
}
pub(crate) fn after_producers(s: &mut StableSim) {
    if states().watches.is_empty() {
        return;
    }
    for i in 0..s.player_count() {
        if let Some(id) = s
            .player_at(i)
            .and_then(|p| p.champion())
            .filter(|e| e.name().as_deref() == Some(ID))
            .map(|e| e.id())
        {
            inspect(s, id, "post");
        }
    }
}
fn inspect(s: &mut StableSim, id: usize, stage: &str) {
    if !domain::inside(s, id) {
        return;
    }
    let key = crate::entity_key_ro(s, id);
    let now = s.tick();
    let (d, mut watch) = {
        let mut db = states();
        let Some(d) = db.actors.get(&key).and_then(|st| st.duel) else {
            return;
        };
        if !db
            .watches
            .get(&key)
            .is_some_and(|w| current_snapshot(w, d.start, now))
        {
            return;
        }
        let Some(w) = db.watches.remove(&key) else {
            return;
        };
        (d, w)
    };
    for old in &watch.last {
        let Some(e) = s.get_entity(old.id) else {
            continue;
        };
        if !e.is_alive() || e.kind() != Some(old.kind) || e.team() != old.team {
            continue;
        }
        let pos = e.pos();
        if pos == old.pos {
            continue;
        }
        let new = Sample {
            pos,
            radius: e.radius() as u64,
            ..*old
        };
        if let Some(home) = crossing(*old, new, d.center) {
            watch.jump_seen = true;
            let ok = s.entity_set_pos(new.id, home.0, home.1) && at(s, new.id) == Some(home);
            trace(
                s,
                id,
                format!(
                    "late_recovery stage={stage} monster={} previous={home:?} ok={ok}",
                    new.id
                ),
            );
        }
    }
    let mut db = states();
    if db
        .actors
        .get(&key)
        .and_then(|st| st.duel)
        .is_some_and(|live| live.start == d.start)
    {
        db.watches.entry(key).or_insert(watch);
    }
}
pub(super) fn forget(s: &StableSim, owner: usize) {
    let key = crate::entity_key_ro(s, owner);
    states().watches.remove(&key);
}
pub(super) fn monitor(s: &mut StableSim, owner: usize, d: Duel) -> i64 {
    let key = crate::entity_key_ro(s, owner);
    let now = s.tick();
    let mut watch = states().watches.remove(&key).unwrap_or_default();
    if watch.start != d.start {
        watch.last.clear();
        watch.jump_seen = false;
    }
    let mut live = Vec::with_capacity(watch.last.len().max(16));
    let mut gap = i64::MAX;
    for i in 0..s.entity_count() {
        let Some(e) = s.entity_at(i) else { continue };
        let kind = e.kind();
        if !neutral(kind) || !e.is_alive() {
            continue;
        }
        let mut sample = Sample {
            id: e.id(),
            kind: kind.unwrap(),
            team: e.team(),
            pos: e.pos(),
            radius: e.radius() as u64,
        };
        if clearance(sample.pos, d.center, sample.radius) <= 0 {
            if let Some(home) = watch
                .last
                .iter()
                .find(|a| a.id == sample.id)
                .and_then(|&old| recovery(old, sample, d.center, watch.tick, now))
            {
                watch.jump_seen = true;
                let orig = sample.pos;
                let ok =
                    s.entity_set_pos(sample.id, home.0, home.1) && at(s, sample.id) == Some(home);
                if ok {
                    sample.pos = home
                }
                trace(
                    s,
                    owner,
                    format!(
                        "teleport_recovery monster={} from={orig:?} previous={home:?} ok={ok}",
                        sample.id
                    ),
                );
            }
        }
        gap = gap.min(clearance(sample.pos, d.center, sample.radius));
        live.push(sample);
    }
    states().watches.insert(
        key,
        Watch {
            start: d.start,
            tick: now,
            last: live,
            jump_seen: watch.jump_seen,
        },
    );
    gap
}
#[cfg(test)]
mod tests {
    use super::*;
    const C: Point = (808000, 808000);
    fn sample(pos: Point) -> Sample {
        Sample {
            id: 42,
            kind: EntityKindV1::Jungle,
            team: 2,
            pos,
            radius: 15000,
        }
    }
    #[test]
    fn active_ring_covers_monster_art() {
        for k in [
            EntityKindV1::Jungle,
            EntityKindV1::Epic,
            EntityKindV1::Serpen,
        ] {
            assert!(blocks(Some(k), C, C, 15000));
            assert!(blocks(Some(k), (658000, 800000), C, 15000));
            assert!(!blocks(Some(k), (657999, 800000), C, 15000));
            assert!(!blocks(Some(k), (496000, 752000), C, 15000));
        }
        for k in [
            EntityKindV1::Champion,
            EntityKindV1::Summon,
            EntityKindV1::Minion,
        ] {
            assert!(!blocks(Some(k), C, C, 15000))
        }
    }
    #[test]
    fn restores_only_sudden_outside_to_inside_crossings() {
        let old = sample((496111, 752888));
        let new = sample(C);
        assert_eq!(recovery(old, new, C, 102, 103), Some(old.pos));
        assert_eq!(recovery(old, new, C, 102, 104), None);
        assert_eq!(recovery(new, old, C, 102, 103), None);
        assert_eq!(recovery(old, sample((260000, 355000)), C, 102, 103), None);
        assert_eq!(
            recovery(
                sample((657950, 808000)),
                sample((658800, 808000)),
                C,
                102,
                103
            ),
            None
        );
        assert_eq!(recovery(old, Sample { id: 22, ..new }, C, 102, 103), None);
        assert_eq!(
            recovery(
                old,
                Sample {
                    kind: EntityKindV1::Epic,
                    ..new
                },
                C,
                102,
                103
            ),
            None
        );
        assert_eq!(recovery(old, Sample { team: 1, ..new }, C, 102, 103), None);
    }

    #[test]
    fn late_sweep_requires_active_same_frame_and_same_domain() {
        for age in 0..480 {
            let w = Watch {
                start: 100,
                tick: 100 + age,
                last: vec![],
                jump_seen: false,
            };
            assert!(current_snapshot(&w, 100, 100 + age));
            assert!(!current_snapshot(&w, 101, 100 + age));
            assert!(!current_snapshot(&w, 100, 101 + age));
        }
        for tick in [0, 99, 580, 600] {
            assert!(!current_snapshot(
                &Watch {
                    start: 100,
                    tick,
                    last: vec![],
                    jump_seen: false,
                },
                100,
                tick
            ))
        }
    }
    #[test]
    fn late_sweep_preserves_interior_movement_and_small_steps() {
        for kind in [
            EntityKindV1::Jungle,
            EntityKindV1::Epic,
            EntityKindV1::Serpen,
        ] {
            let mob = |p| Sample { kind, ..sample(p) };
            assert_eq!(
                crossing(mob((200000, 600000)), mob(C), C),
                Some((200000, 600000))
            );
            assert_eq!(
                crossing(mob((650000, 808000)), mob((658000, 808000)), C),
                None
            );
            assert_eq!(
                crossing(mob((650000, 808000)), mob((658001, 808000)), C),
                Some((650000, 808000))
            );
            assert_eq!(crossing(mob(C), mob((840000, 830000)), C), None);
            assert_eq!(
                crossing(mob((320000, 200000)), mob((451000, 203000)), C),
                None
            );
        }
    }

    #[test]
    fn no_queued_effects_for_clean_or_later_duels() {
        let mut w = Watch {
            start: 60,
            ..Watch::default()
        };
        for tick in 60..540 {
            w.tick = tick;
            assert!(!queue_needed(&w, 60, tick));
        }
        w.jump_seen = true;
        assert!(queue_needed(&w, 60, 539));
        assert!(!queue_needed(&w, 539, 539));
        assert!(!queue_needed(&w, 60, 540));
    }
}
