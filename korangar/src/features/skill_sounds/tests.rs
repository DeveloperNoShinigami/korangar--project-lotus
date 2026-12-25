use std::time::{Duration, Instant};

use ragnarok_packets::EntityId;

use super::table::{Actor, Launch, Trigger, index, parse, parse_or_original};
use super::{Actors, Place, SkillSoundQueue};

const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/skill_sounds.ron");

#[test]
fn shipped_table_parses() {
    let table = parse(ORIGINAL.as_bytes()).expect("shipped skill_sounds.ron parses");
    assert_eq!(table.step_ms, 16);
    assert!(table.effects.len() > 200, "{} effects", table.effects.len());
    assert!(table.skills.len() > 800, "{} skill rules", table.skills.len());
}

/// A missing or broken file in an archive layer falls back to the embedded table (no panic).
#[test]
fn broken_or_missing_file_falls_back() {
    let original = parse(ORIGINAL.as_bytes()).unwrap();
    for bytes in [None, Some(&b""[..]), Some(&b"not ron"[..]), Some(&b"(step_ms: 0, effects: [], skills: [])"[..])] {
        let table = parse_or_original(bytes);
        assert_eq!(table.skills.len(), original.skills.len());
    }
}

/// A mod file replaces the table.
#[test]
fn override_file_replaces_the_table() {
    let table = parse_or_original(Some(b"(step_ms: 20, effects: [], skills: [])"));
    assert_eq!(table.step_ms, 20);
    assert!(table.skills.is_empty());
}

/// Kyrie Eleison (skill 73): ZC_USE_SKILL 0x09CB -> 0x8068E0 -> CEffect 112 on the caster (0x80C9AF); Process plays
/// priest_kyrie_eleison_b.wav at step 0 (0x6FECB4) and priest_kyrie_eleison_a.wav at step 15 (0x6FED21), 16 ms per step.
#[test]
fn kyrie_plays_both_wavs_at_their_steps() {
    let table = index(parse(ORIGINAL.as_bytes()).unwrap());
    let sounds = table.schedule(Trigger::Use, 73);
    assert_eq!(sounds.len(), 2, "{sounds:?}");
    assert_eq!(sounds[0].wav, "effect\\priest_kyrie_eleison_b.wav");
    assert_eq!(sounds[0].delay, Duration::ZERO);
    assert_eq!(sounds[0].actor, Actor::Caster);
    assert_eq!(sounds[0].range, 250.0);
    assert_eq!(sounds[1].wav, "effect\\priest_kyrie_eleison_a.wav");
    assert_eq!(sounds[1].delay, Duration::from_millis(15 * 16));
    // Kyrie has no hit or ground sound.
    assert!(table.schedule(Trigger::Hit, 73).is_empty());
    assert!(table.schedule(Trigger::Ground, 73).is_empty());
}

/// The Lua skill effect info (waveFileName / targetWaveFileName) plays listener-relative (0,0,0): not attenuated.
#[test]
fn lua_waves_are_not_attenuated() {
    let table = index(parse(ORIGINAL.as_bytes()).unwrap());
    let hit = table.schedule(Trigger::Hit, 3005);
    assert_eq!(hit.len(), 1, "{hit:?}");
    assert_eq!(hit[0].actor, Actor::Listener);
    assert!(hit[0].wav.starts_with("effect\\"));
    let used = table.schedule(Trigger::Use, 3004);
    assert_eq!(used.len(), 1, "{used:?}");
    assert_eq!(used[0].actor, Actor::Listener);
}

/// A periodic sound repeats every `every` steps until the effect life ends (EF_READYPORTAL: every 14 steps, life 100).
#[test]
fn periodic_sound_repeats_until_the_life_ends() {
    let table = index(
        parse(
            br#"(step_ms: 16, effects: [(id: 35, life: Some(100), sounds: [(step: 0, every: Some(14), wav: "effect\\p.wav", range: 250.0, addr: 1)])],
               skills: [(skill: 1, trigger: Use, effects: [(35, Caster)], addr: 2)])"#,
        )
        .unwrap(),
    );
    let sounds = table.schedule(Trigger::Use, 1);
    let steps: Vec<u128> = sounds.iter().map(|sound| sound.delay.as_millis() / 16).collect();
    assert_eq!(steps, [0, 14, 28, 42, 56, 70, 84, 98]);
}

/// No skill has two rules that overlap in the table for the same trigger with identical sounds (the generator merges them).
#[test]
fn unknown_skill_has_no_sound() {
    let table = index(parse(ORIGINAL.as_bytes()).unwrap());
    assert!(table.schedule(Trigger::Use, 0xFFFF).is_empty());
}

/// The skill packets launch the effect ids of the exe (0x8068E0 use, 0x884650 hit, Lua effect lists): the effect engines draw them.
#[test]
fn skill_packets_launch_the_exe_effect_ids() {
    let table = index(parse(ORIGINAL.as_bytes()).unwrap());
    let old = |id, actor| Launch { id, actor, new_system: false };
    // Kyrie Eleison: CEffect 112 on the caster at the use (0x80C9AF).
    assert_eq!(table.launches(Trigger::Use, 73), [old(112, Actor::Caster)]);
    // Magnum Break: CEffect 17 (EF_MAGNUMBREAK) at the use.
    assert!(table.launches(Trigger::Use, 7).contains(&old(17, Actor::Caster)));
    // Fire Bolt / Cold Bolt / Lightning Bolt: the effect comes with the hit (0x884650).
    for (skill, effect) in [(19, 31), (14, 26), (20, 29)] {
        assert!(table.launches(Trigger::Hit, skill).iter().any(|launch| launch.id == effect), "skill {skill}");
    }
    // KO_JYUMONJIKIRI: skilleffectinfolist.lub targetEffectID = EF_KO_JYUMONJIKIRI (996) on the hit target, new effect system.
    assert_eq!(table.launches(Trigger::Hit, 3004), [Launch { id: 996, actor: Actor::Target, new_system: true }]);
    assert!(table.launches(Trigger::Use, 0xFFFF).is_empty());
}

/// The skill-unit actor (0x8A18F0, message 0x2D) plays EF_FireWall.wav for unit 0x7F at the unit tile (0x8A1F85).
#[test]
fn fire_wall_unit_plays_its_wav() {
    let table = index(parse(ORIGINAL.as_bytes()).unwrap());
    let sounds = table.unit_sounds(0x7F);
    assert_eq!(sounds.len(), 1, "{sounds:?}");
    assert_eq!(sounds[0].wav, "effect\\EF_FireWall.wav");
    assert_eq!(sounds[0].actor, Actor::Ground);
    assert!(table.unit_sounds(0xFFFF).is_empty());
}

fn actors() -> Actors {
    Actors { caster: EntityId(1), target: EntityId(2), tile: None }
}

/// The exe hosts the use effects by role: 0x8068E0 gets srcAID (caster) as p3 and targetAID as p4. Kyrie 112 sits on the caster,
/// Blessing 42 (0x80C5E5) and Heal 325 (0x8130C9) on the target; with caster != target the places must differ.
#[test]
fn use_effects_sit_on_the_exe_roles() {
    let mut queue = SkillSoundQueue::default();
    let place = |queue: &mut SkillSoundQueue, skill, effect| {
        let (_, requests) = queue.trigger(Trigger::Use, skill, actors(), Instant::now());
        requests.iter().find(|request| request.effect_id == effect).map(|request| request.place)
    };
    assert_eq!(place(&mut queue, 73, 112), Some(Place::Entity(EntityId(1))));
    assert_eq!(place(&mut queue, 34, 42), Some(Place::Entity(EntityId(2))));
    assert_eq!(place(&mut queue, 28, 325), Some(Place::Entity(EntityId(2))));
    // The positioned Kyrie sounds follow the caster, too.
    assert!(queue.take_due(Instant::now() + Duration::from_secs(1)).iter().any(|sound| sound.place == Place::Entity(EntityId(1))));
}

/// 0x884650 (hit): p3 is the attacker (the message's own actor), p4 the target. The bolts are drawn on the target, Sonic Blow's
/// effects (121, 143) on the attacker.
#[test]
fn hit_effects_sit_on_the_exe_roles() {
    let mut queue = SkillSoundQueue::default();
    let places = |queue: &mut SkillSoundQueue, skill| {
        let (_, requests) = queue.trigger(Trigger::Hit, skill, actors(), Instant::now());
        requests.iter().map(|request| (request.effect_id, request.place)).collect::<Vec<_>>()
    };
    for (skill, effect) in [(19, 31), (14, 26), (20, 29)] {
        assert!(places(&mut queue, skill).contains(&(effect, Place::Entity(EntityId(2)))), "skill {skill}");
    }
    let sonic = places(&mut queue, 136);
    assert!(sonic.contains(&(121, Place::Entity(EntityId(1)))), "{sonic:?}");
}

/// A modded table with huge step values must not panic (Duration * u32, Instant + Duration overflow).
#[test]
fn huge_steps_do_not_overflow() {
    let table = index(
        parse(
            br#"(step_ms: 18446744073709551615, effects: [],
               skills: [(skill: 1, trigger: Use, sounds: [(Caster, (step: 4294967295, wav: "a.wav", range: 1.0, addr: 1))], addr: 2)],
               units: [(unit: 9, sounds: [(Ground, (step: 4294967295, wav: "b.wav", range: 1.0, addr: 1))])])"#,
        )
        .unwrap(),
    );
    for sound in table.schedule(Trigger::Use, 1).into_iter().chain(table.unit_sounds(9)) {
        assert!(sound.delay <= Duration::from_secs(3600), "{:?}", sound.delay);
        assert!(Instant::now().checked_add(sound.delay).is_some());
    }
}

/// A modded periodic sound (every 1 step, a life of 2^32 - 1 steps) queues a bounded number of repeats.
#[test]
fn huge_life_is_bounded() {
    for life in [1_000_000_u32, u32::MAX] {
        let ron = format!(
            r#"(step_ms: 16, effects: [(id: 35, life: Some({life}), sounds: [(step: 0, every: Some(1), wav: "p.wav", range: 1.0, addr: 1)])],
               skills: [(skill: 1, trigger: Use, effects: [(35, Caster)], addr: 2)])"#
        );
        let table = index(parse(ron.as_bytes()).unwrap());
        let sounds = table.schedule(Trigger::Use, 1);
        assert!(sounds.len() <= 1024, "{} sounds for life {life}", sounds.len());
        assert!(sounds.len() > 100);
    }
}

/// New-system launches (0x96ACA0) are hosted by the owner pushed first, `[reg+0x110]`, not by ecx (the effect manager):
/// 2029 -> 1392 (0x80AA14, edi) and 8603 -> 1903 (0x80D0C7, edi) sit on the caster, 732 / 2284 -> 1396 (0x887F37, ebx) on the attacker.
#[test]
fn new_system_launches_sit_on_the_owner_actor() {
    let table = index(parse(ORIGINAL.as_bytes()).unwrap());
    let new = |id, actor| Launch { id, actor, new_system: true };
    assert!(table.launches(Trigger::Use, 2029).contains(&new(1392, Actor::Caster)));
    assert!(table.launches(Trigger::Use, 8603).contains(&new(1903, Actor::Caster)));
    for skill in [732, 2284] {
        assert!(table.launches(Trigger::Hit, skill).contains(&new(1396, Actor::Caster)), "skill {skill}");
    }
    // 0x801150 (ZC_NOTIFY_SKILL): edi = target (pkt+8), ebx = caster (pkt+4); 2477 -> 1361 is owned by ebx.
    assert!(table.launches(Trigger::Hit, 2477).contains(&new(1361, Actor::Caster)));
    assert!(table.launches(Trigger::Hit, 2477).contains(&new(1360, Actor::Target)));
    let mut queue = SkillSoundQueue::default();
    let (_, requests) = queue.trigger(Trigger::Use, 2029, actors(), Instant::now());
    assert!(requests.iter().any(|request| request.effect_id == 1392 && request.place == Place::Entity(EntityId(1))));
}

/// A map change drops the pending sounds and effect requests.
#[test]
fn clear_drops_sounds_and_requests() {
    let mut queue = SkillSoundQueue::default();
    queue.trigger(Trigger::Use, 73, actors(), Instant::now());
    assert!(!queue.is_empty());
    assert_eq!(queue.requests_len(), 1, "Kyrie requested effect 112");
    queue.clear();
    assert_eq!(queue.requests_len(), 0, "clear drops the requests");
    assert!(queue.is_empty());
    assert!(queue.take_effect_requests().is_empty());
}

/// One skill packet gives exactly one launch per effect: ids the effect manager registers (old-list Heal 325 / 320 and new-system ids)
/// go to the registry once, the rest to the old host once, and a second take is empty (no effect is drawn twice).
#[test]
fn one_skill_packet_gives_exactly_one_launch() {
    let registered = |id: u32| matches!(id, 320 | 325);
    let mut queue = SkillSoundQueue::default();
    let (_, heal) = queue.trigger(Trigger::Use, 28, actors(), Instant::now());
    let (_, hit) = queue.trigger(Trigger::Hit, 28, actors(), Instant::now());
    let (_, kyrie) = queue.trigger(Trigger::Use, 73, actors(), Instant::now());
    let taken = queue.take_effect_requests();
    assert_eq!(taken.len(), heal.len() + hit.len() + kyrie.len());
    let (registry, rest) = super::split_registry(taken, registered);
    assert_eq!(registry.iter().filter(|(_, _, id)| *id == 325).count(), 1);
    assert_eq!(registry.iter().filter(|(_, _, id)| *id == 320).count(), 1);
    assert_eq!(rest.iter().filter(|request| request.effect_id == 112).count(), 1, "Kyrie stays on the old host");
    assert!(rest.iter().all(|request| !matches!(request.effect_id, 320 | 325)));
    assert!(queue.take_effect_requests().is_empty());
}
