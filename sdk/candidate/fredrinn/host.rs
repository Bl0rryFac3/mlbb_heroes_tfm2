impl StableEffectType for Act {
    fn apply(&self, s: &mut StableSim, _: u64, id: usize, input: InputTargetV1) {
        let Some(c) = s.get_entity(id).filter(|e| e.is_alive()) else {
            return;
        };
        let (p, team, t, ad, level) = (c.pos(), c.team(), s.tick(), c.stat().attack, c.level());
        let key = crate::entity_key_ro(s, id);
        let d = aim(s, p, input).unwrap_or((if team == 0 { 1. } else { -1. }, 0.));
        let work = states().remove(&key);
        let Some(mut a) = work else { return };
        if a.last == Some(t)
            || a.cast.is_some_and(|m| !m.done)
            || !a.res.pay(*self, t, unlocked(s, id))
        {
            trace(s, id, format_args!("skip={self:?}"));
            states().insert(key, a);
            return;
        }
        a.last = Some(t);
        a.cast = None;
        a.pulse = None;
        a.body.left = d.0 < 0.;
        trace(
            s,
            id,
            format_args!(
                "cast={self:?} p={p:?} aim={d:?} level={level} team={team} points={} energy={}",
                a.res.live(t),
                a.res.crystal
            ),
        );
        match self {
            Basic => {
                let v = input.target_id;
                if let Some(e) = s
                    .get_entity(v)
                    .filter(|e| e.is_alive() && e.is_targetable() && e.team() != team)
                {
                    let org = e.kind().is_some_and(organic);
                    let long = org && t < a.long;
                    let lift = org && t < a.lift;
                    if gap(p, e.pos()) <= e.radius() as f64 + if long { 38000. } else { 26000. } {
                        a.body.basic = swing(long, lift);
                        if a.body.until <= t {
                            a.body.until = t + 13;
                        }
                        a.hit(s, id, v, Basic, ad + if long { 28 } else { 0 });
                        if long {
                            a.long = 0;
                            s.entity_remove_buff(id, "fr_reach");
                            directional(s, id, p, "arc", d);
                        }
                        if lift {
                            a.lift = 0;
                            if !immune(s, v)
                                && !s
                                    .get_entity(v)
                                    .is_some_and(|e| matches!(e.kind(), Some(EntityKindV1::Epic)))
                            {
                                s.checked_apply_cc(id, v, &CcV1::of_kind(CcKindV1::Airborne, 18));
                            }
                        }
                        line(s, id, "basic");
                        sound(s, id, "mlbb_gusion_sfx_attack", 0);
                        trace(s, id, format_args!("swing={} victim={v}", a.body.basic));
                    }
                }
            }
            _ => {
                let end = if *self == Dash {
                    legal(s, p, d, 34000)
                } else {
                    p
                };
                a.cast = Some(Cast {
                    act: *self,
                    t,
                    p,
                    d,
                    end,
                    done: false,
                });
                a.body.until = 0;
                match self {
                    Dash => {
                        directional(s, id, p, "trail", d);
                        line(s, id, "skill2");
                        sound(s, id, "mlbb_gusion_sfx_s2_recall", 4);
                    }
                    Wrath => {
                        directional(s, id, p, "fan", d);
                        line(s, id, "ult");
                    }
                    Thrust => line(s, id, "skill"),
                    Pulse => line(s, id, "pulse"),
                    Basic => {}
                }
            }
        }
        a.draw(s, id);
        states().insert(key, a);
    }
    fn expected_damage(&self, v: &StatV1) -> (usize, usize) {
        let extra = v.attack.saturating_sub(91);
        (
            match self {
                Basic => v.attack,
                Thrust => 89 + extra * 55 / 100,
                Dash => 65 + extra * 65 / 100,
                Pulse => 70 + extra * 55 / 100,
                Wrath => 145,
            },
            0,
        )
    }
    fn may_adjust_range(&self) -> bool {
        matches!(self, Self::Basic)
    }
    fn range_adjust(&self, e: &StableEntityView, v: &StableEntityView) -> u64 {
        if matches!(self, Self::Basic) && v.kind().is_some_and(organic) && e.has_buff("fr_reach") {
            12000
        } else {
            0
        }
    }
}
impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }
    fn on_spawn(&mut self, s: &mut StableSim, _: usize, id: usize) {
        let key = crate::entity_key(s, id);
        if let Some(old) = self.key.replace(key) {
            forget(old)
        }
        let mut a = State::default();
        if let Some(c) = s.get_entity(id) {
            a.prev_hp = c.hp().0;
            a.body.left = c.team() != 0;
        }
        a.draw(s, id);
        trace(
            s,
            id,
            format_args!("spawn hp={} left={}", a.prev_hp, a.body.left),
        );
        states().insert(key, a);
    }
    fn on_dead(&mut self, s: &mut StableSim, _: usize) {
        if let Some(k) = self.key.take() {
            let old = states().remove(&k);
            OUT.lock().unwrap().remove(&k);
            if let Some(a) = old {
                for tag in [
                    a.body.tag.as_str(),
                    a.body.hud.as_str(),
                    "fr_armor",
                    "fr_reach",
                ] {
                    s.entity_remove_buff(k.entity_id, tag);
                }
                trace(
                    s,
                    k.entity_id,
                    format_args!("death clear points={}", a.res.points),
                );
            }
        }
    }
    fn on_attack(&mut self, s: &mut StableSim, _: usize, id: usize, v: usize, d: &mut usize) {
        let Some(e) = s.get_entity(v) else { return };
        let target = crate::entity_key_ro(s, v);
        let key = crate::entity_key_ro(s, id);
        let mut g = OUT.lock().unwrap();
        if let Some(p) = g.get_mut(&key) {
            p.retain(|x| x.1 + 1 >= s.tick());
            if let Some(i) = p.iter().position(|x| x.0 == target) {
                p.remove(i).2.store(
                    d.saturating_sub(e.shield()).saturating_add(1),
                    Ordering::Relaxed,
                );
            }
        }
    }
    fn on_damaged(&mut self, s: &mut StableSim, _: usize, id: usize, from: usize, amt: usize) {
        if amt == 0 || id == from {
            return;
        }
        if let Some(k) = self.key {
            if s.get_entity(from).is_some_and(|e| {
                e.kind().is_some_and(organic)
                    && s.get_entity(id).is_some_and(|c| c.team() != e.team())
            }) {
                if let Some(a) = states().get_mut(&k) {
                    a.damage += amt;
                }
            }
        }
    }
    fn on_update(&mut self, s: &mut StableSim, _: u64, _: usize, id: usize) {
        let Some(k) = self.key else { return };
        if s.is_end() {
            forget(k);
            return;
        }
        let Some(p) = point(s, id) else { return };
        let t = s.tick();
        let work = states().remove(&k);
        let Some(mut a) = work else { return };
        a.settle(s, id, p);
        if let Some(m) = a.cast.take() {
            a.step(s, id, m)
        }
        let intent = a.pulse.take();
        if intent.is_some_and(|i| i <= t && i + 3 >= t)
            && a.cast.is_none()
            && a.body.until <= t
            && a.last != Some(t)
            && !hard(s, id)
            && !crate::hanzo::blocked(s, id, false)
            && a.res.pay(Pulse, t, unlocked(s, id))
        {
            a.cast = Some(Cast {
                act: Pulse,
                t,
                p,
                d: (if a.body.left { -1. } else { 1. }, 0.),
                end: p,
                done: false,
            });
            a.last = Some(t);
            line(s, id, "pulse");
            trace(
                s,
                id,
                format_args!(
                    "cast=Pulse points={} ready={}",
                    a.res.points, a.res.pulse_at
                ),
            );
        }
        a.draw(s, id);
        states().insert(k, a);
    }
}
#[derive(Clone, Copy)]
struct Duelist;
impl StablePlayerAi for Duelist {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(*self)
    }
    fn id(&self) -> String {
        "mlbb_fredrinn_trade".into()
    }
    fn priority(&self) -> i32 {
        125
    }
    fn matches(&self, x: &StableAiInit) -> bool {
        x.champion_name == "mlbb_fredrinn"
    }
    fn think(&mut self, ctx: &mut StableAiContext, base: Option<InputV1>) -> Option<InputV1> {
        let native = base.and_then(|b| InputKindV1::from_code(b.kind));
        if matches!(native, Some(InputKindV1::Return)) {
            return base;
        }
        let player = ctx.player_id();
        let mut choices = vec![];
        let mut retreat = None;
        let mut fallback = base;
        {
            let s = ctx.sim()?;
            let c = s.get_player(player)?.champion()?;
            let id = c.id();
            let team = c.team();
            let t = s.tick();
            let p = c.pos();
            let k = crate::entity_key_ro(&s, id);
            if !c.is_alive()
                || !c.is_targetable()
                || crate::hanzo::blocked(&s, id, false)
                || hard(&s, id)
            {
                return base;
            }
            let learned = unlocked(&s, id);
            let (points, energy, pulse, busy, active, reach, empowered, leaving) = {
                let st = states();
                let a = st.get(&k)?;
                (
                    a.res.live(t),
                    a.res.crystal,
                    a.res.permit(Pulse, t, learned),
                    a.body.until > t || a.cast.is_some(),
                    a.cast.is_some_and(|m| m.act == Pulse),
                    a.long > t,
                    a.long > t || a.lift > t,
                    a.exit_until > t,
                )
            };
            let hold = || Some(InputV1::move_to(p.0, p.1));
            if active {
                return hold();
            }
            let reject = matches!(native, Some(InputKindV1::Ult)) && points < 3;
            if reject {
                fallback = hold()
            }
            if busy || leaving {
                return fallback;
            }
            let ready = |slot| {
                c.cooldown(slot)
                    .is_some_and(|v| v.unlocked && v.remaining == 0 && v.charges > 0)
            };
            let thrust = ready(SkillSlotV1::Skill);
            let dash = ready(SkillSlotV1::Skill2);
            let ult = points >= 3 && ready(SkillSlotV1::Ult);
            let (hp, max) = c.hp();
            let low = hp * 100 <= max * 36;
            let walking = matches!(native, Some(InputKindV1::Move));
            if walking && (!low || !dash) {
                return base;
            }
            if !reject && !dash && !thrust && !pulse && !ult && !empowered {
                return base;
            }
            let mut list = targets(&s, id, p, 54000., true);
            list.retain(|&(v, _, _)| {
                s.get_entity(v)
                    .is_some_and(|e| e.kind().is_some_and(qualifies))
            });
            list.sort_by_key(|&(v, q, _)| {
                (
                    !s.get_entity(v).is_some_and(|e| e.is_champion()),
                    gap(p, q) as usize,
                )
            });
            let Some(&(v, q, r)) = list.first() else {
                return fallback;
            };
            let Some(victim) = s.get_entity(v) else {
                return fallback;
            };
            let d = dir(p, q).unwrap_or((1., 0.));
            let dist = gap(p, q);
            let shoot = |kind, d: Axis| {
                InputV1::action(
                    kind,
                    InputTargetV1::dir((d.0 * 100000.) as i64, (d.1 * 100000.) as i64),
                )
            };
            if walking {
                let step = base?;
                let goal = (step.x, step.y);
                if victim.is_champion() && dist < 46000. {
                    if let Some(away) = dir(p, goal) {
                        let end = legal(&s, p, away, 34000);
                        if gap(q, end) > dist + 12000. && safe(&s, team, p, end) {
                            retreat = Some((k, t));
                            choices.push(shoot(InputKindV1::Skill2, away));
                        }
                    }
                }
            } else {
                if reject && dist > 24000. + r && safe(&s, team, p, q) {
                    fallback = Some(InputV1::move_to(q.0, q.1));
                }
                let champ = victim.is_champion();
                let pack = list
                    .iter()
                    .filter(|&&(x, y, _)| {
                        gap(p, y) < 28000. && s.get_entity(x).is_some_and(|e| e.is_champion())
                    })
                    .count();
                let epic = matches!(victim.kind(), Some(EntityKindV1::Epic));
                let finish = ult
                    && dist <= 43300.
                    && ((champ
                        && (energy * 100 >= max * 12
                            || low
                            || points == 4
                            || pack > 1
                            || victim.hp().0 < 230))
                        || (epic && victim.hp().0 <= 290));
                if finish {
                    choices.push(shoot(InputKindV1::Ult, d))
                }
                if empowered
                    && ready(SkillSlotV1::Attack)
                    && dist <= r + if reach { 36000. } else { 24000. }
                {
                    choices.push(InputV1::action(
                        InputKindV1::Attack,
                        InputTargetV1::target(v),
                    ))
                }
                let cooling = |slot| c.cooldown(slot).is_some_and(|v| v.remaining > 65);
                if choices.is_empty()
                    && pulse
                    && dist <= 27000.
                    && !(ult && champ)
                    && ((cooling(SkillSlotV1::Skill) && cooling(SkillSlotV1::Skill2))
                        || low
                        || pack > 1
                        || (!champ && cooling(SkillSlotV1::Skill)))
                {
                    if let Some(a) = states().get_mut(&k) {
                        a.pulse = Some(t);
                    }
                    return hold();
                }
                let can_dash = dash
                    && dist <= 34800. + r
                    && (!low || !champ || victim.hp().0 < hp / 2)
                    && safe(&s, team, p, legal(&s, p, d, 34000));
                if can_dash && dist > 16500. {
                    choices.push(shoot(InputKindV1::Skill2, d))
                }
                if thrust && dist <= 39000. + r {
                    choices.push(shoot(InputKindV1::Skill, d))
                }
                if can_dash && dist <= 16500. {
                    choices.push(shoot(InputKindV1::Skill2, d))
                }
            }
        }
        let picked = choices.into_iter().find(|x| ctx.is_valid_input(x));
        if let (Some(_), Some((k, t))) = (picked, retreat) {
            if let Some(a) = states().get_mut(&k) {
                a.exit_until = t + 48;
            }
        }
        picked.or(fallback)
    }
}
pub(crate) fn register(m: &mut StableMod) {
    for (k, c) in [
        ("attack", Act::Basic),
        ("skill", Act::Thrust),
        ("skill2", Act::Dash),
        ("ult", Act::Wrath),
    ] {
        m.scoped()
            .add_native_effect(format!("mlbb_heroes:fredrinn_{k}"), c);
    }
    m.add_native_passive("mlbb_heroes:fredrinn_passive", Passive::default());
    m.add_player_input_ai(Duelist);
}
