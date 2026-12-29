#[derive(Clone, Copy)]
struct Sheriff;
impl StablePlayerAi for Sheriff {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(*self)
    }
    fn id(&self) -> String {
        "mlbb_clint_trade".into()
    }
    fn priority(&self) -> i32 {
        125
    }
    fn matches(&self, x: &StableAiInit) -> bool {
        x.champion_name == "mlbb_clint"
    }
    fn think(&mut self, ctx: &mut StableAiContext, base: Option<InputV1>) -> Option<InputV1> {
        let native = base.and_then(|b| InputKindV1::from_code(b.kind));
        if matches!(native, Some(InputKindV1::Return)) {
            return base;
        }
        let walking = matches!(native, Some(InputKindV1::Move));
        let player = ctx.player_id();
        let mut intents = vec![];
        // None preserves the stock order on ABI 13. Explicitly handle a premature skill below.
        let fallback = if matches!(
            native,
            Some(InputKindV1::Skill | InputKindV1::Skill2 | InputKindV1::Ult)
        ) {
            None
        } else {
            base
        };
        {
            let s = ctx.sim()?;
            let c = s.get_player(player)?.champion()?;
            let id = c.id();
            let p = c.pos();
            let t = s.tick();
            if !c.is_alive() || held(&s, id) || crate::granger::blocked(&s, id, false) {
                return base;
            }
            let key = crate::entity_key_ro(&s, id);
            let (primed, next, busy) = {
                let a = states();
                let st = a.get(&key)?;
                (
                    st.chamber.live(t),
                    st.next_r,
                    st.cast.is_some_and(|m| {
                        t < m.t
                            + if matches!(m.act, Basic | Rifle) {
                                9
                            } else {
                                m.act.timing().1
                            }
                    }),
                )
            };
            let early = matches!(native, Some(InputKindV1::Ult)) && t < next;
            if busy && !early {
                return fallback;
            }
            let ready = |k| {
                c.cooldown(k)
                    .is_some_and(|v| v.unlocked && v.charges > 0 && v.remaining == 0)
            };
            let net_ok = ready(SkillSlotV1::Skill2) && !crate::granger::blocked(&s, id, true);
            let (hp, mx) = c.hp();
            let low = hp * 100 <= mx * 38;
            if walking && (!low || !net_ok) {
                return base;
            }
            let basic = ready(SkillSlotV1::Attack);
            let mag = c.cooldown(SkillSlotV1::Ult).unwrap_or_default();
            let grenade_ok = available(mag.unlocked, mag.charges, t, next);
            let q_ok = ready(SkillSlotV1::Skill);
            if !early && !primed && !q_ok && !grenade_ok && !net_ok {
                return fallback;
            }
            let mut units = targets(&s, id, p, 102000., true);
            let ishero = |v| s.get_entity(v).is_some_and(|e| e.is_champion());
            let focus = base
                .filter(|b| b.target.kind == InputTargetKindV1::Target.code())
                .map(|b| b.target.target_id);
            let at = |kind, d: Axis| {
                InputV1::action(
                    kind,
                    InputTargetV1::dir((d.0 * 100000.) as i64, (d.1 * 100000.) as i64),
                )
            };
            units.sort_by_key(|&(v, q, _)| (!ishero(v), focus != Some(v), gap(p, q) as usize, v));
            let Some(&(v, q, _)) = units.first() else {
                return fallback;
            };
            let threat = units
                .iter()
                .filter(|a| ishero(a.0))
                .min_by_key(|a| gap(p, a.1) as usize);
            let mut defensive = false;
            if let Some(&(_, pos, _)) =
                threat.filter(|a| net_ok && gap(p, a.1) <= if low { 49500. } else { 31500. })
            {
                let axis = dir(p, pos).unwrap_or((1., 0.));
                let end = legal(&s, p, (-axis.0, -axis.1), 19000);
                let helps =
                    !walking || base.is_some_and(|m| gap(end, (m.x, m.y)) < gap(p, (m.x, m.y)));
                if helps
                    && escape(p, end, pos)
                    && safe(&s, c.team(), p, end)
                    && units
                        .iter()
                        .filter(|a| ishero(a.0))
                        .all(|a| gap(end, a.1) >= gap(p, pos).min(26000.))
                {
                    intents.push(at(InputKindV1::Skill2, axis));
                    defensive = true;
                }
            }
            if !walking {
                let has_shot = units.iter().any(|&(_, pos, r)| gap(p, pos) <= LINE + r);
                if primed && basic {
                    // A champion shot beats a farm shot. Among equal options prefer extra line contacts.
                    let mut ranked = units
                        .iter()
                        .filter(|&&(_, pos, r)| gap(p, pos) <= LINE + r)
                        .map(|&(id, q, _)| {
                            let d = dir(p, q).unwrap_or((1., 0.));
                            let end = ray(p, d, LINE);
                            let count = units
                                .iter()
                                .filter(|a| intersection(p, end, a.1, a.2 + 3000.).is_some())
                                .count();
                            (
                                (
                                    !ishero(id),
                                    usize::MAX - count,
                                    focus != Some(id),
                                    gap(p, q) as usize,
                                    id,
                                ),
                                id,
                            )
                        })
                        .collect::<Vec<_>>();
                    ranked.sort_unstable();
                    for (_, id) in ranked {
                        intents.push(InputV1::action(
                            InputKindV1::Attack,
                            InputTargetV1::target(id),
                        ))
                    }
                }
                let avoid_overwrite = primed && has_shot;
                if !avoid_overwrite && !defensive {
                    let d = dir(p, q).unwrap_or((1., 0.));
                    let dist = gap(p, q);
                    let champion = ishero(v);
                    let camp = s.get_entity(v).is_some_and(|e| {
                        matches!(e.kind(), Some(EntityKindV1::Jungle | EntityKindV1::Epic))
                    });
                    let lethal = champion
                        && s.get_entity(v).is_some_and(|e| {
                            e.hp().0 <= net(c.stat().attack, c.stat().magic_power)
                        });
                    if net_ok
                        && lethal
                        && dist <= 51000.
                        && safe(&s, c.team(), p, legal(&s, p, (-d.0, -d.1), 19000))
                    {
                        intents.push(at(InputKindV1::Skill2, d))
                    }
                    let throw =
                        grenade_ok && dist <= 92000. && (champion || (camp && mag.charges == 3));
                    if throw && champion && (mag.charges == 3 || !q_ok || dist > 70000.) {
                        intents.push(at(InputKindV1::Ult, d))
                    }
                    if q_ok {
                        if let Some(&(_, target, _)) =
                            units.iter().find(|a| gap(p, a.1) <= 70000. + a.2)
                        {
                            intents.push(at(InputKindV1::Skill, dir(p, target).unwrap_or(d)))
                        }
                    }
                    if throw {
                        intents.push(at(InputKindV1::Ult, d))
                    }
                }
                if early
                    || matches!(native, Some(InputKindV1::Skill2))
                    || (primed && matches!(native, Some(InputKindV1::Skill | InputKindV1::Ult)))
                {
                    // Prefer any legal shot. If the engine suggests an early repeat
                    // during recovery, kite only away from the nearest enemy.
                    if basic {
                        for &(id, pos, r) in &units {
                            if gap(p, pos) <= NORMAL as f64 + r {
                                intents.push(InputV1::action(
                                    InputKindV1::Attack,
                                    InputTargetV1::target(id),
                                ));
                            }
                        }
                    }
                    if intents.is_empty() || early {
                        let pos = threat.map_or(q, |a| a.1);
                        if let Some(away) = dir(pos, p) {
                            let dest = legal(&s, p, away, 5000);
                            if gap(dest, p) >= 1500.
                                && safe(&s, c.team(), p, dest)
                                && units
                                    .iter()
                                    .filter(|a| ishero(a.0))
                                    .all(|a| gap(dest, a.1) >= gap(p, a.1).min(32000.))
                            {
                                intents.push(InputV1::move_to(dest.0, dest.1))
                            }
                        }
                    }
                }
            }
        }
        intents
            .into_iter()
            .find(|x| ctx.is_valid_input(x))
            .or(fallback)
    }
}
