//! All geometry uses raw simulation coordinates. Hits and healing are resolved
//! from live positions and HP, never from a stored list of intended victims.
use super::*;
pub(super) const HITS: [usize; 9] = [12, 32, 48, 62, 74, 86, 98, 110, 122];
const SLOW: &str = "mlbb_yin_slow";
#[derive(Clone, Copy)]
pub(super) struct Dash {
    pub(super) start: usize,
    origin: Point,
    end: Point,
    dir: Dir,
    back: Option<Point>,
    kick: bool,
    paid: bool,
    healed: usize,
    context: yin_group::Group,
}
pub(super) fn dist(a: Point, b: Point) -> f64 {
    (a.0.abs_diff(b.0) as f64).hypot(a.1.abs_diff(b.1) as f64)
}
pub(super) fn mid(a: Point, b: Point) -> Point {
    ((a.0 + b.0) / 2, (a.1 + b.1) / 2)
}
pub(super) fn dir(a: Point, b: Point) -> Dir {
    let l = dist(a, b);
    if l < 1. {
        return (1., 0.);
    }
    ((b.0 as f64 - a.0 as f64) / l, (b.1 as f64 - a.1 as f64) / l)
}
pub(super) fn ray(a: Point, d: Dir, n: f64) -> Point {
    (
        (a.0 as f64 + d.0 * n).round().clamp(0., 960000.) as u64,
        (a.1 as f64 + d.1 * n).round().clamp(0., 960000.) as u64,
    )
}
fn legal(s: &StableSim, a: Point, d: Dir, n: f64, room: Option<Duel>) -> Point {
    let g = crate::current_grid(&crate::units(s));
    let mut last = a;
    for i in 1..=(n / 1000.).ceil() as usize {
        let mut p = ray(a, d, n.min((i * 1000) as f64));
        if let Some(r) = room {
            p = limit(p, r.center);
        }
        if !crate::path_is_clear(&g, (last.0 as f64, last.1 as f64), (p.0 as f64, p.1 as f64)) {
            break;
        }
        last = p;
    }
    last
}
pub(super) fn in_lane(a: Point, d: Dir, p: Point, len: f64, w: f64, r: f64) -> bool {
    let (x, y) = (p.0 as f64 - a.0 as f64, p.1 as f64 - a.1 as f64);
    let depth = x * d.0 + y * d.1;
    let side = (x * d.1 - y * d.0).abs();
    depth >= -r && depth <= len + r && side <= w + r
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Basic,
    Charged,
    Line,
    Dash,
    Ring,
    Frenzy,
    Finisher,
    Kick,
    Return,
}
fn packet(h: Hit, ad: usize, l: usize, alone: bool, hero: bool, plain: bool) -> usize {
    let b = ad.saturating_sub(104 + 6 * l);
    if plain {
        return if matches!(h, Hit::Basic | Hit::Charged) {
            ad
        } else {
            0
        };
    }
    // Hero pressure uses total AD, including level gains. Farming keeps
    // its previous bonus-AD curve, even for the last slam and Lieh's kick.
    let n = if hero {
        match h {
            Hit::Basic => ad,
            Hit::Charged => 18 + ad * 140 / 100,
            Hit::Line => 65 + ad * 85 / 100,
            Hit::Dash => 42 + ad * 50 / 100,
            Hit::Ring => 52 + ad * 65 / 100,
            Hit::Kick => 60 + ad * 75 / 100,
            Hit::Return => 72 + ad * 80 / 100,
            Hit::Frenzy => 26 + ad * 40 / 100,
            Hit::Finisher => 65 + ad * 80 / 100,
        }
    } else {
        match h {
            Hit::Basic => ad,
            Hit::Charged => ad + 10 + l,
            Hit::Line => 55 + 6 * l + b,
            Hit::Dash | Hit::Kick => 26 + 3 * l + 35 * b / 100,
            Hit::Ring | Hit::Return => 48 + 5 * l + 70 * b / 100,
            Hit::Frenzy | Hit::Finisher => 16 + 2 * l + 15 * b / 100,
        }
    };
    let n = if alone { n * 120 / 100 } else { n };
    if hero || matches!(h, Hit::Basic | Hit::Charged) {
        n
    } else {
        n * 75 / 100
    }
}

fn strike(s: &mut StableSim, id: usize, v: usize, h: Hit, d: Dir) -> bool {
    if !domain::allow(s, id, v, "yin impact") {
        return false;
    }
    let (Some(a), Some(e)) = (s.get_entity(id), s.get_entity(v)) else {
        return false;
    };
    let plain = matches!(
        e.kind(),
        Some(EntityKindV1::Tower | EntityKindV1::Nexus | EntityKindV1::Epic)
    );
    if !a.is_alive() || !e.is_alive() || a.team() == e.team() || (!e.is_targetable() && !plain) {
        return false;
    }
    let hero = e.is_champion() && real(s, v);
    let alone = solo(s, id);
    let hp = e.hp().0;
    let p = e.pos();
    let raw = packet(
        h,
        a.stat().attack,
        a.level().saturating_sub(1),
        alone,
        hero,
        plain,
    );
    if raw == 0 {
        return false;
    }
    if std::env::var_os("MLBB_YIN_TRACE").is_some() {
        trace(s,id,format_args!("packet {h:?} enemy={v} hero={hero} level={} ad={} defense={} hp={} max={} shield={} raw={raw}",a.level(),a.stat().attack,e.stat().defence,hp,e.hp().1,e.shield()));
    }
    let basic = matches!(h, Hit::Basic | Hit::Charged);
    if !plain {
        let key = crate::entity_key_ro(s, id);
        let r = Receipt {
            tick: s.tick(),
            v: crate::entity_key_ro(s, v),
            hit: h,
            before: hp,
            net: None,
            point: p,
            d,
            hero,
            alone,
            group: yin_group::group(s, id),
        };
        states().pending.entry(key).or_default().push(r);
    }
    s.checked_deal_damage(
        id,
        v,
        raw,
        0,
        if basic {
            AttackTypeV1::BaseAttack
        } else {
            AttackTypeV1::Skill
        },
    );
    true
}
// TFM2 0.8 queues damage until after apply(). Bind each outgoing receipt
// to its actor, victim generation, damage kind, original aim and group.
pub(super) struct Receipt {
    tick: usize,
    v: EntityKey,
    hit: Hit,
    before: usize,
    net: Option<(usize, usize)>,
    point: Point,
    d: Dir,
    hero: bool,
    alone: bool,
    group: yin_group::Group,
}
pub(super) fn record(s: &StableSim, id: usize, v: usize, amount: usize) {
    let t = s.tick();
    let key = crate::entity_key_ro(s, id);
    let target = crate::entity_key_ro(s, v);
    let Some(e) = s.get_entity(v) else { return };
    let hp = e.hp().0;
    let shield = e.shield();
    if let Some(r) = states().pending.get_mut(&key).and_then(|list| {
        list.iter_mut()
            .find(|r| r.v == target && r.net.is_none() && t.saturating_sub(r.tick) <= 2)
    }) {
        r.net = Some((amount, amount.saturating_sub(shield)));
        r.before = hp;
    }
}
fn loss(net: usize, before: usize, after: usize) -> usize {
    net.min(before.saturating_sub(after))
}
pub(super) fn settle(s: &mut StableSim, id: usize, st: &mut State) {
    let key = crate::entity_key_ro(s, id);
    let now = s.tick();
    let Some(batch) = states().pending.remove(&key) else {
        return;
    };
    let mut pay = [0; 3];
    for r in batch {
        let age = now.saturating_sub(r.tick);
        let v = r.v.entity_id;
        if age == 0 || (age < 2 && r.net.is_none()) {
            states().pending.entry(key).or_default().push(r);
            continue;
        }
        if r.group != yin_group::group(s, id)
            || s.get_entity(v).is_some()
                && (crate::entity_key_ro(s, v) != r.v || !domain::allow(s, id, v, "settle"))
        {
            continue;
        }
        let Some((amount, net)) = r.net else {
            trace(s, id, format!("no receipt {:?} v={v}", r.hit));
            continue;
        };
        if amount == 0 {
            continue;
        }
        let hp = loss(net, r.before, s.get_entity(v).map_or(0, |e| e.hp().0));
        trace(
            s,
            id,
            format!(
                "receipt {:?} enemy={v} loss={hp} hit={} solo={}",
                r.hit, r.tick, r.alone
            ),
        );
        let h = r.hit;
        if matches!(h, Hit::Charged | Hit::Basic) {
            if h == Hit::Charged && st.charge > r.tick {
                st.charge = 0;
                st.line = Some((r.tick + 26, r.d));
                s.entity_remove_buff(id, HASTE);
            }
            fx(
                s,
                id,
                if h == Hit::Charged { 4 } else { 1 },
                r.point,
                r.d.0 < 0.,
            );
            continue;
        }
        let idx = match h {
            Hit::Line => 0,
            Hit::Frenzy | Hit::Finisher => 1,
            _ => 2,
        };
        if r.alone {
            pay[idx] = pay[idx].max(hp * if r.hero { 8 } else { 4 } / 100);
        }
        let p = at(s, v).unwrap_or(r.point);
        let hero = r.hero;
        let room = st.duel;
        if let Some(m) = st.dash.as_mut() {
            if matches!(h, Hit::Dash | Hit::Kick) && hero && !m.paid {
                let mut b = BuffV1::timed(GUARD, 120);
                b.damaged_reduce = 15;
                replace(s, id, b);
                m.paid = true;
                trace(s, id, "guard 120");
            }
            if h == Hit::Kick && m.kick && hero && alive(s, v) && !immune(s, v) {
                let q = legal(s, p, m.dir, 6000., room);
                if q != p {
                    let push = dir(p, q);
                    let mut c = CcV1::of_kind(CcKindV1::ForceMove, 4);
                    c.dx = (push.0 * 1e6) as i64;
                    c.dy = (push.1 * 1e6) as i64;
                    c.speed = (dist(p, q) / 4.) as u64;
                    s.checked_apply_cc(id, v, &c);
                }
                fx(s, id, 13, p, m.dir.0 < 0.);
            }
        }
        if alive(s, v) && !immune(s, v) {
            if matches!(h, Hit::Ring | Hit::Return) {
                s.checked_apply_cc(id, v, &CcV1::stun(36));
                fx(s, id, 8, p, false);
                trace(s, id, format!("ring stun attempt v={v}"));
            }
            if matches!(h, Hit::Frenzy | Hit::Finisher) {
                let mut b = BuffV1::timed(SLOW, 12);
                b.move_speed_mult = -35;
                replace(s, v, b);
            }
        }
    }

    heal(s, id, &mut 0, pay[0]);
    heal(s, id, &mut st.frenzy_heal, pay[1]);
    if let Some(m) = st.dash.as_mut() {
        heal(s, id, &mut m.healed, pay[2]);
    }
}
fn heal(s: &mut StableSim, id: usize, paid: &mut usize, amount: usize) {
    let Some(e) = s.get_entity(id) else { return };
    let (hp, max) = e.hp();
    let pay = amount
        .min((max * 4 / 100).saturating_sub(*paid))
        .min(max.saturating_sub(hp));
    if pay > 0 && e.is_alive() {
        s.checked_heal(id, id, pay);
        trace(s, id, format!("vamp {pay}"));
        *paid += pay;
        fx(s, id, 16, at(s, id).unwrap(), false);
    }
}
fn hard(s: &StableSim, id: usize) -> bool {
    s.get_entity(id).is_none_or(|e| {
        (0..e.cc_count()).filter_map(|i| e.cc_at(i)).any(|c| {
            matches!(
                CcKindV1::from_code(c.kind),
                Some(
                    CcKindV1::Airborne
                        | CcKindV1::Stun
                        | CcKindV1::Fear
                        | CcKindV1::Charm
                        | CcKindV1::Taunt
                        | CcKindV1::ForceMove
                )
            )
        })
    })
}
fn lane(
    s: &mut StableSim,
    id: usize,
    a: Point,
    d: Dir,
    len: f64,
    w: f64,
    h: Hit,
    motion: Option<&Dash>,
) {
    let Some(team) = s.get_entity(id).map(|e| e.team()) else {
        return;
    };

    for i in 0..s.entity_count() {
        let Some(e) = s.entity_at(i) else { continue };
        let v = e.id();
        let p = e.pos();
        if !e.is_alive()
            || !e.is_targetable()
            || e.team() == team
            || !matches!(
                e.kind(),
                Some(
                    EntityKindV1::Champion
                        | EntityKindV1::Minion
                        | EntityKindV1::Jungle
                        | EntityKindV1::Summon
                )
            )
            || !in_lane(a, d, p, len, w, e.radius().min(5000) as f64)
            || !domain::allow(s, id, v, "yin lane")
        {
            continue;
        }
        if let Some(m) = motion.as_ref() {
            let key = format!("yin_{}_{}_{:?}", id, m.start, h);
            if has(s, v, &key) {
                continue;
            }
            s.add_buff(v, &BuffV1::timed(&key, 76));
        }
        strike(s, id, v, h, d);
    }
}
fn aim_point(s: &StableSim, a: Point, i: InputTargetV1) -> Option<Point> {
    match InputTargetKindV1::from_code(i.kind)? {
        InputTargetKindV1::Target => at(s, i.target_id),
        InputTargetKindV1::Pos => Some((i.x, i.y)),
        InputTargetKindV1::Dir => {
            let l = (i.dir_x as f64).hypot(i.dir_y as f64).max(1.);
            Some(ray(a, (i.dir_x as f64 / l, i.dir_y as f64 / l), 58000.))
        }
        _ => None,
    }
}
// Native attack selection is edge-to-edge. This allowance is only
// for a committed windup, never for initial selection or a dash.
fn in_contact(gap: f64, own: usize, target: usize) -> bool {
    gap <= (22_000 + own + target + 4_000) as f64
}
pub(super) fn begin(
    s: &mut StableSim,
    id: usize,
    st: &mut State,
    n: usize,
    i: InputTargetV1,
) -> bool {
    let t = s.tick();
    let Some(a) = at(s, id) else { return false };
    let Some(p) = aim_point(s, a, i) else {
        return false;
    };
    let d = dir(a, p);
    if st.warning.is_some() || st.frenzy.is_some() || hard(s, id) {
        return false;
    }
    if n == 0 {
        let v = i.target_id;
        let Some(e) = s.get_entity(v) else {
            return false;
        };
        if i.kind != InputTargetKindV1::Target.code()
            || !in_contact(
                dist(a, p),
                s.get_entity(id).map_or(0, |q| q.radius()),
                e.radius(),
            )
        {
            return false;
        }
        let charged = t < st.charge
            && !matches!(
                e.kind(),
                Some(EntityKindV1::Tower | EntityKindV1::Nexus | EntityKindV1::Epic)
            );
        let ok = strike(s, id, v, if charged { Hit::Charged } else { Hit::Basic }, d);
        st.visual.left = d.0 < 0.;
        st.visual.pose(
            if charged { "enhanced" } else { "attack" },
            t.saturating_sub(8),
            20,
        );
        return ok;
    }
    if t < st.busy {
        return false;
    }
    if n <= 2 && st.clocks()[n - 1] > t {
        sync(s, id, st);
        return false;
    }
    st.visual.left = d.0 < 0.;
    match n {
        1 if st.lieh() => {
            st.frenzy = Some((t, d));
            st.frenzy_heal = 0;
            st.cancel = false;
            st.enhanced[0] = t + 222;
            st.busy = t + 48;
            st.visual.pose("skill", t, 132);
            let mut b = BuffV1::timed(IMMUNE, 132);
            b.cc_immune = true;
            replace(s, id, b);
            fx(s, id, 14, ray(a, d, 20000.), d.0 < 0.);
        }
        1 => {
            st.normal[0] = t + 480;
            st.charge = t + 180;
            st.visual.pose("skill", t, 6);
            st.busy = t + 5;
            let mut b = BuffV1::timed(HASTE, 180);
            b.move_speed_mult = 30;
            replace(s, id, b);
        }
        2 => {
            let reach = (dist(a, p) + 9000.).min(58000.);
            let end = legal(s, a, d, reach, st.duel);
            if dist(a, end) < 1000. {
                return false;
            }
            if st.lieh() {
                st.enhanced[1] = t + 540;
            } else {
                st.normal[1] = t + 540;
            }
            st.dash = Some(Dash {
                origin: a,
                end,
                start: t,
                dir: d,
                back: None,
                kick: st.lieh(),
                paid: false,
                healed: 0,
                context: yin_group::group(s, id),
            });
            st.busy = t + 17;
            st.visual.pose("skill2", t, 18);
        }
        3 => {
            let v = i.target_id;
            if st.lieh()
                || i.kind != InputTargetKindV1::Target.code()
                || !eligible(s, id, v, 32000.)
            {
                shorten(s, id, SkillSlotV1::Ult, 180);
                return false;
            }
            st.warning = Some((t, v));
            st.interrupted = false;
            st.busy = t + 30;
            st.visual.pose("ult", t, 30);
            sample(s, id, 9, p, false, 0);
            sample(s, id, 10, mid(a, p), d.0 < 0., 0);
        }
        _ => return false,
    }
    true
}
fn step(s: &mut StableSim, id: usize, m: &mut Dash, room: Option<Duel>) -> bool {
    let t = s.tick() - m.start;
    if m.context != yin_group::group(s, id) || t >= 72 {
        return false;
    }
    if (4..=14).contains(&t) {
        if hard(s, id) {
            return false;
        }
        let a = at(s, id).unwrap();
        let end = ray(
            m.origin,
            dir(m.origin, m.end),
            dist(m.origin, m.end) * (t - 3) as f64 / 11.,
        );
        if !s.entity_set_pos(id, end.0, end.1) {
            return false;
        }
        let b = at(s, id).unwrap();
        if t % 2 == 0 {
            sample(s, id, 6, mid(a, b), m.dir.0 < 0., (t - 4) * 8 / 10);
        }
        lane(
            s,
            id,
            a,
            dir(a, b),
            dist(a, b),
            7000.,
            if m.kick { Hit::Kick } else { Hit::Dash },
            Some(m),
        );
    }
    if t < 60 {
        if t % 4 == 0 {
            sample(s, id, 7, m.origin, false, t / 4 % 9);
        }
    } else {
        if t == 60 {
            let now = at(s, id).unwrap();
            m.back = Some(legal(
                s,
                m.origin,
                dir(m.origin, now),
                dist(m.origin, now).min(98000.),
                room,
            ));
        }
        let Some(b) = m.back else { return false };
        let d = dir(m.origin, b);
        let len = dist(m.origin, b) / 12.;
        let p = ray(m.origin, d, len * (t - 60) as f64);
        if t % 2 == 0 {
            sample(s, id, 7, p, false, (t - 60) * 8 / 11);
        }
        lane(
            s,
            id,
            p,
            d,
            len,
            7000.,
            if m.kick { Hit::Return } else { Hit::Ring },
            Some(m),
        );
    }
    t < 71
}
fn finished(t: usize, cancel: bool) -> bool {
    t >= 132 || (t >= 48 && cancel)
}
pub(super) fn update_combat(s: &mut StableSim, id: usize, st: &mut State) {
    let t = s.tick();
    let Some(a) = at(s, id) else { return };
    if st.charge != 0 {
        if t >= st.charge {
            st.charge = 0;
            s.entity_remove_buff(id, HASTE);
        } else if (st.charge - t) % 6 == 0 {
            let mut b = BuffV1::timed(HASTE, 7);
            b.move_speed_mult = ((st.charge - t) / 6) as i32;
            replace(s, id, b);
        }
    }
    if let Some((due, d)) = st.line {
        if t >= due {
            st.line = None;
            lane(s, id, a, d, 48000., 7000., Hit::Line, None);
            fx(s, id, 5, ray(a, d, 24000.), d.0 < 0.);
            st.normal[0] = st.normal[0].saturating_sub(168).max(t);
            let cut = slot(s, id, SkillSlotV1::Skill).min(168);
            if cut > 0 {
                s.entity_reduce_cooldown(id, SkillSlotV1::Skill, cut);
            }
            trace(s, id, format!("line refund={cut}"));
        }
    }
    if let Some(mut m) = st.dash.take() {
        if step(s, id, &mut m, st.duel) {
            st.dash = Some(m);
        }
    }
    if let Some((start, d)) = st.frenzy {
        let elapsed = t - start;
        if finished(elapsed, st.cancel) {
            st.enhanced[0] = t + 90;
            st.busy = t;
            st.frenzy = None;
            st.cancel = false;
            st.visual.action = None;
            s.entity_remove_buff(id, IMMUNE);
            sync(s, id, st);
            trace(s, id, format!("frenzy end={elapsed} ready={}", t + 90));
        } else if HITS.contains(&elapsed) {
            lane(
                s,
                id,
                a,
                d,
                40000.,
                12000.,
                if elapsed == HITS[8] {
                    Hit::Finisher
                } else {
                    Hit::Frenzy
                },
                None,
            );
            fx(s, id, 15, ray(a, d, 19000.), d.0 < 0.);
            trace(s, id, format!("strike +{elapsed}"));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hitboxes_and_disengage() {
        assert!(in_contact(42_000., 10_000, 10_000));
        assert!(in_contact(43_930., 10_000, 10_000));
        assert!(!in_contact(46_001., 10_000, 10_000));
        assert!(!in_contact(66_000., 10_000, 23_000));
    }
    #[test]
    fn bounded_receipts() {
        assert_eq!(loss(0, 120, 40), 0);
        assert_eq!(loss(80, 12, 0), 12);
        assert_eq!(loss(24, 120, 20), 24);
        assert_eq!(loss(80, 12, 14), 0);
    }
    #[test]
    fn level_one_packets() {
        let raw = |h| packet(h, 104, 0, true, true, false);
        assert_eq!(
            (raw(Hit::Basic), raw(Hit::Charged), raw(Hit::Line)),
            (124, 195, 183)
        );
        assert_eq!(
            (raw(Hit::Dash), raw(Hit::Ring), raw(Hit::Frenzy)),
            (112, 142, 80)
        );
        assert_eq!(packet(Hit::Charged, 104, 0, true, false, true), 104);
        assert_eq!(packet(Hit::Line, 104, 0, true, false, false), 49);
    }
    #[test]
    fn ranked_hero_and_camp_damage_are_independent() {
        assert_eq!(packet(Hit::Line, 170, 11, false, true, false), 209);
        assert_eq!(packet(Hit::Frenzy, 210, 11, false, true, false), 110);
        assert_eq!(packet(Hit::Dash, 210, 11, false, true, false), 147);
    }
    #[test]
    fn full_lieh_string_and_camp_guardrails() {
        let raw = |h| packet(h, 128, 4, true, true, false);
        assert_eq!(raw(Hit::Kick) + raw(Hit::Return), 395);
        assert_eq!(8 * raw(Hit::Frenzy) + raw(Hit::Finisher), 936);
        assert_eq!(raw(Hit::Charged) + raw(Hit::Line), 443);
        for h in [
            Hit::Kick,
            Hit::Return,
            Hit::Finisher,
            Hit::Line,
            Hit::Frenzy,
        ] {
            assert_eq!(packet(h, 128, 4, true, false, true), 0);
        }
        assert_eq!(packet(Hit::Finisher, 128, 4, true, false, false), 21);
        assert_eq!(packet(Hit::Kick, 128, 4, false, false, false), 28);
        assert_eq!(packet(Hit::Return, 128, 4, true, false, false), 60);
    }
    #[test]
    fn avoidable_and_directional() {
        for d in [(1., 0.), (-1., 0.), (0., 1.)] {
            let p = (210000, 350000);
            assert!(in_lane(p, d, ray(p, d, 40000.), 40000., 12000., 0.));
            assert!(!in_lane(p, d, ray(p, d, -4000.), 40000., 12000., 0.));
            assert!(!in_lane(
                p,
                d,
                ray(p, (d.1, -d.0), 13000.),
                40000.,
                12000.,
                0.
            ));
        }
    }
    #[test]
    fn cancel_wins_at_boundary() {
        let run = |cancel| {
            let mut hits = 0;
            for t in 0..150 {
                if finished(t, cancel) {
                    return (hits, t + 90);
                }
                if HITS.contains(&t) {
                    hits += 1;
                }
            }
            unreachable!()
        };
        assert_eq!(run(true), (2, 138));
        assert_eq!(run(false), (9, 222));
    }
}
