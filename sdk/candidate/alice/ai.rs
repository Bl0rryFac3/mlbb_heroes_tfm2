use super::*;
pub(super) struct Ai;
impl StablePlayerAi for Ai {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_alice_engage".into()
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
            let (orb, charge, can_shoot, red) = {
                let states = states();
                let a = states.get(&k)?;
                if a.pending.is_some() || a.busy > t {
                    return None;
                }
                (
                    a.ball
                        .as_ref()
                        .filter(|_| a.clock.recast(t))
                        .map(|b| (b.at, a.orb_credit, a.orb_hero)),
                    a.clock.due,
                    a.legal(Cast::Gleam, t) && a.ball.is_none(),
                    a.red.count(t),
                )
            };
            let ready = |slot| {
                me.cooldown(slot)
                    .is_some_and(|c| c.unlocked && c.charges > 0 && c.remaining == 0)
            };
            let mut enemies = Vec::new();
            let mut friends = Vec::new();
            for j in 0..s.champion_count() {
                let i = s.champion_id_at(j);
                let Some(v) = s.get_entity(i) else { continue };
                if i == o || !v.is_alive() || !v.is_targetable() || !s.is_visible(team, i) {
                    continue;
                }
                if v.team() == team {
                    friends.push(v.pos())
                } else if dist(p, v.pos()) < 180000. {
                    enemies.push((i, v.pos(), dist(p, v.pos())))
                }
            }
            enemies.sort_by(|a, b| a.2.total_cmp(&b.2));
            let mut todo = Vec::new();
            let shoot = |q: Point| {
                let end = ray(p, dir(p, q), dist(p, q).clamp(5000., 125000.));
                InputV1::action(InputKindV1::Skill, InputTargetV1::pos(end.0, end.1))
            };
            let sweep = InputV1::action(InputKindV1::Skill2, InputTargetV1::default());
            let ult = InputV1::action(InputKindV1::Ult, InputTargetV1::default());
            let safe = |q| !hostile_tower(&s, team, q, 73000.) && clear(&terrain(&s), q);
            if let Some(&(i, q, d)) = enemies.first() {
                let retreat = hp * 100 <= max * 30
                    || base.is_some_and(|b| {
                        b.kind == InputKindV1::Move.code()
                            && dist((b.x, b.y), q) > d + 24000.
                            && hp * 2 < max
                    });
                let crowded = enemies.iter().filter(|v| dist(v.1, q) < 49000.).count() >= 2;
                let allies = friends.iter().filter(|&&v| dist(v, q) < 95000.).count();
                let favorable =
                    allies + 1 >= enemies.iter().filter(|v| dist(v.1, q) < 100000.).count();
                let advance = !retreat && hp * 100 > 45 * max && favorable;
                let w = charge.is_none() && ready(SkillSlotV1::Skill2) && d <= 34400.;
                let u = charge.is_none() && ready(SkillSlotV1::Ult);
                let skill = ready(SkillSlotV1::Skill);
                if let Some((at, _, hero)) = orb {
                    let gap = enemies
                        .iter()
                        .map(|v| dist(v.1, at))
                        .fold(f64::INFINITY, f64::min);
                    let escape = retreat && gap > d + 30000.;
                    let enter = advance && gap <= 18500. && d > 26000. && hero && gap + 12000. < d;
                    if skill && (enter || escape) && safe(at) && !blocked(&s, o, true) {
                        todo.push(shoot(at))
                    }
                    if u && advance
                        && d <= 106000.
                        && (crowded || allies > 0 || hero || d < 87000.)
                        && safe(q)
                    {
                        todo.insert(0, ult)
                    }
                }
                if charge.is_none() {
                    if w && (retreat || red == 2 || d < 24000.) {
                        todo.push(sweep)
                    }
                    if retreat {
                        if skill && can_shoot && d < 70000. {
                            todo.push(shoot(ray(p, dir(q, p), 95000.)))
                        }
                        if u && d < 35000. {
                            todo.push(ult)
                        }
                    } else {
                        if skill && can_shoot && d < 116000. {
                            todo.push(shoot(q))
                        }
                        if u && d < 36000. && (crowded || red > 0 || hp * 2 < max) {
                            todo.push(ult)
                        }
                        if w {
                            todo.push(sweep)
                        }
                        if ready(SkillSlotV1::Attack) && d < 24000. {
                            todo.push(InputV1::action(
                                InputKindV1::Attack,
                                InputTargetV1::target(i),
                            ))
                        }
                    }
                }
                if retreat && d < 73000. {
                    let z = ray(p, dir(q, p), 24000.);
                    if safe(z) {
                        todo.push(InputV1::move_to(z.0, z.1))
                    }
                } else if charge.is_some() && d > 15000. && d < 66000. && safe(q) {
                    todo.push(InputV1::move_to(q.0, q.1))
                }
            } else if charge.is_none() {
                // Only assist farming already ordered by the host. Never acquire a neutral camp from a lane.
                let targets = foes(&s, team, p, 54000.)
                    .into_iter()
                    .filter(|&i| s.is_visible(team, i))
                    .collect::<Vec<_>>();
                if let Some(v) = base
                    .and_then(|b| {
                        targets.iter().find(|&&v| {
                            b.target.kind == InputTargetKindV1::Target.code()
                                && b.target.target_id == v
                        })
                    })
                    .and_then(|&i| s.get_entity(i))
                {
                    let q = v.pos();
                    let local = dist(p, q) <= 34000.;
                    if local && ready(SkillSlotV1::Skill2) {
                        todo.push(sweep)
                    }
                    if can_shoot
                        && ready(SkillSlotV1::Skill)
                        && (targets.len() >= 2 || v.kind() != Some(Kind::Minion))
                    {
                        todo.push(shoot(q))
                    }
                }
            }
            todo
        };
        actions.into_iter().find(|i| c.is_valid_input(i))
    }
}

// The stock brain attempts an immediate, automatic recast. Keep the ordinary
// cooldown intact until there is both a useful destination and a legal input.
pub(super) fn want_blink(s: &Sim, o: usize, at: Point, hero: bool) -> bool {
    let Some(me) = s.get_entity(o) else {
        return false;
    };
    let team = me.team();
    let p = me.pos();
    let (hp, max) = me.hp();
    let mut near = f64::INFINITY;
    let mut gap = near;
    let mut support = 1;
    let mut foes = 0;
    for j in 0..s.champion_count() {
        let i = s.champion_id_at(j);
        let Some(v) = s.get_entity(i) else { continue };
        if i == o || !v.is_alive() || !v.is_targetable() || !s.is_visible(team, i) {
            continue;
        }
        let d = dist(v.pos(), at);
        if v.team() == team {
            support += usize::from(d < 95000.)
        } else {
            near = near.min(dist(p, v.pos()));
            gap = gap.min(d);
            foes += usize::from(d < 100000.)
        }
    }
    let exit = hp * 2 < max && near < 75000. && gap > near + 28000.;
    let approach = hero
        && hp * 100 > 45 * max
        && gap < 22000.
        && gap + 11000. < near
        && near > 25500.
        && support >= foes;
    (exit || approach)
        && !hostile_tower(s, team, at, 73000.)
        && clear(&terrain(s), at)
        && !blocked(s, o, true)
}
