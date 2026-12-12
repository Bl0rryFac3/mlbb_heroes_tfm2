Stable-ABI Mod SDK
==================

0. Install Rust once from https://rustup.rs (any toolchain â€” stable is fine).
   This SDK pins nothing; `cargo` just has to be on your PATH.
1. Copy the `template` folder anywhere and rename it.
2. Keep `mod-api-stable` next to it (the template references ../mod-api-stable).
3. Edit src/lib.rs and mod.mod_info, then run: cargo build --release
4. Copy the built module out of target/release/ into mods/<your_mod_id>/,
   renamed to <your_mod_id> plus its extension, together with the edited
   mod.mod_info. The folder name is your mod id.

     Windows  my_mod.dll      (from my_mod.dll)
     Linux    my_mod.so       (from libmy_mod.so)
     macOS    my_mod.dylib    (from libmy_mod.dylib)

The template ships a ready mod.mod_info; fill in name/author/version and keep
the "base" dependency requirement permissive (>=) so game updates do not
disable your mod.

Platform support is not declared anywhere â€” it is read off the binaries you
ship. A package holding only my_mod.dll is a Windows mod; add my_mod.so beside
it and the same package also runs on Linux. Building for another platform
requires that platform (a .dylib needs a Mac, because Apple's SDK cannot be
redistributed for cross-linking), so ship what you can actually build. Players
on a platform you did not build for get a clear message instead of a mod that
silently does nothing.

Game 0.8.0 ships Stable ABI level 13. It adds SceneKindV1::Exhibition = 8
and ClientSceneKindV1::MvpHighlight = 15.

Starting at ABI level 12, in post_update, query save_namespace_ready() and
champion_roster_ready(). Pending means the save snapshot is unavailable.
Do not write while pending: an early write can overwrite stored settings.
Ready { generation, has_namespace } distinguishes an absent namespace from a
loaded one. Once the roster is Some(true), initialize once per generation.
Reconnects and save switches start a new generation. Roster readiness means
the host finished its binding pass, even if a registered champion is missing.
On Unsupported or None use your existing guards. StableHost::abi_level() is
available at registration. Server mods can read the original in on_server_start.

For caster-only range changes at ABI level 12, opt in with may_bonus_range and
return range_bonus from StableEffectType. This includes position casts.
range_adjust adds a separate per-target bonus when checking an entity.
Set SoloRank.daily_matches_per_region_override to 1..8 on each server start,
or write JSON null for the default 6..8. Existing scheduled dates are kept.
Data champions can provide lane_prior weights keyed by Top, Jungle, Mid,
Bottom and Support.

During InGame callbacks, StableClient reads manager_profiles(), manager_offers(),
manager_pending_move(), manager_renewal() and manager_changes(). The outer None
means the host lacks the slot. A supported list can be empty, and a supported
singleton can return Some(None). Dates are Gregorian days from CE (Jan 1 of
year 1 = 1) and salaries are annual game currency amounts before formatting.
For a current club offer, answer_manager_offer(&offer, accept) queues the
ordinary messenger reply in single-player. Some(true) confirms submission
to the client queue. Read the next career snapshot for the server result.

Any Rust toolchain works. A module built once keeps loading on future game
versions; the game only rejects mods that require a NEWER ABI level than it
supports.
