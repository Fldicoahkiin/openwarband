//! Items, faces, experience, people in parties, and what the engine leaves to chance.

use crate::{campaign::open, support::Module};
use openwarband_mission::Law;
use openwarband_script::{AT_HAND, Handed, Machine, Party};
use std::sync::Arc;

/// Runs a script in the small module of these tests. Nothing in it may be missing.
#[track_caller]
fn after(
    name: &str,
    module: Module,
    script: &str,
) -> (Machine, impl Fn(&Machine, &str) -> i64 + use<>) {
    let (mut machine, global) = open(name, module.script("test", script));
    let part = machine.program().named("test").unwrap();
    assert!(machine.run(part, &[]), "{:?}", machine.stopped());
    let missing: Vec<_> = machine.missing().map(|missing| missing.name()).collect();
    assert!(missing.is_empty(), "{missing:?}");
    (machine, global)
}

#[track_caller]
fn gives<const N: usize>(name: &str, module: Module, script: &str, wanted: [(&str, i64); N]) {
    let (machine, global) = after(name, module, script);
    let found = wanted.map(|(name, _)| (name, global(&machine, name)));
    assert_eq!(found, wanted, "{script}");
}

const MERCHANDISE: i64 = 0x1_0000;

/// Items: name, flags, value, modifiers, abundance, factions.
fn goods(module: Module) -> Module {
    let item = |name: &str,
                flags: i64,
                value: i64,
                modifiers: i64,
                abundance: i64,
                factions: &[i64]| {
        let theirs = match factions.len() {
            0 => String::new(),
            _ => factions.iter().map(|faction| format!(" {faction}")).collect::<String>() + "\n",
        };
        format!(
            " itm_{name} {name} {name}s 1  {name} 0  {flags} 6 {value} {modifiers} 2.500000 {abundance} 11 12 13 9 150 94 170 80 23 285 34\n {}\n{theirs}0\n\n",
            factions.len()
        )
    };
    let items = [
        item("none", 0, 0, 0, 0, &[]),
        item("sword", 3 | MERCHANDISE, 100, 0b10_0000_0000_1001, 100, &[]),
        item("own_sword", 3 | MERCHANDISE, 900, 1, 100, &[1]),
        item("rare_sword", 3, 100, 1, 100, &[]),
        item("dress", 13 | MERCHANDISE, 20, 1, 100, &[]),
        item("never", 3 | MERCHANDISE, 100, 1, 0, &[]),
    ];
    let table = format!("itemsfile version 3\n{}\n{}", items.len(), items.concat());
    module.file("item_kinds1.txt", move |_| table.clone())
}

#[test]
fn items_tell_their_numbers() {
    gives(
        "numbers",
        goods(Module::default()),
        "item_get_weight $a itm_1\nitem_get_head_armor $b itm_1\nitem_get_body_armor $c itm_1\nitem_get_leg_armor $d itm_1\nitem_get_difficulty $e itm_1\nitem_get_hit_points $f itm_1\nitem_get_speed_rating $g itm_1\nitem_get_missile_speed $h itm_1\nitem_get_weapon_length $i itm_1\nitem_get_max_ammo $j itm_1",
        [
            ("$a", 250),
            ("$b", 11),
            ("$c", 12),
            ("$d", 13),
            ("$e", 9),
            ("$f", 150),
            ("$g", 94),
            ("$h", 170),
            ("$i", 80),
            ("$j", 23),
        ],
    );
    // 285 is 29 and the first way to hurt above it, and 34 is 34 and none.
    gives(
        "hurts",
        goods(Module::default()),
        "item_get_thrust_damage $a itm_1\nitem_get_thrust_damage_type $b itm_1\nitem_get_swing_damage $c itm_1\nitem_get_swing_damage_type $d itm_1\nitem_get_horse_speed $e itm_1\nitem_get_horse_maneuver $f itm_1\nitem_get_horse_charge_damage $g itm_1\nitem_get_horse_scale $h itm_1\nitem_get_shield_height $i itm_1\nstore_item_value $j itm_2",
        [
            ("$a", 29),
            ("$b", 1),
            ("$c", 34),
            ("$d", 0),
            ("$e", 170),
            ("$f", 94),
            ("$g", 29),
            ("$h", 80),
            ("$i", 170),
            ("$j", 900),
        ],
    );
    gives(
        "has",
        goods(Module::default()),
        "assign $a 1\ntry_begin\nitem_has_property itm_1 65536\nval_add $a 10\ntry_end\ntry_begin\nitem_has_property itm_3 65536\nval_add $a 100\ntry_end\ntry_begin\nitem_has_capability itm_1 2\nval_add $a 1000\ntry_end\ntry_begin\nitem_has_faction itm_1 fac_0\nval_add $a 10000\ntry_end\ntry_begin\nitem_has_faction itm_2 fac_0\nval_add $a 100000\ntry_end\ntry_begin\nitem_has_modifier itm_1 3\nval_add $a 1000000\ntry_end",
        [("$a", 1_011_011)],
    );
}

#[test]
fn what_scripts_change_about_items_lasts_and_is_in_no_saved_game() {
    let (mut machine, global) = after(
        "changed_items",
        goods(Module::default()),
        "item_set_thrust_damage itm_1 40\nitem_set_thrust_damage_type itm_1 2\nitem_get_thrust_damage $a itm_1\nitem_get_thrust_damage_type $b itm_1\nitem_set_body_armor itm_1 77\nitem_get_body_armor $c itm_1\nitem_get_body_armor $d itm_2\nitem_set_speed_rating itm_1 3\nitem_get_horse_maneuver $e itm_1\nitem_set_leg_armor itm_99 5",
    );
    assert_eq!(
        ["$a", "$b", "$c", "$d", "$e"].map(|name| global(&machine, name)),
        [40, 2, 77, 12, 3]
    );
    assert_eq!(machine.mistakes().count(), 1);
    let file = machine.save();
    machine.load(&file).unwrap();
    let armor = openwarband_script::ItemPart::BodyArmor;
    assert_eq!(machine.item_part(1, armor), 77);
    // Otherwise a script that adds something each time would add more and more.
    let (mut other, _) = after(
        "unchanged",
        goods(Module::default()),
        "assign $a 1\nassign $b 1\nassign $c 1\nassign $d 1\nassign $e 1",
    );
    let usual = other.item_part(1, armor);
    other.load(&file).unwrap();
    assert!(usual != 77 && other.item_part(1, armor) == usual);
}

/// Hair 1 and age 6, as in Native.
const FACE: &str = "000000018000000136db6db6db6db6db00000000001db6db0000000000000000";

#[test]
fn faces_are_made_of_parts() {
    let script = format!(
        "str_store_string s1 \"0x{FACE}\"\nface_keys_get_hair $a s1\nface_keys_get_age $b s1\nface_keys_get_morph_key $c s1 1\nface_keys_set_beard s1 9\nface_keys_set_hair_color s1 63\nface_keys_set_morph_key s1 22 5\nface_keys_get_beard $d s1\nface_keys_get_hair_color $e s1\nface_keys_get_morph_key $f s1 22\nface_keys_get_hair $g s1\ntroop_set_face_keys trp_1 s1\nstr_store_troop_face_keys s2 trp_1\nstr_store_troop_face_keys s3 trp_1 1\nstr_store_string s4 \"no face\"\nface_keys_set_hair s4 1"
    );
    let (machine, global) = after("faces", Module::default(), &script);
    let found = ["$a", "$b", "$c", "$d", "$e", "$f", "$g"].map(|name| global(&machine, name));
    assert_eq!(found, [1, 6, 3, 9, 63, 5, 1]);
    let strings = &machine.state.strings;
    assert_eq!(strings[2], strings[1]);
    assert_eq!((strings[3].as_str(), strings[4].as_str()), (&*"0".repeat(64), "no face"));
    assert_eq!(machine.mistakes().count(), 1);
}

#[test]
fn experience_makes_levels_and_levels_bring_points() {
    gives(
        "levels",
        Module::default(),
        "get_level_boundary $a 1\nget_level_boundary $b 2\nget_level_boundary $c 63\nadd_xp_to_troop 599\nstore_character_level $d\nadd_xp_to_troop 1697 trp_0\nstore_character_level $e\nadd_xp_to_troop 5000 trp_1\nstore_character_level $f trp_1\ntroop_get_attribute_points $g trp_1\ntroop_get_skill_points $h trp_1\ntroop_get_proficiency_points $i trp_1\nadd_xp_to_troop -9000 trp_1\nstore_character_level $j trp_1",
        [
            ("$a", 0),
            ("$b", 600),
            ("$c", 2_050_460_032),
            // Everybody has the third one, and the fourth begins at 2296, and the sixth at 4768.
            ("$d", 3),
            ("$e", 4),
            ("$f", 6),
            ("$g", 3),
            ("$h", 3),
            ("$i", 30),
            ("$j", 6),
        ],
    );
    // Those who are no heroes stay what they are.
    gives(
        "points",
        Module::default(),
        "add_xp_to_troop 5000 trp_2\nstore_character_level $a trp_2\ntroop_set_skill_points trp_1 4\ntroop_set_skill_points trp_1 -1\ntroop_get_skill_points $b trp_1\ntroop_set_skill trp_1 3 12\nstore_skill_level $c 3 trp_1\ntroop_set_attribute trp_1 0 99\nstore_attribute_level $d trp_1 0\ntroop_set_proficiency trp_1 0 5000\nstore_proficiency_level $e trp_1 0",
        [("$a", 3), ("$b", 4), ("$c", 10), ("$d", 99), ("$e", 999)],
    );
}

#[test]
fn soldiers_share_experience_and_become_something_better() {
    // The recruit becomes a veteran.
    let module = Module::default()
        .script("game_get_upgrade_xp", "assign reg0 100")
        .file("troops.txt", |_| {
            let troop = |name: &str, flags: i64, upgrade: i64| {
                format!(
                    "trp_{name} {name} {name}s 0 {flags} 0 0 1 {upgrade} 0\n  {}\n  7 6 5 4 3\n 10 20 30 40 50 60 70\n0 0 0 0 0 0 \n  0 0 0 0 0 0 0 0 \n\n",
                    "-1 0 ".repeat(64)
                )
            };
            let troops = [troop("player", 16, 0), troop("lady", 16, 0), troop("recruit", 0, 3), troop("veteran", 0, 0)];
            format!("troopsfile version 2\n4 \n{}", troops.concat())
        });
    let (machine, global) = after(
        "upgrades",
        module,
        "party_clear p_2\nparty_add_members p_2 trp_1 1\nparty_add_members p_2 trp_2 9\nparty_add_xp p_2 1000\nparty_stack_get_experience $a p_2 1\nparty_stack_get_num_upgradeable $b p_2 1\ntroop_get_xp $c trp_1\nparty_add_xp_to_stack p_2 1 50\nparty_stack_get_experience $d p_2 1\nparty_upgrade_with_xp p_2 0 1\nparty_count_members_of_type $e p_2 trp_3\nparty_get_num_companion_stacks $f p_2\nparty_add_members p_2 trp_2 10\nparty_upgrade_with_xp p_2 400 0\nparty_count_members_of_type $g p_2 trp_2",
    );
    let found = ["$a", "$b", "$c", "$d", "$e", "$f"].map(|name| global(&machine, name));
    // The lady in the first row has ten shares and each of the nine one: 9000 / 19 and 10000 / 19.
    assert_eq!(found, [473, 4, 526, 523, 5, 3]);
    // Of the next 400, fourteen of 22 shares are for the recruits, a quarter more or less: 190 to 318, and 23 are left.
    assert!([11, 12].contains(&global(&machine, "$g")));
}

/// Troops that are no heroes, by their levels, each of which can become the first of them.
fn soldiers(levels: &'static [i64]) -> Module {
    Module::default().file("troops.txt", |_| {
        let troop = |flags: i64, level: i64, better: i64| {
            format!(
                "trp_{level} man men 0 {flags} 0 0 1 {better} 0\n  {}\n  7 6 5 4 {level}\n 10 20 30 40 50 60 70\n0 0 0 0 0 0 \n  0 0 0 0 0 0 0 0 \n\n",
                "-1 0 ".repeat(64)
            )
        };
        let all: String = levels.iter().map(|level| troop(0, *level, 1)).collect();
        format!("troopsfile version 2\n{} \n{}{all}", levels.len() + 1, troop(16, 5, 0))
    })
}

#[test]
fn a_module_without_a_script_for_it_has_the_prices_of_the_original() {
    let script = "assign $at 0\nparty_clear p_2\ntry_for_range :troop 1 5\nparty_add_members p_2 :troop 100\ntry_end\nparty_add_xp_to_stack p_2 0 100000000\nparty_add_xp_to_stack p_2 1 100000000\nparty_add_xp_to_stack p_2 2 100000000\nparty_add_xp_to_stack p_2 3 100000000\nparty_stack_get_experience $a p_2 0\nparty_stack_get_experience $b p_2 1\nparty_stack_get_experience $c p_2 2\nparty_stack_get_experience $d p_2 3";
    // What a row has beyond the price for all of its hundred men is lost.
    let wanted = [("$a", 4_300), ("$b", 17_400), ("$c", 77_600), ("$d", 344_300)];
    gives("prices", soldiers(&[1, 10, 20, 30]), script, wanted);
}

#[test]
fn a_script_is_asked_once_for_the_price_of_each_row() {
    let module =
        soldiers(&[1, 10]).script("game_get_upgrade_xp", "val_add $asked 1\nassign reg0 10");
    let script = "party_clear p_2\nparty_add_members p_2 1 20\nparty_add_members p_2 2 20\nparty_upgrade_with_xp p_2 4000 1\nassign $upgrading $asked\nparty_count_members_of_type $players p_2 1\nparty_add_members p_2 1 20\nassign $asked 0\nparty_add_xp p_2 100";
    let wanted = [("$upgrading", 2), ("$players", 40), ("$asked", 1)];
    gives("asked", module, script, wanted);
}

#[test]
fn room_is_made_at_random_places_and_what_is_left_is_sorted() {
    let script = "troop_clear_inventory trp_1\ntry_for_range :unused 0 100\ntroop_add_item trp_1 itm_3 0\ntroop_add_item trp_1 itm_5 0\ntroop_add_item trp_1 itm_1 0\ntry_end\nstore_free_inventory_capacity $full trp_1\ntroop_ensure_inventory_space trp_1 25\nstore_free_inventory_capacity $free trp_1";
    let (machine, global) = after("room", Module::default(), script);
    // The ten places for what she wears are empty and count as well.
    assert_eq!(["$full", "$free"].map(|name| global(&machine, name)), [0, 15]);
    let baggage = &machine.state.campaign.troops[1].things[10..];
    let items: Vec<_> = baggage.iter().map(|own| own.as_ref().map(|own| own.item)).collect();
    let left = items.iter().flatten().count();
    // A dress for 500, grain for 30, a dress for 10, and then nothing.
    let order = |item: &Option<i64>| {
        item.map_or(3, |item| [3, 5, 1].iter().position(|own| *own == item).unwrap())
    };
    assert!(items.iter().map(order).is_sorted(), "{items:?}");
    // Not only the last or the cheapest ones are gone.
    let count = |item: i64| items.iter().filter(|own| **own == Some(item)).count();
    let before = (left + 15) / 3;
    assert!(count(3) < before && count(1) > 0, "{items:?}");
    // Where there is enough room, everything stays where it is.
    let script = "troop_clear_inventory trp_1\ntroop_add_item trp_1 itm_1 0\ntroop_add_item trp_1 itm_3 0\ntroop_ensure_inventory_space trp_1 15\ntroop_get_inventory_slot $a trp_1 10\ntroop_get_inventory_slot $b trp_1 11";
    gives("enough", Module::default(), script, [("$a", 1), ("$b", 3)]);
}

#[test]
fn people_come_and_go() {
    gives(
        "people",
        Module::default(),
        "party_force_add_members p_1 trp_2 5\nparty_force_add_members p_1 trp_2 5\nparty_count_members_of_type $a p_1 trp_2\nparty_force_add_prisoners p_1 trp_1 1\nparty_force_add_prisoners p_1 trp_3 4\nstore_party_size $b p_1\nstore_party_size_wo_prisoners $c p_1\nremove_regular_prisoners p_1\nparty_get_num_prisoners $d p_1\nstore_num_regular_prisoners $e p_1\nparty_wound_members p_1 trp_2 4\nparty_heal_members p_1 trp_2 3\nparty_stack_get_num_wounded $f p_1 1\nparty_switch_stacks p_1 0 1\nparty_stack_get_troop_id $g p_1 0\nstore_num_free_stacks $h p_1",
        [("$a", 5), ("$b", 11), ("$c", 6), ("$d", 1), ("$e", 0), ("$f", 1), ("$g", 2), ("$h", 10)],
    );
    // The player's own party, which has one already.
    gives(
        "own",
        Module::default(),
        "troop_join trp_1\ntroop_join_as_prisoner trp_1\nstore_party_size $a\nstore_troop_count_companions $b trp_1\nstore_troop_count_prisoners $c trp_1\nremove_member_from_party trp_1\nremove_troops_from_prisoners trp_1 1\nstore_party_size $d\nadd_companion_party trp_1\nassign $e reg0\nparty_stack_get_troop_id $f $e 0\nset_encountered_party p_2\nparty_join\nstore_party_size $g\nassign $h 0\ntry_begin\nparty_is_active p_2\nassign $h 1\ntry_end",
        [("$a", 3), ("$b", 1), ("$c", 1), ("$d", 1), ("$e", 5), ("$f", 1), ("$g", 2), ("$h", 0)],
    );
    // Ten and three are shared among two, and the odd one goes to the next in turn.
    gives(
        "shares",
        Module::default(),
        "party_attach_to_party p_1 p_2\nparty_clear p_1\nparty_clear p_2\nparty_clear p_3\nparty_add_members p_3 trp_2 11\nparty_add_prisoners p_3 trp_3 3\ndistribute_party_among_party_group p_3 p_2\nstore_party_size_wo_prisoners $a p_1\nstore_party_size_wo_prisoners $b p_2\nparty_get_num_prisoners $c p_1\nparty_get_num_prisoners $d p_2\nstore_party_size $e p_3",
        [("$a", 6), ("$b", 5), ("$c", 1), ("$d", 2), ("$e", 0)],
    );
}

#[test]
fn the_best_hero_of_a_party_lends_his_skill() {
    let module = Module::default()
        .script("game_get_skill_modifier_for_troop", "store_script_param :t 1\nassign :m 0\ntry_begin\neq :t trp_0\nassign :m 3\ntry_end\nset_trigger_result :m");
    gives(
        "skill",
        module,
        "troop_set_skill trp_0 5 2\ntroop_set_skill trp_1 5 4\ntroop_set_skill trp_2 5 9\nparty_add_members p_0 trp_1 1\nparty_add_members p_0 trp_2 1\nparty_get_skill_level $a p_0 5",
        [("$a", 5)],
    );
}

#[test]
fn things_are_counted_named_and_sorted() {
    let (machine, global) = after(
        "things",
        goods(Module::default()),
        "troop_clear_inventory trp_0\nstore_free_inventory_capacity $a\ntroop_add_item trp_0 itm_4 0\ntroop_add_item trp_0 itm_2 0\ntroop_add_item trp_0 itm_1 0\ntroop_sort_inventory trp_0\ntroop_get_inventory_slot $b trp_0 10\ntroop_get_inventory_slot $c trp_0 12\ntroop_remove_item trp_0 itm_1\nstore_free_inventory_capacity $d trp_0\ntroop_inventory_slot_get_item_max_amount $e trp_0 10\ntroop_inventory_slot_get_item_amount $f trp_0 10\ntroop_inventory_slot_set_item_amount trp_0 10 7\ntroop_inventory_slot_get_item_amount $g trp_0 10\nstr_store_item_name_by_count s0 itm_1 11\nstr_store_item_name_by_count s1 itm_1 1\nstr_store_troop_name_by_count s2 trp_2 29\nstr_store_item_name s3 itm_4\nclass_set_name 0 \"Spears\"\nstr_store_class_name s4 0\nstr_store_class_name s5 2\nstr_store_quest_name s6 0\nset_achievement_stat 3 1 44\nget_achievement_stat $h 3 1\nstore_troop_value $i trp_0",
    );
    let found =
        ["$a", "$b", "$c", "$d", "$e", "$f", "$g", "$h", "$i"].map(|name| global(&machine, name));
    // Six more places for a level of inventory management.
    assert_eq!(found[0] - found[3], 2);
    assert_eq!(found[1..3], [2, 4]);
    assert_eq!(found[4..], [23, 23, 7, 44, 0]);
    let wanted = ["11 swords", "1 sword", "29 recruit Men", "dress", "Spears", "Cavalry", "First"];
    assert_eq!(machine.state.strings[..7], wanted);
}

/// A map with water in the north, and land in the south.
fn coast(module: Module) -> Module {
    module.file("map.txt", |_| {
        "6\n-100 0 0\n100 0 0\n100 100 0\n-100 100 0\n-100 -100 5\n100 -100 5\n4\n0 0 3  0 1 2 \n0 0 3  0 2 3 \n3 0 3  4 5 1 \n3 0 3  4 1 0 \n".into()
    })
}

#[test]
fn a_new_band_has_people_and_a_place_near_by() {
    let module = coast(Module::default())
        .script("game_start", "")
        .script("spawns", "set_spawn_radius 20\nspawn_around_party p_1 pt_1");
    let (mut machine, _) = open("bands", module);
    machine.state.campaign.parties[1].place = [50.0, -4.0, 0.0];
    let spawns = machine.program().named("spawns").unwrap();
    for _ in 0..300 {
        assert!(machine.run(spawns, &[]));
    }
    let bands: Vec<&Party> = machine.state.campaign.parties[5..].iter().collect();
    let counts: Vec<_> = bands.iter().map(|band| band.members[0].count).collect();
    // The template has five to nine of troop 2.
    assert!(bands.iter().all(|band| band.members[0].troop == 2 && band.prisoners.is_empty()));
    assert!((5..=9).all(|count| counts.contains(&count)), "{counts:?}");
    assert!(counts.iter().all(|count| (5..=9).contains(count)));
    for band in bands {
        let [x, y, height] = band.place;
        assert!((x - 50.0).hypot(y + 4.0) <= 20.0 && y <= 0.0, "{:?}", band.place);
        // It stands on the ground.
        assert!((height + y * 0.05).abs() < 1e-3, "{:?}", band.place);
    }
    // Only so many of them if a script wants that.
    machine.call("set_party_creation_random_limits", &[0, 0].map(Handed::Number)).unwrap();
    machine.run(spawns, &[]);
    assert_eq!(machine.state.campaign.parties.last().unwrap().members[0].count, 5);
}

#[test]
fn places_near_by_are_on_the_ground_that_was_asked_for() {
    let module = coast(Module::default());
    let (machine, global) = after(
        "ground",
        module,
        "init_position pos1\nassign $land 0\nassign $water 0\ntry_for_range :i 0 100\nmap_get_land_position_around_position pos2 pos1 10\nposition_get_y :y pos2\nle :y 0\nval_add $land 1\ntry_end\ntry_for_range :i 0 100\nmap_get_water_position_around_position pos2 pos1 10\nposition_get_y :y pos2\nge :y 0\nval_add $water 1\ntry_end\nposition_set_y pos1 9000\nassign $none 1\ntry_begin\nmap_get_land_position_around_position pos2 pos1 10\nassign $none 0\ntry_end",
    );
    assert_eq!(["$land", "$water", "$none"].map(|name| global(&machine, name)), [100, 100, 1]);
}

#[test]
fn merchants_get_what_the_module_lets_them_have() {
    let of = |machine: &Machine| -> Vec<(i64, i64)> {
        let things = &machine.state.campaign.troops[1].things;
        things[AT_HAND..].iter().flatten().map(|thing| (thing.item, thing.modifier)).collect()
    };
    let clear = "troop_clear_inventory trp_1\n";
    let (machine, _) = after(
        "goods",
        goods(Module::default()),
        &format!("{clear}troop_add_merchandise trp_1 3 30"),
    );
    let found = of(&machine);
    assert_eq!(found.len(), 30);
    // Only swords for sale, and some of each. One of them can be plain, chipped or balanced.
    assert!(found.iter().all(|(item, _)| [1, 2].contains(item)), "{found:?}");
    assert!([1, 2].iter().all(|item| found.iter().any(|(other, _)| other == item)));
    let modifiers =
        |wanted: i64| found.iter().filter(move |(item, _)| *item == wanted).map(|(_, m)| *m);
    assert!(modifiers(1).all(|modifier| [0, 3, 13].contains(&modifier)), "{found:?}");
    assert!(modifiers(2).all(|modifier| modifier == 0));

    let with_faction = format!("{clear}troop_add_merchandise_with_faction trp_1 fac_0 3 20");
    let (machine, _) = after("theirs", goods(Module::default()), &with_faction);
    assert!(of(&machine).iter().all(|(item, _)| *item == 1));
    let chosen = format!(
        "{clear}reset_item_probabilities 0\nset_item_probability_in_merchandise itm_2 50\ntroop_add_merchandise trp_1 3 20\ntroop_add_merchandise trp_1 13 5"
    );
    let (machine, _) = after("chosen", goods(Module::default()), &chosen);
    assert_eq!(of(&machine), vec![(2, 0); 20]);
    // Whoever is looted keeps his things.
    let (machine, _) = after(
        "loots",
        goods(Module::default()),
        &format!(
            "{clear}troop_add_items trp_2 itm_4 6\ntroop_loot_troop trp_1 trp_2 100\ntroop_loot_troop trp_1 trp_2 0"
        ),
    );
    assert_eq!(of(&machine), vec![(4, 0); 6]);
    assert_eq!(machine.state.campaign.troops[2].things.iter().flatten().count(), 6);
}

#[test]
fn heroes_have_learned_what_their_level_says_when_a_campaign_begins() {
    let module = Module::default().file("troops.txt", |_| {
        let troop = |name: &str, flags: i64, level: i64, skills: i64| {
            format!(
                "trp_{name} {name} {name}s 0 {flags} 0 0 1 0 0\n  1 0 {}\n  7 5 4 4 {level}\n 20 20 20 20 20 20 0\n{skills} 0 0 0 0 0 \n  0 0 0 0 0 0 0 0 \n\n",
                "-1 0 ".repeat(63)
            )
        };
        let troops = [
            troop("player", 16, 1, 0),
            troop("trader", 16, 5, 7),
            troop("lord", 16, 39, 7),
            troop("soldier", 0, 20, 7),
        ];
        format!("troopsfile version 2\n4 \n{}", troops.concat())
    });
    let (mut machine, _) = open("learned", module);
    machine.begin();
    let troops = &machine.state.campaign.troops;
    let sums = |at: usize| {
        (troops[at].attributes.iter().sum::<i64>(), troops[at].skills.iter().sum::<i64>())
    };
    // Attributes make level and 20, and skills level and 3.
    assert_eq!([0, 1, 2, 3].map(sums), [(20, 0), (25, 8), (59, 42), (20, 7)]);
    assert!(troops[2].skills.iter().all(|level| *level <= 10));
    assert_eq!([troops[1].experience, troops[2].experience], [3426, 1_471_851]);
    // Everybody has put on what he has.
    assert!(troops.iter().all(|troop| troop.things[5].is_some_and(|thing| thing.item == 1)));
}

/// The rules follow from what 1,324 heroes of Native, Prophesy of Pendor and Viking Conquest wear in WSE2
/// 1.1.5.9 when a campaign begins.
#[test]
fn a_troop_puts_on_the_best_that_it_can_use() {
    const TWO_HANDED: i64 = 0x20_0000;
    // Name, kind and flags, value, what it needs.
    let all = [
        ("none", 0, 0, 0),
        ("knife", 2, 20, 0),
        ("sword", 2, 300, 0),
        ("spear", 4, 90, 0),
        ("great_axe", 3 | TWO_HANDED, 900, 0),
        ("shield", 7, 100, 2),
        ("heavy_shield", 7, 400, 5),
        ("bow", 8, 200, 1),
        ("arrows", 5, 30, 0),
        ("axes", 10, 150, 1),
        ("cap", 12, 10, 0),
        ("other_cap", 12, 10, 0),
        ("mail", 13, 800, 9),
        ("shirt", 13, 5, 0),
        ("bolts", 6, 30, 0),
    ];
    let item = |(name, flags, value, needs): &(&str, i64, i64, i64)| {
        format!(
            " itm_{name} {name} {name}s 1  {name} 0  {flags} 0 {value} 0 1.0 100 0 0 0 {needs} 0 0 0 0 0 0 0\n 0\n0\n\n"
        )
    };
    let table =
        format!("itemsfile version 3\n{}\n{}", all.len(), all.iter().map(item).collect::<String>());
    let number = |name: &str| all.iter().position(|own| own.0 == name).unwrap() as i64;
    let dresses = |name: &str, things: &[&str], later: &[&str]| {
        let adds = |things: &[&str]| -> String {
            things
                .iter()
                .map(|thing| format!("troop_add_item trp_1 itm_{} 0\n", number(thing)))
                .collect()
        };
        let table = table.clone();
        let module = Module::default().file("item_kinds1.txt", move |_| table.clone());
        let script = format!(
            "troop_clear_inventory trp_1\ntroop_set_attribute trp_1 0 8\ntroop_set_skill trp_1 26 3\ntroop_set_skill trp_1 33 2\ntroop_set_skill trp_1 34 2\n{}troop_equip_items trp_1\n{}troop_equip_items trp_1",
            adds(things),
            adds(later)
        );
        let (machine, _) = after(name, module, &script);
        let things = &machine.state.campaign.troops[1].things;
        let names = things.iter().enumerate().filter_map(|(at, thing)| {
            Some((at, all[usize::try_from(thing.as_ref()?.item).unwrap()].0))
        });
        names.collect::<Vec<_>>()
    };
    // A bow with its arrows, then a polearm and the shield that he is good enough for. The mail is too heavy.
    let things = ["sword", "shield", "heavy_shield", "mail", "shirt", "arrows", "spear", "bow"];
    let found = dresses("archer", &things, &[]);
    assert_eq!(found[..5], [(0, "bow"), (1, "arrows"), (2, "spear"), (3, "shield"), (5, "shirt")]);
    let left: Vec<_> = found[5..].iter().map(|(_, name)| *name).collect();
    assert_eq!(left, ["sword", "heavy_shield", "mail"]);
    // What is thrown leaves a hand for a shield. A second load comes before a second blade.
    let found = dresses("throws", &["knife", "sword", "axes", "axes", "shield"], &[]);
    assert_eq!(found, [(0, "axes"), (1, "shield"), (2, "sword"), (3, "axes"), (10, "knife")]);
    // No shield goes with an axe for two hands, and bolts do not come without a crossbow.
    let found = dresses("heavy", &["shield", "great_axe", "bolts"], &[]);
    assert_eq!(found, [(0, "great_axe"), (10, "shield"), (12, "bolts")]);
    // Of two that cost the same, the new one lies before the one that was taken off.
    assert_eq!(dresses("caps", &["cap"], &["other_cap"]), [(4, "other_cap"), (11, "cap")]);
}

#[test]
fn a_game_can_have_its_own_way_of_sharing() {
    let module = Module::default().script("test", "party_attach_to_party p_1 p_2\nparty_clear p_1\nparty_clear p_2\nparty_clear p_3\nparty_add_members p_3 trp_2 11\ndistribute_party_among_party_group p_3 p_2\nstore_party_size $a p_1\nstore_party_size $b p_2\nparty_add_xp p_1 10\nparty_stack_get_experience $xp p_1 0\nparty_stack_get_troop_dna $dna p_1 0");
    let (mut machine, global) = open("laws", module);
    // The first one gets everybody, and more than there are is not given.
    machine.laws.share = Law::new("greedy", Arc::new(|_, parties, _| vec![100; parties]));
    machine.laws.teach = Law::new("for each", Arc::new(|more, count, _| more * count));
    machine.laws.dna = Law::new("troop", Arc::new(|_, _, troop, _| troop));
    let part = machine.program().named("test").unwrap();
    assert!(machine.run(part, &[]));
    let found = ["$a", "$b", "$xp", "$dna"].map(|name| global(&machine, name));
    assert_eq!(found, [11, 0, 110, 2]);
}

#[test]
fn a_number_that_is_moved_beyond_its_bits_is_gone_and_only_the_last_byte_counts() {
    let script = "assign $left 1\nval_lshift $left 64\nassign $right -8\nval_rshift $right 64\nassign $round 5\nval_lshift $round 257\nassign $back 5\nval_rshift $back -1";
    let wanted = [("$left", 0), ("$right", -1), ("$round", 10), ("$back", 0)];
    gives("moved", Module::default(), script, wanted);
}
