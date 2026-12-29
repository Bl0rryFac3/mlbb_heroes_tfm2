#[derive(Default)]
struct Body {
    left: bool,
    prev: Option<Pos>,
    attack: usize,
    s2: usize,
    pose: Option<(&'static str, usize)>,
    hurt: usize,
    drawn: String,
}
impl Body {
    fn draw(&mut self, s: &mut StableSim, id: usize, shadow: bool) {
        let Some(e) = s.get_entity(id) else { return };
        let t = s.tick();
        let p = e.pos();
        let last = self.prev.replace(p).unwrap_or(p);
        let cd = e.cooldown(SkillSlotV1::Attack).map_or(0, |c| c.remaining);
        if self.pose.is_some_and(|(_, end)| t >= end) {
            self.pose = None;
        }
        if cd > self.attack && cd > 10 && self.pose.is_none() {
            self.pose = Some(("attack", t + 20));
        }
        self.attack = cd;
        let skill = e.cooldown(SkillSlotV1::Skill2).map_or(0, |c| c.remaining);
        if skill > self.s2 && skill > 12 && self.pose.is_none() {
            self.pose = Some(("skill2", t + 22));
        }
        self.s2 = skill;
        let moving = dist(last, p) > 80.;
        if moving && last.0.abs_diff(p.0) > 80 && self.pose.is_none() {
            self.left = p.0 < last.0;
        }
        let tag = if let Some((tag, _)) = self.pose {
            tag
        } else if shadow {
            "glide"
        } else if t < self.hurt {
            "hit"
        } else if moving {
            "run"
        } else {
            "idle"
        };
        let side = if self.left { 'l' } else { 'r' };
        if shadow && moving && show(s) && t % 9 == 0 {
            fx(s, id, p, &format!("wake{side}"));
        }
        let key = format!("far_body_{tag}{side}");
        if key == self.drawn && t % 60 != 0 {
            return;
        }
        if key == self.drawn
            && s.get_entity(id).is_some_and(|e| {
                (0..e.buff_count()).any(|i| e.buff_at(i).is_some_and(|b| b.name() == key))
            })
        {
            return;
        }
        if !self.drawn.is_empty() {
            s.entity_remove_buff(id, &self.drawn);
        }
        s.add_buff(id, &BuffV1::named(&key));
        self.drawn = key;
    }
}
#[derive(Default)]
struct State {
    body: Body,
    so: Souls,
    realm: Option<Realm>,
    stamp: Option<Stamp>,
    ready: usize,
    sync: usize,
    fan: Option<Fan>,
    last_fan: Option<usize>,
    shots: Vec<Echo>,
    last: Option<usize>,
    lock: usize,
}
static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Default::default);
fn states() -> std::sync::MutexGuard<'static, HashMap<EntityKey, State>> {
    STATES.lock().unwrap_or_else(|e| e.into_inner())
}
fn update(s: &mut StableSim, id: usize, a: &mut State) {
    let now = s.tick();
    if a.last == Some(now) {
        return;
    }
    a.last = Some(now);
    if a.sync > 0 && now >= a.sync {
        reconcile(s, id, a.ready);
        a.sync = 0;
    }
    if a.realm.as_mut().is_some_and(|r| !r.update(s, id)) {
        a.realm = None;
    }
    if let Some(st) = a.stamp.as_mut() {
        if !st.update(s, id, &mut a.so) {
            a.stamp.take().unwrap().finish(s, id, &mut a.so);
            if a.body.pose.is_none() {
                a.body.pose = Some(("pull", now + 12));
            }
        }
    }
    if a.fan.as_ref().is_some_and(|f| now >= f.at) {
        a.fan.take().unwrap().commit(s, id, &mut a.so, &mut a.shots);
    }
    a.shots.retain_mut(|x| x.update(s, id, &mut a.so));
    a.so.update(s, id, a.stamp.is_some());
    a.body.draw(s, id, a.stamp.is_some());
}
#[derive(Default)]
struct Passive {
    key: Option<EntityKey>,
    boost: i32,
    deadline: usize,
}
impl Drop for Passive {
    fn drop(&mut self) {
        if let Some(k) = self.key.take() {
            states().remove(&k);
            PACKET.lock().unwrap().remove(&k);
        }
    }
}
impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }
    fn on_spawn(&mut self, s: &mut StableSim, _: usize, id: usize) {
        let k = crate::entity_key(s, id);
        if let Some(prev) = self.key.replace(k) {
            states().remove(&prev);
        }
        let mut a = State {
            ready: self.deadline,
            ..Default::default()
        };
        a.body.left = s.get_entity(id).is_some_and(|c| c.team() != 0);
        a.body.draw(s, id, false);
        if self.boost > 0 {
            s.add_buff(
                id,
                &BuffV1 {
                    move_speed_mult: self.boost,
                    ..BuffV1::timed(RETURN, 180)
                },
            );
            self.boost = 0;
        }
        trace(
            s,
            id,
            format_args!(
                "spawn hp={:?}",
                s.get_entity(id).map(|e| (e.hp(), e.team(), e.level()))
            ),
        );
        states().insert(k, a);
    }
    fn on_attack(&mut self, s: &mut StableSim, _: usize, id: usize, v: usize, d: &mut usize) {
        let Some(e) = s.get_entity(v) else { return };
        let key = crate::entity_key_ro(s, id);
        let target = crate::entity_key_ro(s, v);
        let mut g = PACKET.lock().unwrap();
        if let Some(list) = g.get_mut(&key) {
            list.retain(|x| x.1 + 1 >= s.tick());
            if let Some(n) = list.iter().position(|x| x.0 == target) {
                let (_, _, receipt) = list.remove(n);
                receipt.store(
                    d.saturating_sub(e.shield()).saturating_add(1),
                    Ordering::Relaxed,
                );
            }
        }
    }
    fn on_damaged(&mut self, s: &mut StableSim, _: usize, id: usize, v: usize, d: usize) {
        if d > 0 {
            if s.get_entity(v).is_some_and(|e| e.is_champion()) {
                s.entity_remove_buff(id, RETURN);
            }
            if let Some(k) = self.key {
                if let Some(a) = states().get_mut(&k) {
                    a.body.hurt = s.tick() + 18;
                }
            }
        }
    }
    fn on_dead(&mut self, s: &mut StableSim, _: usize) {
        if let Some(k) = self.key.take() {
            PACKET.lock().unwrap().remove(&k);
            let state = states().remove(&k);
            if let Some(mut a) = state {
                if let Some(r) = &mut a.realm {
                    r.close(s);
                }
                self.boost = bonus(a.so.count);
                Souls::display(s, k.entity_id, a.so.count, 0);
                self.deadline = a.ready;
                for name in [&a.body.drawn[..], STACK, SHADE, RETURN] {
                    s.entity_remove_buff(k.entity_id, name);
                }
                trace(
                    s,
                    k.entity_id,
                    format_args!("death stacks={} boost={}", a.so.count, self.boost),
                );
            }
        }
    }
    fn on_update(&mut self, s: &mut StableSim, _: u64, _: usize, id: usize) {
        let Some(k) = self.key else { return };
        if s.is_end() {
            states().remove(&k);
            return;
        }
        if point(s, id).is_none() {
            return;
        }
        let work = states().remove(&k);
        if let Some(mut a) = work {
            update(s, id, &mut a);
            states().insert(k, a);
        }
    }
}
#[derive(Clone, Copy)]
enum Cast {
    Basic,
    Stampede,
    Fan,
    Realm,
}
fn aim(s: &StableSim, p: Pos, input: InputTargetV1) -> Option<Pos> {
    match InputTargetKindV1::from_code(input.kind)? {
        InputTargetKindV1::Target => point(s, input.target_id),
        InputTargetKindV1::Dir => Some((
            (p.0 as i64 + input.dir_x).max(0) as u64,
            (p.1 as i64 + input.dir_y).max(0) as u64,
        )),
        InputTargetKindV1::Pos => Some((input.x, input.y)),
        _ => None,
    }
}
impl StableEffectType for Cast {
    fn apply(&self, s: &mut StableSim, _: u64, id: usize, input: InputTargetV1) {
        let Some(c) = s.get_entity(id).filter(|e| e.is_alive()) else {
            return;
        };
        let (now, p, ap, l) = (
            s.tick(),
            c.pos(),
            c.stat().magic_power,
            c.level().saturating_sub(1),
        );
        let key = crate::entity_key_ro(s, id);
        let Some(mut a) = states().remove(&key) else {
            return;
        };
        s.entity_remove_buff(id, RETURN);
        let to = aim(s, p, input);
        if let Some(q) = to {
            if q.0 != p.0 {
                a.body.left = q.0 < p.0;
            }
        }
        match self {
            Self::Basic => {
                if !a.body.pose.is_some_and(|x| x.0 == "attack") {
                    a.body.pose = Some(("release", now + 12));
                }
                crate::audio::play_voice(s, id, "mlbb_faramis_voice_basic");
                trace(s, id, format_args!("basic l={} p={p:?} q={to:?}", l + 1));
            }
            Self::Stampede => {
                if let Some(st) = a.stamp.take() {
                    if now >= st.start + 12 {
                        st.finish(s, id, &mut a.so);
                        a.body.pose = Some(("pull", now + 12));
                        a.sync = now + 1;
                    } else {
                        a.stamp = Some(st);
                    }
                } else if now >= a.ready {
                    a.ready = now
                        + s.get_entity(id)
                            .and_then(|e| e.cooldown(SkillSlotV1::Skill))
                            .map_or(720, |c| c.cooltime.max(1));
                    a.stamp = Some(start_stamp(s, id, l, ap, p));
                    a.body.pose = Some(("skill", now + 12));
                    crate::audio::play_voice(s, id, "mlbb_faramis_voice_skill");
                } else {
                    a.sync = now + 1;
                }
                a.lock = now + 12;
            }
            Self::Fan => {
                if let Some(q) = to.filter(|_| a.last_fan.is_none_or(|t| now >= t + 22)) {
                    a.last_fan = Some(now);
                    let dir = angle(p, q);
                    a.fan = Some(Fan {
                        at: now + 2,
                        pos: p,
                        dir,
                        l,
                        ap,
                    });
                    a.lock = now + 12;
                    if !a.body.pose.is_some_and(|x| x.0 == "skill2") {
                        a.body.pose = Some(("fanend", now + 12));
                    }
                    fx(s, id, p, &format!("fan{}", bucket(p, q, 32)));
                    crate::audio::play_voice(s, id, "mlbb_faramis_voice_skill2");
                    trace(
                        s,
                        id,
                        format_args!("release l={} ap={ap} p={p:?} q={q:?}", l + 1),
                    );
                }
            }
            Self::Realm => {
                if a.realm.is_none() {
                    let mut r = Realm::new(now, l, ap);
                    r.update(s, id);
                    a.realm = Some(r);
                    a.body.pose = Some(("ult", now + 12));
                    a.lock = now + 12;
                    crate::audio::play_priority_voice(s, id, "mlbb_faramis_voice_ult");
                    trace(s, id, format_args!("realm l={} ap={ap} p={p:?}", l + 1));
                }
            }
        }
        states().insert(key, a);
    }
    fn expected_damage(&self, v: &StatV1) -> (usize, usize) {
        match self {
            Self::Fan => (0, direct(0, v.magic_power)),
            Self::Stampede => (0, shade_damage(0, v.magic_power)),
            _ => (0, 0),
        }
    }
    fn expected_shield(&self, v: &StatV1) -> usize {
        if matches!(self, Self::Realm) {
            amount(0, v.magic_power, v.hp)
        } else {
            0
        }
    }
}
