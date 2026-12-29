//! Pair the native outgoing callback with positive HP loss in the same simulation.
use super::*;
#[derive(Copy, Clone, Debug)]
pub(super) enum Packet {
    Basic(bool, Option<u64>, Point, Power),
    Scythe,
    Other,
    Lava,
}
struct Receipt {
    tick: usize,
    v: EntityKey,
    kind: Kind,
    phase: Packet,
    before: usize,
    net: Option<usize>,
}
static QUEUE: LazyLock<Mutex<HashMap<EntityKey, Vec<Receipt>>>> = LazyLock::new(Default::default);
fn queue() -> MutexGuard<'static, HashMap<EntityKey, Vec<Receipt>>> {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
}
pub(super) fn discard(k: EntityKey) {
    queue().remove(&k);
}
pub(super) fn record(s: &Sim, o: usize, v: usize, amount: usize) {
    let k = entity_key_ro(s, o);
    let key = entity_key_ro(s, v);
    if let Some(e) = s.get_entity(v) {
        let hp = e.hp().0;
        let net = amount.saturating_sub(e.shield());
        let t = s.tick();
        if let Some(r) = queue().get_mut(&k).and_then(|v| {
            v.iter_mut()
                .find(|r| r.v == key && r.net.is_none() && t.saturating_sub(r.tick) <= 2)
        }) {
            r.before = hp;
            r.net = Some(net);
        }
    }
}
pub(super) fn strike(s: &mut Sim, o: usize, v: usize, n: usize, phase: Packet) {
    let Some(e) = s.get_entity(v) else { return };
    let Some(kind) = e.kind() else { return };
    if !e.is_alive() || !e.is_targetable() || !alive(s, o) {
        return;
    }
    let k = entity_key_ro(s, o);
    let r = Receipt {
        tick: s.tick(),
        v: entity_key_ro(s, v),
        kind,
        phase,
        before: e.hp().0,
        net: None,
    };
    queue().entry(k).or_default().push(r);
    match phase {
        Packet::Basic(..) => {
            s.checked_deal_damage(o, v, n, 0, AttackTypeV1::BaseAttack);
        }
        Packet::Lava => {
            s.checked_deal_damage_typed(o, v, n, DamageTypeV1::Fixed, AttackTypeV1::Skill);
        }
        _ => {
            s.checked_deal_damage(o, v, n, 0, AttackTypeV1::Skill);
        }
    }
}
pub(super) fn settle(s: &mut Sim, o: usize, a: &mut State) {
    let k = entity_key_ro(s, o);
    let t = s.tick();
    let Some(list) = queue().remove(&k) else {
        return;
    };
    let mut choice = None;
    for r in list {
        let v = r.v.entity_id;
        if r.tick > t || s.get_entity(v).is_some() && entity_key_ro(s, v) != r.v {
            continue;
        }
        if r.tick == t || (r.tick + 2 > t && r.net.is_none()) {
            queue().entry(k).or_default().push(r);
            continue;
        }
        let hp = s.get_entity(v).map_or(0, |e| e.hp().0);
        if !positive(r.net, r.before, hp) {
            continue;
        }
        if let Packet::Basic(armed, charge, p, power) = r.phase {
            fx(s, o, "contact", p);
            sfx(s, o, 0);
            if armed {
                let proc = a.rage.hit(
                    s.seed() ^ (o as u64).wrapping_mul(0xd1b54a32d192ed03),
                    charge,
                );
                if charge.is_some() && alive(s, v) {
                    slow(s, v, 30, 60)
                }
                if proc {
                    fx(s, o, "warning", p);
                    sfx(s, o, 9);
                    a.lava.push((r.tick + 45, p, power.lava()))
                }
                trace!(
                    s,
                    o,
                    "paid basic={v} chance={} proc={proc} charge={charge:?} hp={hp}",
                    a.rage.chance()
                );
            }
        }
        if matches!(r.phase, Packet::Basic(..) | Packet::Scythe)
            && matches!(r.kind, Kind::Champion | Kind::Jungle)
            && a.form
                .is_some_and(|(start, _)| heal_due(r.tick, start, a.next_heal))
        {
            let hero = r.kind == Kind::Champion;
            if choice.is_none() || hero {
                choice = Some((r.tick, hero))
            }
        }
    }
    if let Some((tick, hero)) = choice {
        let (before, max) = s.get_entity(o).unwrap().hp();
        if before >= max || before == 0 {
            return;
        }
        let want = (max * 15 / if hero { 1000 } else { 2000 }).min(max - before);
        a.next_heal = tick + 24;
        s.checked_heal(o, o, want);
        let now = s.get_entity(o).unwrap().hp().0;
        if now > before {
            art(s, o, "mlbb_thamuz_heal", 12);
            sfx(s, o, 7)
        }
        trace!(
            s,
            o,
            "heal={} want={want} hero={hero} before={before} after={now}",
            now.saturating_sub(before)
        );
    }
}

use crate::domain::DomainOps as _;
