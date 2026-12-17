use super::*;
pub(super) struct Ai;
impl StablePlayerAi for Ai {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_thamuz_engage".into()
    }
    fn priority(&self) -> i32 {
        175
    }
    fn matches(&self, i: &StableAiInit) -> bool {
        i.champion_name == HERO
    }
    fn think(&mut self, c: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        if base.is_some_and(|b| b.kind == InputKindV1::Return.code()) {
            return None;
        }
        let pl = c.player_id();
        let actions = {
            let s = c.sim()?;
            let me = s.get_player(pl)?.champion()?;
            let o = me.id();
            if !me.is_alive() || blocked(&s, o, false) {
                return None;
            }
            let p = me.pos();
            let team = me.team();
            let t = s.tick();
            let (hp, max) = me.hp();
            let k = entity_key_ro(&s, o);
            let (away, returning, charge, active) = {
                let guard = states();
                let a = guard.get(&k)?;
                if a.pending.is_some() || a.busy > t || a.jump.is_some() {
                    return None;
                }
                (
                    a.pair.is_some(),
                    a.pair.as_ref().is_some_and(|b| matches!(b.leg, Leg::Back)),
                    a.rage.ready > t && a.pair.is_none(),
                    a.form.is_some(),
                )
            };
            let ready = |slot| {
                me.cooldown(slot)
                    .is_some_and(|v| v.unlocked && v.charges > 0 && v.remaining == 0)
            };
            let mut friends = vec![];
            let mut foes_near = vec![];
            for j in 0..s.champion_count() {
                let i = s.champion_id_at(j);
                let Some(v) = s.get_entity(i) else { continue };
                if o == i || !v.is_alive() || !v.is_targetable() || !s.is_visible(team, i) {
                    continue;
                }
                if v.team() == team {
                    friends.push(v.pos())
                } else if dist(p, v.pos()) < 125000. {
                    foes_near.push((i, v.pos(), dist(p, v.pos())))
                }
            }
            foes_near.sort_by(|a, b| a.2.total_cmp(&b.2));
            let mut todo = Vec::new();
            let safe = |q| !hostile_tower(&s, team, q, 73000.) && clear(&terrain(&s), q);
            let pos = |kind, q: Point| InputV1::action(kind, InputTargetV1::pos(q.0, q.1));
            let jump = ready(SkillSlotV1::Skill2) && !blocked(&s, o, true);
            let launch = ready(SkillSlotV1::Skill) && !away;
            let ult = ready(SkillSlotV1::Ult) && !active;
            let attack = |v| InputV1::action(InputKindV1::Attack, InputTargetV1::target(v));
            if let Some(&(v, q, d)) = foes_near.first() {
                let outnumbered = foes_near.iter().filter(|i| dist(i.1, q) < 95000.).count()
                    > 1 + friends.iter().filter(|&&i| dist(i, q) < 95000.).count();
                let withdrawing = base.is_some_and(|b| {
                    b.kind == InputKindV1::Move.code()
                        && dist((b.x, b.y), q) > d + 24000.
                        && hp * 2 < max
                });
                let retreat = withdrawing
                    || (!active && !ult && hp * 100 < 30 * max)
                    || (outnumbered && hp * 2 < max);
                if ult && d <= 28500. && (hp * 100 <= 85 * max || outnumbered || away || d < 20000.)
                {
                    todo.push(InputV1::action(InputKindV1::Ult, InputTargetV1::default()))
                }
                if retreat && d < 78000. {
                    let dest = ray(p, dir(q, p), 48000.);
                    if jump && safe(dest) {
                        todo.push(pos(InputKindV1::Skill2, dest))
                    }
                    if launch {
                        todo.push(pos(InputKindV1::Skill, q))
                    }
                    if safe(dest) {
                        todo.push(InputV1::move_to(dest.0, dest.1))
                    }
                } else if !retreat {
                    if charge && d <= 24000. && ready(SkillSlotV1::Attack) {
                        todo.push(attack(v))
                    }
                    if launch
                        && d < 83500.
                        && (!charge || d > 37000. || !ready(SkillSlotV1::Attack))
                    {
                        todo.push(pos(
                            InputKindV1::Skill,
                            ray(p, dir(p, q), (d + 5000.).min(83500.)),
                        ))
                    }
                    if jump
                        && !outnumbered
                        && d < 54000.
                        && d > 23500.
                        && hp * 100 > 35 * max
                        && (away && !returning || !launch && active)
                        && safe(q)
                    {
                        todo.push(pos(InputKindV1::Skill2, q))
                    }
                    if d <= 24000. && ready(SkillSlotV1::Attack) {
                        todo.push(attack(v))
                    }
                    if (charge || away || active)
                        && !outnumbered
                        && d > 22000.
                        && d < 88000.
                        && safe(q)
                    {
                        let z = ray(p, dir(p, q), d - 13500.);
                        todo.push(InputV1::move_to(z.0, z.1))
                    }
                }
            } else if let Some(v) = base
                .filter(|b| b.target.kind == InputTargetKindV1::Target.code())
                .and_then(|b| s.get_entity(b.target.target_id))
            {
                let q = v.pos();
                let d = dist(p, q);
                if s.is_visible(team, v.id())
                    && v.is_alive()
                    && v.team() != team
                    && matches!(
                        v.kind(),
                        Some(Kind::Jungle | Kind::Minion | Kind::Epic | Kind::Serpen)
                    )
                {
                    if charge && d < 24000. {
                        todo.push(attack(v.id()))
                    }
                    if launch
                        && d < 70000.
                        && (v.kind() != Some(Kind::Minion) || foes(&s, team, q, 16000.).len() >= 2)
                    {
                        todo.push(pos(InputKindV1::Skill, q))
                    }
                    if jump
                        && away
                        && !returning
                        && v.kind() == Some(Kind::Jungle)
                        && d < 53000.
                        && safe(q)
                    {
                        todo.push(pos(InputKindV1::Skill2, q))
                    }
                }
            }
            todo
        };
        actions.into_iter().find(|i| c.is_valid_input(i))
    }
}
/// Recall never borrows the host skill slot or starts its cooldown again.
pub(super) fn recall(s: &Sim, team: usize, p: Point, q: Point, age: usize) -> bool {
    if age < 7 {
        return false;
    }
    let d = dir(q, p);
    let gap = dist(q, p);
    for j in 0..s.champion_count() {
        let Some(e) = s.get_entity(s.champion_id_at(j)) else {
            continue;
        };
        if team == e.team() || !e.is_alive() || !e.is_targetable() || !s.is_visible(team, e.id()) {
            continue;
        }
        if entry(q, d, gap, e.pos(), 5000. + e.radius() as f64).is_some()
            && (age > 30 || dist(q, e.pos()) > 14000. || gap <= 26000.)
        {
            return true;
        }
    }
    age > 60 && gap < 44000.
}
