//! What scripts hear of missiles.

use crate::{
    agents::{field, rules},
    campaign::open,
    support::Module,
};
use openwarband_mission::Level;

/// Items like those of [`rules`], where the arrows have triggers for their beginning, for their end in water, and
/// another one.
pub fn arrows(module: Module, more: &str, script: &str) -> Module {
    let (more, script) = (more.to_owned(), script.to_owned());
    module.file("item_kinds1.txt", move |module| {
        let item = |n: usize| {
            let triggers = match n {
                4 => {
                    let [begins, dives] = ["begins", "dives"].map(|name| module.operations(name));
                    let more = format!("{more} {}", module.operations(&script));
                    format!("3\n-101.0 {begins}\n-104.0 {dives}\n{more}\n")
                }
                _ => "0\n".into(),
            };
            format!(" itm_{n} Thing Things 1 thing 0 5 0 100 0 1.0 100 0 0 0 0 0 0 0 0 30 257 0 \n 0\n{triggers}\n")
        };
        format!("itemsfile version 3\n8\n{}", (0..8).map(item).collect::<String>())
    })
}

#[test]
fn a_module_hears_of_each_shot_and_of_each_missile_that_falls_into_the_water() {
    let kept = |place: &str, count: usize| -> String {
        let keep = |n: usize| format!("store_script_param $x {n}\nassign ${place}{n} $x\n");
        (1..=count).map(keep).collect()
    };
    let told = |place: &str| -> String {
        let keep = |n: usize| format!("store_trigger_param_{n} ${place}{n}\n");
        (1..=3).map(keep).collect()
    };
    let module = Module::default()
        .script(
            "go",
            "set_fixed_point_multiplier 100
             init_position pos5
             position_set_z pos5 200
             add_missile 1 pos5 3000 itm_3 1 itm_4 2
             missile_is_valid 0
             neg|missile_is_valid 1
             missile_get_cur_position pos6 0
             position_get_z reg7 pos6",
        )
        .script("game_missile_launch", &kept("shot", 4))
        .script(
            "game_missile_dives_into_water",
            &format!(
                "{}set_fixed_point_multiplier 100\nposition_get_z $deep pos1",
                kept("dive", 6)
            ),
        )
        .script("begins", &told("begins"))
        .script("dives", &told("dives"));
    let (mut machine, global) = open("shots", arrows(module, "-52.0", ""));
    let mut mission = field(rules());
    mission.water = 1.0;
    machine.mission = Some(Box::new(mission));
    let go = machine.program().named("go").unwrap();
    assert!(machine.run(go, &[]));
    assert_eq!(machine.state.registers[7], 200);
    for _ in 0..60 {
        assert!(machine.go_on(&Level));
    }
    let of = |name: &str, count: usize| -> Vec<i64> {
        (1..=count).map(|n| global(&machine, &format!("${name}{n}"))).collect()
    };
    assert_eq!(of("shot", 4), [1, 3, 3, 4]);
    // The arrow, the bow, who has shot it, both modifiers and its number.
    assert_eq!((of("dive", 6), global(&machine, "$deep")), (vec![4, 3, 1, 2, 1, 0], 100));
    assert_eq!((of("begins", 3), of("dives", 3)), (vec![1, 3, 1], vec![1, 3, 1]));
    // It has flown on below the water.
    assert!(machine.mission.as_ref().unwrap().missiles[0].lies);
}
