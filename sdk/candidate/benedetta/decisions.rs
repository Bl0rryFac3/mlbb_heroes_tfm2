impl StableEffectType for Action {
    fn apply(&self, s: &mut StableSim, _: u64, id: usize, input: InputTargetV1) {
        let Some(c) = s.get_entity(id).filter(|e| e.is_alive()) else {
            return;
        };
        let (p, team, t) = (c.pos(), c.team(), s.tick());
        let key = crate::entity_key_ro(s, id);
        let d = aim(s, p, input).unwrap_or((if team == 0 { 1. } else { -1. }, 0.));
        let work = states().remove(&key);
        let Some(mut a) = work else { return };
        // At higher attack speeds the host can commit the next spell on tick
        // eight. Let it cancel only the trailing pose after the final swept step. The same rule applies to the native
        // post-banish action, which arrives while the landing pose is still visible.
        if a.motion
            .as_ref()
            .is_some_and(|x| recovered(x.action, t, x.start))
        {
            trace(s, id, format_args!("chain_into={self:?}"));
            a.motion = None;
        }
        if a.last_commit == Some(t) || a.motion.is_some() {
            trace(s, id, format_args!("busy_skip={self:?}"));
            states().insert(key, a);
            return;
        }
        a.last_commit = Some(t);
        a.body.left = d.0 < 0.;
        trace(
            s,
            id,
            format_args!(
                "cast={self:?} p={p:?} aim={d:?} intent={} level={} team={team}",
                a.meter.n,
                c.level()
            ),
        );
        match self {
            Action::Basic => {
                let v = input.target_id;
                if let Some(e) = s
                    .get_entity(v)
                    .filter(|e| e.team() != team && e.is_targetable() && e.is_alive())
                {
                    let organic = e.kind().is_some_and(organic);
                    let (reach, q) = (e.radius(), e.pos());
                    if organic && a.meter.n == 100 && !crate::hanzo::blocked(s, id, true) {
                        a.meter.hold = true
                    }
                    if !organic || a.retreat_until > t || !begin_slash(s, id, &mut a, p, d, false) {
                        if gap(p, q) <= 30500. + reach as f64 {
                            deal(s, id, &mut a, v, Hit::Basic, (t, 0), None);
                            line(s, id, "basic");
                            fx(s, id, ray(p, d, 14000.), &format!("edge{}", bearing(d)));
                            sound(s, id, "mlbb_gusion_sfx_attack", 0);
                            if a.body.attack_end <= t {
                                a.body.attack_end = t + 13;
                            }
                        }
                    }
                }
            }
            Action::Fan => {
                let back = legal(s, p, (-d.0, -d.1), 7000);
                let to = if safe(s, team, p, back) { back } else { p };

                a.motion = Some(Motion::new(*self, t, p, d, to));
                line(s, id, "skill");
                fx(s, id, p, if d.0 < 0. { "shadowl" } else { "shadowr" });
            }
            Action::Guard => {
                if !hard(s, id) && !suppressed(s, id) {
                    let mut m = Motion::new(*self, t, p, d, p);
                    m.guard.hp = c.hp().0;
                    // ABI 13 rounds ordinary damage up to one. A timed native
                    // shield absorbs those residual points without touching HP.
                    s.add_buff(
                        id,
                        &BuffV1 {
                            cc_immune: true,
                            damaged_reduce: 100,
                            ..BuffV1::timed(GUARD_NAME, GUARD)
                        },
                    );
                    s.entity_add_shield(id, 96, GUARD);
                    m.guard.shield = s.get_entity(id).map_or(0, |e| e.shield());
                    a.motion = Some(m);
                    line(s, id, "skill2");
                    fx(s, id, p, "brace");
                }
            }
            Action::Ult => a.motion = Some(Motion::new(*self, t, p, d, p)),
            _ => {}
        }
        if a.motion.is_some() {
            a.body.attack_end = 0;
        }
        a.body.draw(s, id, a.motion.as_ref(), &a.meter);
        states().insert(key, a);
    }
    fn expected_damage(&self, v: &StatV1) -> (usize, usize) {
        let a = v.attack;
        (
            match self {
                Self::Basic => a,
                Self::Slash => a * 155 / 100,
                Self::Fan => 140 + a * 140 / 100,
                Self::Guard => 80 + a * 7 / 10,
                Self::Ult => 90 + a.saturating_sub(90) + a * 40 / 100,
            },
            0,
        )
    }
    fn may_adjust_range(&self) -> bool {
        matches!(self, Self::Basic)
    }
    fn range_adjust(&self, e: &StableEntityView, v: &StableEntityView) -> u64 {
        if matches!(self, Self::Basic) && v.kind().is_some_and(organic) && e.has_buff("be_meter_6")
        {
            8000
        } else {
            0
        }
    }
}
#[derive(Clone, Copy)]
struct Duelist;
impl StablePlayerAi for Duelist {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(*self)
    }
    fn id(&self) -> String {
        "mlbb_benedetta_trade".into()
    }
    fn priority(&self) -> i32 {
        125
    }
    fn matches(&self, x: &StableAiInit) -> bool {
        x.champion_name == "mlbb_benedetta"
    }
    fn think(&mut self, ctx: &mut StableAiContext, base: Option<InputV1>) -> Option<InputV1> {
        let native = base.and_then(|b| InputKindV1::from_code(b.kind));
        if matches!(native, Some(InputKindV1::Return)) {
            return base;
        }
        let player = ctx.player_id();
        let mut choices = vec![];
        {
            let s = ctx.sim()?;
            let c = s.get_player(player)?.champion()?;
            let id = c.id();
            let team = c.team();
            let t = s.tick();
            let p = c.pos();
            let key = crate::entity_key_ro(&s, id);
            if !c.is_alive() || !c.is_targetable() || crate::hanzo::blocked(&s, id, false) {
                return base;
            }
            let (charged, under_attack, leaving, busy) = {
                let map = states();
                let a = map.get(&key)?;
                (
                    a.meter.n == 100 && a.meter.spent <= t,
                    a.last_damage != 0 && t < a.last_damage + 39,
                    t < a.retreat_until,
                    a.motion.is_some(),
                )
            };
            if busy || leaving {
                return base;
            }
            let ready = |slot| {
                c.cooldown(slot)
                    .is_some_and(|v| v.unlocked && v.remaining == 0 && v.charges > 0)
            };
            let walking = matches!(native, Some(InputKindV1::Move));
            let (hp, max) = c.hp();
            if walking && hp * 100 > max * 38 && !charged && !under_attack {
                return base;
            }
            let threat = (0..s.champion_count())
                .filter_map(|i| {
                    let v = s.get_entity(s.champion_id_at(i))?;
                    (v.team() != team
                        && v.is_alive()
                        && v.is_targetable()
                        && s.is_visible(team, v.id())
                        && domain::allow(&s, id, v.id(), "bene_ai"))
                    .then(|| (v.id(), v.pos(), gap(p, v.pos())))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2));
            let Some((v, q, r)) = threat else { return base };
            let Some(d) = dir(p, q) else { return base };
            if walking {
                let step = base?;
                let goal = (step.x, step.y);
                if charged && retreat(hp, max, p, goal, q) && !crate::hanzo::blocked(&s, id, true) {
                    if let Some(away) = dir(p, goal) {
                        let dest = legal(&s, p, away, 32000);
                        if retreat(hp, max, p, dest, q) && safe(&s, team, p, dest) {
                            if let Some(a) = states().get_mut(&key) {
                                a.exit = Some((t, goal));
                            }
                        }
                    }
                }
                return base;
            }
            if r > 55000. {
                return base;
            }
            let shoot = |kind| {
                InputV1::action(
                    kind,
                    InputTargetV1::dir((d.0 * 100000.) as i64, (d.1 * 100000.) as i64),
                )
            };
            let preempt = ready(SkillSlotV1::Skill2)
                && r < 37000.
                && (under_attack
                    || (0..s.projectile_count())
                        .filter_map(|i| s.projectile_at(i))
                        .any(|x| !x.is_end && x.team != team && gap(p, (x.x, x.y)) < 22000.));
            let urgent = hp * 100 < max * 40;
            if preempt && (!charged || urgent) {
                choices.push(shoot(InputKindV1::Skill2));
            }
            let mobile = !crate::hanzo::blocked(&s, id, true);
            if charged
                && mobile
                && r <= 32000.
                && ready(SkillSlotV1::Attack)
                && safe(&s, team, p, ray(p, d, 32000.))
            {
                choices.push(InputV1::action(
                    InputKindV1::Attack,
                    InputTargetV1::target(v),
                ));
            }
            if mobile
                && !urgent
                && ready(SkillSlotV1::Ult)
                && r < 48500.
                && safe(&s, team, p, ray(p, d, 50000.))
            {
                choices.push(shoot(InputKindV1::Ult));
            }
            if mobile
                && ready(SkillSlotV1::Skill)
                && r <= 31000.
                && safe(&s, team, p, ray(p, d, 29000.))
            {
                choices.push(shoot(InputKindV1::Skill));
            }
            if preempt {
                choices.push(shoot(InputKindV1::Skill2));
            }
        }
        choices.into_iter().find(|x| ctx.is_valid_input(x)).or(base)
    }
}
pub(crate) fn register(m: &mut StableMod) {
    for (k, c) in [
        ("attack", Action::Basic),
        ("skill", Action::Fan),
        ("skill2", Action::Guard),
        ("ult", Action::Ult),
    ] {
        m.scoped()
            .add_native_effect(format!("mlbb_heroes:benedetta_{k}"), c);
    }
    m.add_native_passive("mlbb_heroes:benedetta_passive", Passive::default());
    m.add_player_input_ai(Duelist);
}

fn recovered(action: Action, now: usize, start: usize) -> bool {
    let n = now.saturating_sub(start);
    match action {
        Action::Slash => can_chain(now, start),
        Action::Fan => n >= 19,
        Action::Guard => n >= GUARD,
        Action::Ult => n >= 23,
        _ => false,
    }
}
#[test]
fn benedetta_cancel_recovery_keeps_hits() {
    for (a, last) in [
        (Action::Guard, 48),
        (Action::Fan, 19),
        (Action::Slash, 8),
        (Action::Ult, 23),
    ] {
        assert!(!recovered(a, 99 + last, 100));
        assert!(recovered(a, 100 + last, 100));
    }
    assert!(recovered(Action::Ult, 8341, 8317));
}
