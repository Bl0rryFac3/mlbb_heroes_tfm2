//! Equivalent targeted payloads in the sandbox. Keep authored collision,
//! aim, radius, cast timing and repeats. Check the actual recipient at contact.
use mod_api_stable::*;
#[derive(Clone, Copy)]
enum Routed {
    Heal(usize, usize),
    Control(CcKindV1, usize),
    Pull(usize, usize),
    Stat(&'static str, usize, i32, i32, i32),
}
impl StableEffectType for Routed {
    fn apply(&self, s: &mut StableSim<'_>, _: u64, c: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            crate::wlog(format!("YIN invalid target kind={}", input.kind));
            return;
        }
        let id = input.target_id;
        if !crate::domain::allow(s, c, id, "payload") {
            return;
        }
        let Some(e) = s.get_entity(id) else { return };
        if !e.is_alive() {
            return;
        }
        match *self {
            Self::Heal(_, _) => {
                let Some(owner) = s.get_entity(c) else { return };
                if owner.team() == e.team() {
                    s.heal(c, id, self.expected_heal(&owner.stat()));
                }
            }
            Self::Control(kind, ticks) => {
                let mut cc = CcV1::of_kind(kind, ticks as u64);
                if kind == CcKindV1::Taunt {
                    cc.target = c;
                }
                s.apply_cc(id, &cc)
            }
            Self::Pull(speed, n) => {
                s.entity_pull(c, id, speed, n);
            }
            Self::Stat(..) => {
                if let Some(b) = self.expected_buff(&e.stat()) {
                    s.add_buff(id, &b)
                }
            }
        }
    }
    fn expected_heal(&self, stat: &StatV1) -> usize {
        if let Self::Heal(base, ratio) = *self {
            base + stat.magic_power * ratio / 100
        } else {
            0
        }
    }
    fn expected_cc_time(&self) -> Option<usize> {
        match *self {
            Self::Control(_, n) | Self::Pull(_, n) => Some(n),
            _ => None,
        }
    }
    fn expected_buff(&self, _: &StatV1) -> Option<BuffV1> {
        if let Self::Stat(name, ticks, ms, def, mr) = *self {
            let mut b = BuffV1::timed(name, ticks);
            b.move_speed_mult = ms;
            b.defence = def;
            b.magic_resistance = mr;
            Some(b)
        } else {
            None
        }
    }
}

pub fn register(m: &mut StableMod) {
    use Routed::*;
    m.add_native_effect("mlbb_heroes:yin_stun_45", Control(CcKindV1::Stun, 45));
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_aldous_eye_mark_150",
        Stat("mlbb_aldous_eye_mark", 150, 0, -10, 0),
    );
    m.add_native_effect("mlbb_heroes:yin_stun_60", Control(CcKindV1::Stun, 60));
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_alpha_s1_slow_60",
        Stat("mlbb_alpha_s1_slow", 60, -40, 0, 0),
    );
    m.add_native_effect(
        "mlbb_heroes:yin_airborne_40",
        Control(CcKindV1::Airborne, 40),
    );
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_alpha_ult_slow_75",
        Stat("mlbb_alpha_ult_slow", 75, -30, 0, 0),
    );
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_belerick_nature_slow_84",
        Stat("mlbb_belerick_nature_slow", 84, -60, 0, 0),
    );
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_belerick_seed_slow_120",
        Stat("mlbb_belerick_seed_slow", 120, -25, 0, 0),
    );
    m.add_native_effect("mlbb_heroes:yin_taunt_72", Control(CcKindV1::Taunt, 72));
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_belerick_dryad_taunt_72",
        Stat("mlbb_belerick_dryad_taunt", 72, 0, 0, 0),
    );
    m.add_native_effect("mlbb_heroes:yin_taunt_90", Control(CcKindV1::Taunt, 90));
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_belerick_dryad_taunt_90",
        Stat("mlbb_belerick_dryad_taunt", 90, 0, 0, 0),
    );
    m.add_native_effect("mlbb_heroes:yin_pull_1400_10", Pull(1400, 10));
    m.add_native_effect(
        "mlbb_heroes:yin_airborne_30",
        Control(CcKindV1::Airborne, 30),
    );
    m.add_native_effect("mlbb_heroes:yin_heal_115_85", Heal(115, 85));
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_heroes_estes_link_target_150",
        Stat("mlbb_heroes_estes_link_target", 150, 0, 7, 7),
    );
    m.add_native_effect("mlbb_heroes:yin_heal_24_18", Heal(24, 18));
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_heroes_estes_domain_slow_23",
        Stat("mlbb_heroes_estes_domain_slow", 23, -35, 0, 0),
    );
    m.add_native_effect("mlbb_heroes:yin_heal_150_65", Heal(150, 65));
    m.add_native_effect("mlbb_heroes:yin_heal_20_12", Heal(20, 12));
    m.add_native_effect(
        "mlbb_heroes:yin_mlbb_heroes_estes_ult_team_blessing_240",
        Stat("mlbb_heroes_estes_ult_team_blessing", 240, 0, 8, 8),
    );
    m.add_native_effect("mlbb_heroes:yin_stun_48", Control(CcKindV1::Stun, 48));
    m.add_native_effect("mlbb_heroes:yin_stun_30", Control(CcKindV1::Stun, 30));
}
