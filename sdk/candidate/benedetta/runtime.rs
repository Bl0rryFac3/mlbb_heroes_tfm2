#[derive(Default)]
struct Body {
    prev: Option<Pos>,
    left: bool,
    moving: bool,
    attack_cd: usize,
    attack_end: usize,
    hurt_end: usize,
    shown: String,
    meter: usize,
}
impl Body {
    fn draw(&mut self, s: &mut StableSim, id: usize, m: Option<&Motion>, intent: &Intent) {
        let Some(e) = s.get_entity(id) else { return };
        let p = e.pos();
        let t = s.tick();
        let cd = e.cooldown(SkillSlotV1::Attack).map_or(0, |c| c.remaining);
        if cd > self.attack_cd && cd > 9 && m.is_none() {
            self.attack_end = t + 20
        }
        self.attack_cd = cd;
        if let Some(old) = self.prev {
            self.moving = gap(old, p) > 90.;
            if m.is_none() && self.moving && old.0.abs_diff(p.0) > 100 && t >= self.attack_end {
                self.left = p.0 < old.0
            }
        }
        self.prev = Some(p);
        let tag = if let Some(m) = m {
            self.left = m.d.0 < 0.;
            let elapsed = t.saturating_sub(m.start);
            match m.action {
                Action::Slash => "slash",
                Action::Guard if elapsed < 8 => "brace",
                Action::Guard if elapsed < GUARD => "guard",
                Action::Guard => "stab",
                Action::Fan if elapsed < 12 => "back",
                Action::Fan => "return",
                Action::Ult if elapsed < 11 => "prep",
                Action::Ult if elapsed < 23 => "dash",
                Action::Ult => "land",
                _ => "attack",
            }
        } else if t < self.attack_end {
            "attack"
        } else if t < self.hurt_end {
            "hit"
        } else if self.moving && intent.hold && intent.n >= 50 {
            "moving"
        } else if self.moving {
            "run"
        } else if intent.hold && intent.n >= 90 {
            "hold"
        } else {
            "idle"
        };
        let side = if self.left { 'l' } else { 'r' };
        if self
            .shown
            .strip_prefix("be_body_")
            .and_then(|x| x.strip_suffix(side))
            != Some(tag)
        {
            if !self.shown.is_empty() {
                s.entity_remove_buff(id, &self.shown);
            }
            self.shown = format!("be_body_{tag}{side}");
            s.add_buff(id, &BuffV1::named(&self.shown));
        }
        let index = intent.meter();
        if self.meter != index {
            if self.meter != 0 {
                s.entity_remove_buff(id, &format!("be_meter_{}", self.meter));
            }
            if index != 0 {
                s.add_buff(id, &BuffV1::named(&format!("be_meter_{index}")));
            }
            self.meter = index;
        }
    }
}
fn flash(s: &mut StableSim, id: usize, a: &mut State) {
    if a.meter.n == 100 && !a.ready_glow {
        if let Some(p) = point(s, id) {
            fx(s, id, p, "ready");
        }
        sound(s, id, "mlbb_alice_gleam", 1);
        trace(s, id, format_args!("ready"));
    }
    a.ready_glow = a.meter.n == 100;
}
fn begin_slash(s: &mut StableSim, id: usize, a: &mut State, p: Pos, d: Axis, escape: bool) -> bool {
    let Some(e) = s.get_entity(id) else {
        return false;
    };
    let q = legal(s, p, d, 32000);
    if gap(q, p) < 4000.
        || !safe(s, e.team(), p, q)
        || crate::hanzo::blocked(s, id, true)
        || !a.meter.release(s.tick())
    {
        return false;
    }
    let mut m = Motion::new(Action::Slash, s.tick(), p, d, q);
    m.escape = escape;
    a.motion = Some(m);
    a.ready_glow = false;
    a.body.attack_end = 0;
    line(s, id, "basic");
    fx(s, id, p, &format!("trail{}", bearing(d)));
    sound(s, id, "mlbb_gusion_sfx_s1_recast", 3);
    trace(
        s,
        id,
        format_args!("cast=Slash escape={escape} from={p:?} to={q:?}"),
    );
    true
}
fn hard(s: &StableSim, id: usize) -> bool {
    s.get_entity(id).is_some_and(|e| {
        (0..e.cc_count())
            .filter_map(|i| e.cc_at(i))
            .any(|cc| cc.kind != CcKindV1::Animation.code() && cc.tick > 0)
    })
}
fn suppressed(s: &StableSim, id: usize) -> bool {
    s.get_entity(id).is_some_and(|e| {
        (0..e.buff_count())
            .filter_map(|i| e.buff_at(i))
            .any(|b| b.name() == LOCK)
    })
}
fn guard_tick(s: &mut StableSim, id: usize, a: &mut State, m: &mut Motion, n: usize, p: Pos) {
    if n < GUARD {
        let Some(c) = s.get_entity(id) else { return };
        let shield = c.shield();
        let hp = c.hp().0;
        let control = hard(s, id) && !suppressed(s, id);
        let lost = hp < m.guard.hp || (shield < m.guard.shield && m.guard.shield - shield <= 8);
        m.guard.observe(s.tick(), lost, control);
        m.guard.shield = shield;
        m.guard.hp = hp;
        if control {
            // ABI 13 clears the host animation lock together with the stun.
            // Restore only the unspent guard ticks so an accepted follow-up
            // cannot disappear two ticks before the counter resolves.
            s.entity_clear_cc(id);
            let remaining = GUARD - n;
            let mut pose = CcV1::of_kind(CcKindV1::Animation, remaining as u64);
            pose.set_name("skill2");
            s.apply_cc(id, &pose);
            trace(s, id, format_args!("parry_pose={remaining}"));
        }
        if m.guard.blocked {
            a.meter.parry(s.tick());
        }
        if (m.guard.blocked || m.guard.control) && m.seen.is_empty() {
            fx(s, id, p, "block");
            sound(s, id, "mlbb_gusion_sfx_s2_recall", 4);
            m.seen.push(id);
        }
        return;
    }
    if n != GUARD {
        return;
    }
    let end = legal(s, p, m.d, 29000);
    fx(s, id, p, &format!("stab{}", bearing(m.d)));
    sound(s, id, "mlbb_gusion_sfx_s1_throw", 5);
    let mut hits = 0;
    for (v, q, r) in targets(s, id, p, 51000., false) {
        if along(p, end, q) > WIDTH + r {
            continue;
        }
        deal(s, id, a, v, Hit::Counter, (s.tick(), 4), None);
        if m.guard.control && !immune(s, v) {
            s.checked_apply_cc(id, v, &CcV1::stun(60));
        }
        hits += 1;
    }
    trace(
        s,
        id,
        format_args!(
            "counter blocked={} cc={} hits={hits}",
            m.guard.blocked, m.guard.control
        ),
    );
}
fn advance(s: &mut StableSim, id: usize, a: &mut State, m: &mut Motion) -> bool {
    let t = s.tick();
    let Some(p) = point(s, id) else { return false };
    let n = t.saturating_sub(m.start);
    if (m.action == Action::Guard && suppressed(s, id))
        || (m.action != Action::Guard
            && !(m.action == Action::Ult && (11..=22).contains(&n))
            && crate::hanzo::blocked(s, id, true))
        || (m.action == Action::Guard && n >= GUARD && hard(s, id))
    {
        if m.action == Action::Guard {
            s.entity_remove_buff(id, GUARD_NAME);
        }
        trace(
            s,
            id,
            format_args!("interrupted={:?} elapsed={n}", m.action),
        );
        return false;
    }
    if n == 0 {
        return true;
    }
    match m.action {
        Action::Slash => {
            if n <= TRAVEL {
                let q = push(s, id, m.from, m.to, n, TRAVEL);
                sweep(s, id, a, m, q);
                trace(
                    s,
                    id,
                    format_args!(
                        "slash_step={n} at={q:?} actual={:?} exit={}",
                        point(s, id),
                        m.escape
                    ),
                );
            }
            n < 14
        }
        Action::Fan => {
            if n <= 5 {
                m.prev = push(s, id, m.from, m.to, n, 5);
            }
            if n == 9 {
                let g = crate::granger::ground(s);
                fx(s, id, m.from, &format!("fan{}", bearing(m.d)));
                sound(s, id, "mlbb_gusion_sfx_s2_throw", 6);
                for (v, q, r) in targets(s, id, m.from, 41000., false) {
                    if in_fan(m.from, m.d, q, r) && clear(&g, m.from, q) {
                        deal(s, id, a, v, Hit::Fan, (t, 1), None);
                        m.shadow.push(v);
                        slow(s, id, v, "be_fan_slow", 35, 30);
                    }
                }
            }
            if n == 12 {
                m.from = p;
                m.prev = p;
                m.to = legal(s, p, m.d, 36000);
                if s.get_entity(id)
                    .is_some_and(|e| !safe(s, e.team(), p, m.to))
                {
                    m.to = p
                }
                fx(s, id, p, &format!("return{}", bearing(m.d)));
            }
            if (12..=19).contains(&n) {
                let q = push(s, id, m.from, m.to, n - 11, 8);
                sweep(s, id, a, m, q);
            }
            n < 24
        }
        Action::Guard => {
            guard_tick(s, id, a, m, n, p);
            n < 60
        }
        Action::Ult => {
            // On 0.8 the banish flag is visible starting the next host tick.
            if n == 10 {
                m.from = p;
                m.to = legal(s, p, m.d, 50000);
                if gap(p, m.to) < 4000.
                    || s.get_entity(id).is_none_or(|e| !safe(s, e.team(), p, m.to))
                {
                    return false;
                }
                let stealth = s.checked_entity_banish(id, id, 12, "", "");
                if !stealth {
                    s.entity_set_invisible(id, 12);
                }
                trace(s, id, format_args!("banish={stealth}"));
            }
            if n == 11 {
                line(s, id, "ult");
                sound(s, id, "mlbb_gusion_sfx_ult", 7);
                fx(s, id, p, &format!("dash{}", bearing(m.d)));
                trace(
                    s,
                    id,
                    format_args!("alecto_release from={p:?} to={:?}", m.to),
                );
            }
            if (11..=22).contains(&n) {
                let q = push(s, id, m.from, m.to, n - 10, 12);
                if let Some(e) = s.get_entity(id) {
                    trace(
                        s,
                        id,
                        format_args!(
                            "dash_step={} pos={:?} goal={q:?} targetable={}",
                            n - 10,
                            e.pos(),
                            e.is_targetable()
                        ),
                    );
                }
                if n == 22 && gap(q, m.from) > 3000. {
                    if let Some(e) = s.get_entity(id) {
                        a.field = Some(Field {
                            struck: Vec::new(),
                            start: t + 13,
                            from: m.from,
                            to: q,
                            ad: e.stat().attack,
                            level: e.level(),
                        });
                        trace(
                            s,
                            id,
                            format_args!("field_at={q:?} targetable={}", e.is_targetable()),
                        );
                    }
                }
            }
            if n == 23 {
                trace(
                    s,
                    id,
                    format_args!(
                        "land_targetable={}",
                        s.get_entity(id).is_some_and(|e| e.is_targetable())
                    ),
                );
            }
            n < 28
        }
        _ => false,
    }
}
fn field(s: &mut StableSim, id: usize, a: &mut State) {
    let Some(f) = a.field.as_ref() else { return };
    if s.tick() < f.start {
        return;
    }
    let n = s.tick() - f.start;
    let (p, q, ad, level) = (f.from, f.to, f.ad, f.level);
    let d = dir(p, q).unwrap_or((1., 0.));
    let center = ray(p, d, gap(p, q) / 2.);
    let tag = if gap(p, q) < 37500. { "short" } else { "long" };
    if n >= LENGTH {
        fx(s, id, center, &format!("fade{tag}{}", bearing(d)));
        a.field = None;
        return;
    }
    if !pulse(n) {
        return;
    }
    if n == 0 {
        fx(s, id, center, &format!("field{tag}{}", bearing(d)));
    }
    let at = ray(
        p,
        d,
        gap(p, q) * ([0.35, 0.7, 0.5, 0.85, 0.15][(n / STRIDE) % 5]),
    );
    fx(s, id, at, "cut");
    if n % 45 == 0 {
        sound(s, id, "mlbb_gusion_sfx_attack", 8);
    }
    let mut k = 0;
    for (v, r, b) in targets(s, id, center, 63000., false) {
        if along(p, q, r) > 13000. + b {
            continue;
        }
        slow(s, id, v, "be_field_slow", 30, 15);
        deal(s, id, a, v, Hit::Field, (s.tick(), 5), Some((level, ad)));
        k += 1;
    }
    trace(
        s,
        id,
        format_args!("pulse={} targets={k} center={center:?}", n / STRIDE + 1),
    );
}
impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }
    fn on_spawn(&mut self, s: &mut StableSim, _: usize, id: usize) {
        let key = crate::entity_key(s, id);
        if let Some(old) = self.key.replace(key) {
            forget(old);
        }
        let mut a = State::default();
        a.body.left = s.get_entity(id).is_some_and(|e| e.team() != 0);
        a.body.draw(s, id, None, &a.meter);
        trace(s, id, format_args!("spawn left={}", a.body.left));
        states().insert(key, a);
    }
    fn on_dead(&mut self, s: &mut StableSim, _: usize) {
        if let Some(k) = self.key.take() {
            let a = states().remove(&k);
            OUT.lock().unwrap().remove(&k);
            if let Some(a) = a {
                s.entity_remove_buff(k.entity_id, &a.body.shown);
                if a.body.meter > 0 {
                    s.entity_remove_buff(k.entity_id, &format!("be_meter_{}", a.body.meter));
                }
                s.entity_remove_buff(k.entity_id, GUARD_NAME);
                trace(
                    s,
                    k.entity_id,
                    format_args!("death stop_field={}", a.field.is_some()),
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
    fn on_damaged(&mut self, s: &mut StableSim, _: usize, _: usize, _: usize, amt: usize) {
        if let Some(k) = self.key {
            if let Some(a) = states().get_mut(&k) {
                let t = s.tick();
                if let Some(m) = a
                    .motion
                    .as_mut()
                    .filter(|m| m.action == Action::Guard && m.guard.active(t))
                {
                    m.guard.observe(t, amt > 0, false);
                } else if amt > 0 {
                    a.last_damage = t;
                    a.body.hurt_end = t + 10;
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
        let work = states().remove(&k);
        let Some(mut a) = work else { return };
        let t = s.tick();
        a.receipts(s, id);
        if let Some(mut m) = a.motion.take() {
            if advance(s, id, &mut a, &mut m) {
                a.motion = Some(m);
            }
        } else {
            let walking = a.body.prev.is_some_and(|q| gap(q, p) > 90.);
            let hold = walking && t >= a.body.attack_end;
            a.meter.step(t, hold, crate::hanzo::blocked(s, id, true));
            if let Some((time, goal)) = a.exit.take() {
                if t.saturating_sub(time) <= 2 && a.meter.n == 100 && t >= a.body.attack_end {
                    if let Some(d) = dir(p, goal) {
                        if begin_slash(s, id, &mut a, p, d, true) {
                            a.retreat_until = t + 42;
                        }
                    }
                }
            }
        }
        field(s, id, &mut a);
        flash(s, id, &mut a);
        a.body.draw(s, id, a.motion.as_ref(), &a.meter);
        states().insert(k, a);
    }
}
