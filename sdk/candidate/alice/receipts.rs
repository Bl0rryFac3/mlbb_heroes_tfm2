// HP changes are deferred by the 0.8 host. Only an outgoing Alice callback
// followed by a loss of HP on the same generation can pay for sustain.
use super::*;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Packet {
    Orb,
    Waltz,
    Landing,
    Scorch,
    Pulse,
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
pub(super) fn spell(s: &mut Sim, o: usize, v: usize, n: usize, phase: Packet) {
    let Some(e) = s.get_entity(v) else { return };
    let Some(kind) = e.kind() else { return };
    if !e.is_alive() || !e.is_targetable() || !alive(s, o) {
        return;
    }
    if kind != Kind::Summon {
        let k = entity_key_ro(s, o);
        let r = Receipt {
            tick: s.tick(),
            v: entity_key_ro(s, v),
            kind,
            phase,
            before: e.hp().0,
            net: None,
        };
        queue().entry(k).or_default().push(r)
    }
    s.checked_deal_damage(o, v, 0, n, AttackTypeV1::Skill);
}
fn paid(net: Option<usize>, before: usize, after: usize) -> bool {
    net.is_some_and(|n| n > 0) && before > after
}
pub(super) fn settle(s: &mut Sim, o: usize, a: &mut State) {
    let k = entity_key_ro(s, o);
    let t = s.tick();
    let Some(pending) = queue().remove(&k) else {
        return;
    };
    let mut by_cast: BTreeMap<(usize, Packet), (usize, bool)> = BTreeMap::new();
    for r in pending {
        let age = t.saturating_sub(r.tick);
        let v = r.v.entity_id;
        if s.get_entity(v).is_some() && entity_key_ro(s, v) != r.v {
            continue;
        }
        let hp = s.get_entity(v).map_or(0, |e| e.hp().0);
        if age == 0 || (age < 2 && r.net.is_none()) {
            queue().entry(k).or_default().push(r);
            continue;
        }
        if paid(r.net, r.before, hp) {
            let q = by_cast.entry((r.tick, r.phase)).or_default();
            q.0 += 1;
            q.1 |= r.kind == Kind::Champion;
        }
    }
    for ((tick, phase), (count, champ)) in by_cast {
        if a.paid.get(&phase).is_some_and(|&old| tick <= old) {
            continue;
        }
        a.paid.insert(phase, tick);
        match phase {
            Packet::Orb => {
                a.red.contact(t, !a.orb_credit, champ && !a.orb_hero);
                a.orb_credit = true;
                a.orb_hero |= champ;
            }
            Packet::Waltz | Packet::Landing => a.red.contact(t, true, champ),
            Packet::Scorch | Packet::Pulse => {
                let scorch = phase == Packet::Scorch;
                let amount = power(s, o).recovery(champ, if scorch { 3 } else { 1 });
                let hp = s.get_entity(o).unwrap().hp().0;
                s.checked_heal(o, o, amount);
                if scorch {
                    fx(s, o, "scorch", here(s, o));
                    sfx(s, o, 5)
                } else if a
                    .red
                    .since
                    .is_some_and(|i| tick.saturating_sub(i) % 120 == 0)
                {
                    sfx(s, o, 9)
                }
                trace!(
                    s,
                    o,
                    "heal={amount} before={hp} after={} phase={phase:?} contacts={count}",
                    s.get_entity(o).unwrap().hp().0
                );
            }
        }
        trace!(
            s,
            o,
            "paid={phase:?} count={count} champion={champ} stacks={}",
            a.red.count(t)
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receipts_require_credit() {
        assert!(!paid(None, 100, 10));
        assert!(!paid(Some(0), 100, 10));
        assert!(!paid(Some(11), 100, 100));
        assert!(paid(Some(1), 1, 0));
    }
}

use crate::domain::DomainOps as _;
