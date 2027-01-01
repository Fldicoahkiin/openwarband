//! Menus, talks and encounters: what comes in front of the player, and what his choices do.

use crate::{campaign::open, support::Module};
use openwarband_script::{About, Machine, Making, Talk};

/// A menu: its name, text, what runs when it opens, and its options: text, condition, consequence.
pub type MenuRow<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str, &'a str)]);

/// Adds menus whose operations are those of scripts.
pub fn menus(module: Module, menus: &[MenuRow]) -> Module {
    module.file("menus.txt", |module| {
        let mut text = format!("menusfile version 1\n {}\n", menus.len());
        for (id, says, opens, options) in menus {
            let opens = module.operations(opens);
            text += &format!(
                "menu_{id} {} {} none {opens} {}\n",
                1i64 << 32 | 0x200,
                line(says),
                options.len()
            );
            for (at, (says, condition, consequence)) in options.iter().enumerate() {
                let (condition, consequence) =
                    (module.operations(condition), module.operations(consequence));
                text += &format!(" mno_{at}  {condition}  {}  {consequence}  . ", line(says));
            }
            text += "\n";
        }
        text
    })
}

/// As the module system writes texts.
fn line(text: &str) -> String {
    if text.is_empty() { "NO_TEXT".into() } else { text.replace(' ', "_") }
}

/// Adds lines of talks: who, state, condition, text, next state, consequence.
fn lines(module: Module, lines: &[(i64, i64, &str, &str, i64, &str)]) -> Module {
    module.file("conversation.txt", |module| {
        let mut text = format!("dialogsfile version 2\n{}\n", lines.len());
        for (at, (who, state, condition, says, next, consequence)) in lines.iter().enumerate() {
            let (condition, consequence) =
                (module.operations(condition), module.operations(consequence));
            let voice = if at == 0 { "greeting" } else { "NO_VOICEOVER" };
            text += &format!(
                "dlga_{at} {who} {state}  {condition} {}  {next} {consequence}{voice} \n",
                line(says)
            );
        }
        text
    })
}

/// Text and choices of the open menu.
fn menu(machine: &Machine) -> (i64, &str, Vec<&str>) {
    let menu = machine.state.campaign.shown.menu.as_ref().expect("a menu is open");
    let choices = menu.choices.iter().map(|choice| choice.text.as_str()).collect();
    (menu.number, &menu.text, choices)
}

fn talk(machine: &Machine) -> &Talk {
    machine.state.campaign.shown.talk.as_ref().expect("a talk goes on")
}

/// What was said last, and what the player can say.
fn said(machine: &Machine) -> (&str, Vec<&str>) {
    let talk = talk(machine);
    (&talk.text, talk.answers.iter().map(|answer| answer.text.as_str()).collect())
}

pub fn call(machine: &mut Machine, script: &str) {
    let part = machine.program().named(script).unwrap();
    assert!(machine.run(part, &[]), "{:?}", machine.stopped());
    machine.settle();
}

#[test]
fn a_campaign_begins_with_the_first_menu_and_goes_on_behind_the_character() {
    let module = Module::default()
        .script("game_start", "assign $begun 1")
        .script("to_two", "jump_to_menu 2")
        .script("leave", "change_screen_return")
        .script("fails", "eq 1 0")
        .script("names", "str_store_string s1 \"Praven\"")
        .script("early", "store_current_hours $hours");
    let module = menus(
        module,
        &[
            ("start", "Welcome.", "", &[("Continue...", "", "to_two"), ("Never", "fails", "")]),
            ("behind", "You came to {s1}.", "names", &[("Go to {s1}.", "", "leave")]),
            ("father", "Who was he?", "", &[("A smith.", "", "leave")]),
        ],
    );
    let (mut machine, global) = open("begins", module);
    machine.begin();
    assert_eq!(global(&machine, "$begun"), 1);
    assert_eq!(menu(&machine), (0, "Welcome.", vec!["Continue..."]));
    let first = machine.state.campaign.shown.menu.as_ref().unwrap();
    assert_eq!((first.flags, first.color, &first.picture), (0x200, Some(1), &None));
    // Time stands still, and only what is there can be chosen.
    assert_eq!(machine.travel(5.0), 0.0);
    assert!(!machine.choose(1));
    assert!(machine.choose(0));
    assert_eq!(menu(&machine).0, 2);
    assert!(machine.choose(0));
    assert!(machine.state.campaign.shown.menu.is_none());
    assert_eq!(machine.state.campaign.shown.making, Making::Character);
    assert!(machine.waits_for_player());
    machine.character_is_made();
    assert_eq!(menu(&machine), (1, "You came to Praven.", vec!["Go to Praven."]));
    machine.choose(0);
    assert!(!machine.waits_for_player());
    assert_eq!(machine.travel(5.0), 5.0);
}

#[test]
fn menus_lead_on_at_once_and_never_in_circles() {
    let module = Module::default()
        .script("counts", "val_add $seen 1")
        .script("to_one", "jump_to_menu 1\nval_add $jumps 1")
        .script("to_two", "jump_to_menu 2")
        .script("to_three", "jump_to_menu 3")
        .script("back_and_leave", "jump_to_menu 0\nchange_screen_return")
        .script("nowhere", "jump_to_menu 77");
    let module = menus(
        module,
        &[
            ("a", "a", "to_one", &[("x", "counts", "")]),
            (
                "b",
                "b",
                "",
                &[
                    ("circle", "", "to_two"),
                    ("leave", "", "back_and_leave"),
                    ("lost", "", "nowhere"),
                ],
            ),
            ("c", "c", "to_three", &[]),
            ("d", "d", "to_two", &[]),
        ],
    );
    let (mut machine, global) = open("jumps", module);
    call(&mut machine, "to_one");
    // Nobody looks at the options of a menu that leads on.
    machine.state.campaign.shown.menu = None;
    machine.state.globals.fill(0);
    let again = machine.program().named("back_and_leave").unwrap();
    machine.run(again, &[]);
    machine.settle();
    // The last one that asks counts.
    assert!(machine.state.campaign.shown.menu.is_none());
    call(&mut machine, "to_one");
    assert_eq!((menu(&machine).0, global(&machine, "$seen")), (1, 0));
    machine.choose(2);
    let mistakes = |machine: &mut Machine| -> Vec<String> {
        machine.new_mistakes().into_iter().map(|mistake| mistake.said().en).collect()
    };
    assert_eq!(mistakes(&mut machine), ["there is no menu 77"]);
    call(&mut machine, "to_one");
    machine.choose(0);
    assert_eq!(mistakes(&mut machine), ["menus and talks lead to each other without an end"]);
    assert!(!machine.waits_for_player() || machine.state.campaign.shown.menu.is_some());
}

#[test]
fn a_menu_opens_anew_when_a_scene_is_over() {
    let module = Module::default()
        .script("opens", "val_add $opened 1\nset_background_mesh 7\ninit_position pos1\nposition_set_x pos1 50\nset_game_menu_tableau_mesh 3 44 pos1")
        .script("fight", "jump_to_scene 9\nset_passage_menu 1\nchange_screen_mission")
        .script("fight_and_debrief", "jump_to_menu 1\nchange_screen_mission");
    let module = menus(
        module,
        &[
            (
                "town",
                "town",
                "opens",
                &[("Arena", "", "fight"), ("Battle", "", "fight_and_debrief")],
            ),
            ("debrief", "It is over.", "", &[]),
        ],
    );
    let (mut machine, global) = open("scene", module);
    machine.begin();
    machine.state.campaign.shown.making = Making::Done;
    let town = machine.state.campaign.shown.menu.clone().unwrap();
    let tableau = town.tableau.unwrap();
    assert_eq!((town.background, tableau.material, tableau.value), (Some(7), 3, 44));
    assert_eq!(tableau.place.place, [0.5, 0.0, 0.0]);
    machine.choose(0);
    let next = machine.state.campaign.next;
    assert_eq!((next.scene, next.passages), (9, Some(1)));
    assert!(machine.waits_for_player() && machine.take_mission() && !machine.take_mission());
    machine.back();
    assert_eq!((menu(&machine).0, global(&machine, "$opened")), (0, 2));
    machine.choose(1);
    // The next menu waits until the battle is over.
    assert_eq!(menu(&machine).0, 0);
    assert!(machine.take_mission());
    machine.back();
    assert_eq!(menu(&machine), (1, "It is over.", vec![]));
}

const PLAYER: i64 = 0x1_0fff;
const ANYONE: i64 = 0xfff;
const START: i64 = 0;
const TRIGGERED: i64 = 5;
const CLOSE: i64 = 6;

#[test]
fn a_talk_goes_on_by_itself_where_there_is_nothing_to_choose() {
    let module = Module::default()
        .script("ask", "start_map_conversation trp_1 7")
        .script("on", "conversation_screen_auto_update_choice");
    let module = lines(
        module,
        &[
            (1, TRIGGERED, "", "Wait.", 20, ""),
            (1, 20, "", "Choose.", 21, ""),
            (PLAYER, 21, "", "This.", 22, ""),
            (PLAYER, 21, "", "That.", 22, ""),
            (1, 22, "", "Fine.", 23, ""),
            (PLAYER, 23, "", "Farewell.", CLOSE, ""),
        ],
    );
    let (mut machine, _) = open("talks-on", module);
    // Without a talk there is nothing that could go on, later on neither.
    call(&mut machine, "on");
    call(&mut machine, "ask");
    machine.step(16.0);
    assert_eq!(said(&machine).0, "Wait.");
    call(&mut machine, "on");
    machine.step(16.0);
    assert_eq!(said(&machine), ("Choose.", vec!["This.", "That."]));
    machine.step(16.0);
    assert_eq!(said(&machine).0, "Choose.");
    // Here the player has to choose. What was asked for waits until he has.
    call(&mut machine, "on");
    machine.step(16.0);
    assert_eq!(said(&machine).0, "Choose.");
    machine.answer(0);
    machine.step(16.0);
    assert!(machine.state.campaign.shown.talk.is_none());
}

#[test]
fn a_talk_goes_from_line_to_line() {
    let module = Module::default()
        .script("ask", "start_map_conversation trp_1 7")
        .script("fails", "eq 1 0")
        .script("who", "store_conversation_troop $with\nstore_conversation_agent $agent\nstr_store_troop_name s1 $with")
        .script("says_yes", "assign $yes 1\nadd_troop_note_from_dialog trp_1 0 0")
        .script("notes", "add_troop_note_from_dialog trp_1 1 0\nstr_store_string s1 \"changed\"")
        .script("third", "set_conversation_speaker_troop trp_2");
    let module = lines(
        module,
        &[
            (ANYONE, TRIGGERED, "fails", "never", CLOSE, ""),
            // Of a troop that is not the partner.
            (2, TRIGGERED, "", "wrong", CLOSE, ""),
            (1, TRIGGERED, "who", "I am {s1}.", 20, "notes"),
            (PLAYER, 20, "", "Yes.", 21, "says_yes"),
            (PLAYER, 20, "fails", "Maybe.", 21, ""),
            (PLAYER, 20, "", "No.", CLOSE, ""),
            // It is not shown.
            (ANYONE | 0x4_0000, 21, "", "hidden", 22, ""),
            (ANYONE | 3 << 20, 22, "", "And I?", 23, ""),
            (ANYONE, 23, "", "Be quiet.", 24, "third"),
            (ANYONE, 24, "", "Farewell.", CLOSE, ""),
        ],
    );
    let (mut machine, global) = open("talks", module);
    call(&mut machine, "ask");
    assert_eq!(said(&machine), ("I am lady Man.", vec!["Yes.", "No."]));
    assert_eq!((global(&machine, "$with"), global(&machine, "$agent")), (1, -1));
    assert_eq!((talk(&machine).dna, talk(&machine).on_map), (7, true));
    assert!(!machine.proceed() && !machine.answer(2));
    assert!(machine.answer(0));
    // Nothing to say, so a click goes on.
    assert_eq!((said(&machine), talk(&machine).speaker.troop), (("And I?", vec![]), 3));
    assert!(machine.proceed());
    assert_eq!((said(&machine).0, talk(&machine).speaker.troop), ("Be quiet.", 2));
    assert!(machine.proceed());
    assert_eq!((said(&machine).0, talk(&machine).speaker.troop), ("Farewell.", 1));
    assert!(talk(&machine).is_ending() && machine.proceed());
    assert!(machine.state.campaign.shown.talk.is_none() && !machine.proceed());
    assert_eq!(global(&machine, "$yes"), 1);
    let note =
        |number| machine.state.campaign.notes.get(About::Troop, 1, number).unwrap().text.clone();
    assert_eq!([note(0), note(1)], ["Yes.", "I am lady Man."]);
    assert_eq!(machine.mistakes().count(), 0);
}

#[test]
fn whoever_talks_in_the_window_of_the_party_looks_like_the_first_one_of_his_stack() {
    let module = Module::default().script(
        "looks",
        "party_stack_get_troop_dna $member 0 1\nparty_prisoner_stack_get_troop_dna $prisoner 0 0",
    );
    // The states for a talk with a member and with a prisoner.
    let says = [(ANYONE, 13, "", "Yes?", CLOSE, ""), (ANYONE, 14, "", "No.", CLOSE, "")];
    let (mut machine, global) = open("talks-party", lines(module, &says));
    let row = |troop: i64| openwarband_script::Stack { troop, count: 2, ..Default::default() };
    machine.state.campaign.parties[0].members = vec![row(0), row(2)];
    machine.state.campaign.parties[0].prisoners = vec![row(3)];
    call(&mut machine, "looks");
    for (name, row, global_name) in
        [("talk_with_member", 1, "$member"), ("talk_with_prisoner", 0, "$prisoner")]
    {
        machine.manage(name, &[0, row]).unwrap();
        let (found, wanted) = (talk(&machine).dna, global(&machine, global_name));
        assert!(wanted != 0 && found == wanted, "{name}: {found} and {wanted}");
        assert!(machine.proceed());
    }
}

#[test]
fn some_answers_are_there_for_every_party_or_troop() {
    let module = Module::default()
        .script("ask", "start_map_conversation trp_1 0 1 0")
        .script("troops", "store_repeat_object :t\nge :t 2\nstr_store_troop_name s1 :t")
        .script("parties", "store_repeat_object :p\nparty_is_active :p\nstr_store_party_name s1 :p")
        .script("chosen", "store_repeat_object $chosen");
    let module = lines(
        module,
        &[
            (ANYONE, START, "", "Whom?", 20, ""),
            (PLAYER | 0x3000, 20, "troops", "{s1}", CLOSE, "chosen"),
            (PLAYER | 0x2000, 20, "parties", "{s1}", CLOSE, ""),
        ],
    );
    let (mut machine, global) = open("repeats", module);
    call(&mut machine, "ask");
    let (_, answers) = said(&machine);
    let wanted =
        ["recruit Man", "veteran Man", "main Party", "far Party", "near Party", "nearer Party"];
    assert_eq!(answers, wanted);
    machine.answer(1);
    assert_eq!(global(&machine, "$chosen"), 3);
    assert!(machine.state.campaign.shown.talk.is_none());
}

#[test]
fn a_party_is_met_and_talked_to_over_a_menu() {
    let module = Module::default()
        .script("game_event_party_encounter", "store_script_param $met 1\nstore_script_param $other 2\nset_encountered_party p_5\nstore_encountered_party $now\njump_to_menu 0")
        .script("meet", "start_encounter p_3")
        .script("opens", "val_add $opened 1\ntry_begin\neq $leave 1\nleave_encounter\nchange_screen_return\ntry_end")
        .script("ask", "change_screen_map_conversation trp_1")
        .script("leaves", "assign $leave 1")
        .script("both", "jump_to_menu 0\nstart_encounter p_3\nstart_map_conversation trp_1");
    let module = menus(module, &[("met", "You meet somebody.", "opens", &[("Talk", "", "ask")])]);
    let module = lines(
        module,
        &[
            (1 | 0x2_0000, START, "", "We are merry.", 20, ""),
            (ANYONE, START, "", "Who are you?", 20, ""),
            (PLAYER, 20, "", "Farewell.", CLOSE, "leaves"),
            (ANYONE, TRIGGERED, "", "First me.", CLOSE, ""),
        ],
    );
    let (mut machine, global) = open("meets", module);
    // One of the band that some lines are for.
    machine.call("spawn_around_party", &[1, 1].map(openwarband_script::Handed::Number)).unwrap();
    call(&mut machine, "meet");
    assert_eq!(["$met", "$other", "$now"].map(|name| global(&machine, name)), [3, -1, 5]);
    assert_eq!(menu(&machine).1, "You meet somebody.");
    machine.choose(0);
    assert_eq!(said(&machine), ("We are merry.", vec!["Farewell."]));
    // The menu lies below, and cannot be used meanwhile.
    assert!(!machine.choose(0));
    machine.answer(0);
    assert_eq!(global(&machine, "$opened"), 2);
    assert!(!machine.waits_for_player());
    assert_eq!(machine.state.campaign.shown.met.party, -1);
    // The talk comes first, then the party, and then the menu.
    machine.state.globals.fill(0);
    call(&mut machine, "both");
    assert_eq!((said(&machine).0, global(&machine, "$met")), ("First me.", 0));
    machine.proceed();
    assert_eq!((menu(&machine).0, global(&machine, "$met")), (0, 3));
}

#[test]
fn a_talk_that_nobody_goes_on_with_ends() {
    let module = Module::default()
        .script("ask", "start_map_conversation trp_1 0 1 40")
        .script("ask_other", "start_map_conversation trp_1 0 1 41");
    let module = lines(
        module,
        &[(ANYONE, 40, "", "Well...", 99, ""), (ANYONE | 0x4_0000, 41, "", "", 41, "")],
    );
    let (mut machine, _) = open("stuck", module);
    call(&mut machine, "ask");
    assert!(machine.proceed());
    call(&mut machine, "ask_other");
    assert!(machine.state.campaign.shown.talk.is_none());
    let mistakes: Vec<_> = machine.mistakes().map(|mistake| mistake.why.en.as_str()).collect();
    let wanted = [
        "nobody has a line for state 99 of this talk",
        "the lines of this talk follow each other without an end",
    ];
    assert_eq!(mistakes, wanted);
}

#[test]
fn scripts_make_menus_of_their_own() {
    // The first script of a module stands for none.
    let module = Module::default()
        .script("first", "assign $menu -1")
        .script("opens", "store_script_param $menu 1\nstore_script_param $value 2")
        .script("holds", "store_script_param :v 2\nneq :v 3")
        .script("chosen", "store_script_param $menu 1\nstore_script_param $chosen 2")
        .script("make", "menu_create_new $new \"Made {reg1}\" \"pic\" 16 script_opens 55\nmenu_add_item $new \"one\" script_holds script_chosen 2\nmenu_add_item $new \"two\" script_holds script_chosen 3\nmenu_add_item $new \"three\" -1 script_chosen 4\nmenu_add_item 0 \"more\" -1 script_chosen 9\njump_to_menu $new")
        .script("home", "jump_to_menu 0")
        .script("clear", "menu_clear_generated\nmenu_clear_items 0\njump_to_menu 0\nmenu_add_item $new \"lost\"");
    let module = menus(module, &[("home", "home", "", &[("own", "", "")])]);
    let (mut machine, global) = open("made", module);
    call(&mut machine, "make");
    assert_eq!(menu(&machine), (1, "Made 0", vec!["one", "three"]));
    assert_eq!((global(&machine, "$menu"), global(&machine, "$value")), (1, 55));
    machine.choose(1);
    assert_eq!(global(&machine, "$chosen"), 4);
    call(&mut machine, "home");
    assert_eq!(menu(&machine), (0, "home", vec!["own", "more"]));
    // They stay until the module is closed, and not with a saved game.
    let file = machine.save();
    call(&mut machine, "clear");
    assert_eq!(menu(&machine), (0, "home", vec![]));
    assert_eq!(machine.mistakes().count(), 1);
    machine.load(&file).unwrap();
    call(&mut machine, "home");
    assert_eq!(menu(&machine), (0, "home", vec![]));
}

#[test]
fn a_party_has_room_for_so_many() {
    let module = Module::default()
        .script("game_get_party_companion_limit", "set_trigger_result 3")
        .script("game_get_party_prisoner_limit", "set_trigger_result 0")
        .script("test", "assign $a 1\ntry_begin\nhero_can_join\nval_add $a 10\ntry_end\ntry_begin\nhero_can_join_as_prisoner\nval_add $a 100\ntry_end\ntry_begin\ntroops_can_join 2\nval_add $a 1000\ntry_end\ntry_begin\ntroops_can_join 3\nval_add $a 10000\ntry_end");
    let (mut machine, global) = open("room", module);
    let part = machine.program().named("test").unwrap();
    assert!(machine.run(part, &[]));
    // One is there already.
    assert_eq!(global(&machine, "$a"), 1011);
}

/// A menu that begins a talk whenever it opens, and a talk that is over at once.
#[test]
fn menus_and_talks_that_open_each_other_come_to_an_end() {
    let module = Module::default().script("asks", "start_map_conversation trp_1");
    let module = menus(module, &[("a", "a", "asks", &[])]);
    let module = lines(module, &[(ANYONE | 0x4_0000, TRIGGERED, "", "", CLOSE, "")]);
    let (mut machine, _) = open("circle", module);
    machine.begin();
    let mistakes: Vec<_> = machine.mistakes().map(|mistake| mistake.why.en.as_str()).collect();
    assert_eq!(mistakes, ["menus and talks lead to each other without an end"]);
}

#[test]
fn answers_and_choices_take_only_so_much_memory() {
    let module = Module::default()
        .script("ask", "start_map_conversation trp_1")
        .script("long", "str_store_string s1 \"0123456789abcdef\"\ntry_for_range :i 0 16\nstr_store_string s1 \"{s1}{s1}\"\ntry_end")
        .script("make", "try_for_range :i 0 600\nmenu_add_item 0 \"{!}{s1}\"\ntry_end\njump_to_menu 0");
    let module = menus(module, &[("a", "a", "", &[])]);
    let module = lines(
        module,
        &[
            (ANYONE, TRIGGERED, "long", "{s1}", 20, ""),
            (PLAYER | 0x5000, 20, "", "{s1}{s1}", CLOSE, ""),
        ],
    );
    let (mut machine, _) = open("many", module);
    call(&mut machine, "ask");
    // Each has one page, and all of them have 4 MB.
    let answers = &talk(&machine).answers;
    assert_eq!((answers.len(), answers[0].text.len()), (256, 1 << 14));
    assert!(answers.iter().all(|answer| answer.text.capacity() == 1 << 14));
    machine.answer(0);
    call(&mut machine, "make");
    let choices = &machine.state.campaign.shown.menu.as_ref().unwrap().choices;
    assert_eq!(choices.len(), 257);
    assert_eq!(machine.mistakes().count(), 1);
}

#[test]
fn menus_of_scripts_have_a_limit_together_and_give_room_back() {
    let long = "str_store_string s1 \"0123456789abcdef\"\ntry_for_range :i 0 10\nstr_store_string s1 \"{s1}{s1}\"\ntry_end\n";
    let add = "try_for_range :i 0 500\nmenu_add_item 0 s1\ntry_end\n";
    let module = Module::default()
        .script("fits", &format!("{long}try_for_range :j 0 10\n{add}menu_clear_items 0\nmenu_create_new :new s1\nmenu_clear_generated\ntry_end\n{add}"))
        .script("new", "menu_create_new $new s1\ntry_for_range :i 0 1000\nmenu_add_item $new s1\ntry_end");
    let module = menus(module, &[("a", "a", "", &[])]);
    let (mut machine, _) = open("limit", module);
    call(&mut machine, "fits");
    // What is loaded is counted as well.
    let file = machine.save();
    machine.load(&file).unwrap();
    let new = machine.program().named("new").unwrap();
    assert!(!machine.run(new, &[]));
    assert_eq!(
        machine.stopped().unwrap().why.en,
        "the menus that scripts have made take more than 16 MB"
    );
}

#[test]
fn clearing_menus_costs_what_is_cleared() {
    let module = Module::default()
        .script("fill", "try_for_range :i 0 1000\nmenu_create_new :new \"x\"\nmenu_add_item :new \"y\"\ntry_end\nmenu_create_new $new \"x\"")
        // As much is added as is taken away, so it can go on for ever.
        .script("again", "try_for_range :i 0 200000\nmenu_add_item $new \"y\"\nmenu_clear_items $new\ntry_end");
    let module = menus(module, &[("a", "a", "", &[])]);
    let (mut machine, _) = open("clears", module);
    call(&mut machine, "fill");
    let begun = std::time::Instant::now();
    call(&mut machine, "again");
    // Looking at all thousand menus each time would take minutes.
    assert!(begun.elapsed().as_secs() < 10, "{:?}", begun.elapsed());
}
