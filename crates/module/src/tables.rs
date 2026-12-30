//! The tables that a module has, and the layout of each.
//!
//! What the fields are called follows the public module system, whose compiler writes these files. Where a
//! table is written differently by other tools that authors use, it has a second layout.

use crate::{
    layout::{Part, parse},
    table::{Result, Table},
};
use openwarband_table::Problem;
use openwarband_words::say;
use std::sync::LazyLock;

/// Every table by the name of its file, with its layouts.
#[rustfmt::skip]
const TABLES: &[(&str, &[&str])] = &[
    ("actions.txt", &["{#actions}
[actions: {id$} {flags} {master_flags}  {#parts}
[parts:  {seconds~} {clip$} {first} {last} {flags} {sound} {x~} {y~} {z~} (x~6? ){blend~} 
]]", "{#actions}
[actions: {id$} {flags} {master_flags}  {#parts}
[parts:  {seconds~} {clip$} {first} {last} {flags} {sound} {x~} {y~} {z~} {blend~} 
]]", "{#actions}
[actions: {id$} {flags}  {#parts}
[parts:  {seconds~} {clip$} {first} {last} {flags} {sound} {x~} {y~} {z~}  {blend~} 
]]"]),
    ("conversation.txt", &["dialogsfile version 2
{#lines}
[lines:{id$} {speaker} {state} {if!}{text$}  {next_state} {do!}{voice$} 
]", "dialogsfile version 1
{#lines}
[lines:{id$} {speaker} {state} {if!}{text$}  {next_state} {do!}
]"]),
    ("dialog_states.txt", &["[states=*:{name$$}
]"]),
    ("factions.txt", &["factionsfile version 1
{#factions}
[factions:{id$} {name$} {flags} {color} 
[relations=#factions: {relation~} ]
{#ranks} [ranks: {name$} ]]"]),
    ("info_pages.txt", &["infopagesfile version 1
{#pages}
[pages:{id$} {title$} {text$$}
]"]),
    ("item_kinds1.txt", &["itemsfile version 3
{#items}
[items: {id$} {name$} {plural$} {#meshes} [meshes: {mesh$} {flags} ] {flags} {capabilities} {value} {modifiers} {weight~} {abundance} {head_armor} {body_armor} {leg_armor} {difficulty} {hit_points} {speed} {missile_speed} {length} {ammo} {thrust} {swing}
 {#factions}
(#factions>0?[factions: {faction}]
){#triggers}
[triggers:{interval~} {do!}
]
]", "itemsfile version 2
{#items}
[items: {id$} {name$} {plural$} {#meshes} [meshes: {mesh$} {flags} ] {flags} {capabilities} {value} {modifiers} {weight~} {abundance} {head_armor} {body_armor} {leg_armor} {difficulty} {hit_points} {speed} {missile_speed} {length} {ammo} {thrust} {swing}
{#triggers}
[triggers:{interval~} {do!}
]
]"]),
    ("map.txt", &["{#vertices}
[vertices:{x~} {y~} {z~}
]{#faces}
[faces:{terrain} {unknown} {#corners}[corners: {vertex}]
]", "{#vertices}
[vertices:{x~} {y~} {z~} 
]{#faces}
[faces:  {terrain} {unknown}  {#corners} [corners: {vertex} ]
]", "{#vertices}
[vertices:{x~} {y~} {z~}
]{#faces}
[faces:  {terrain} {unknown}  {#corners}[corners:  {vertex}]
]"]),
    ("map_icons.txt", &["map_icons_file version 1
{#icons}
[icons:{id$} {flags} {mesh$} {scale~} {sound} {x~} {y~} {z~} {#triggers}
[triggers:{interval~} {do!}
]

]"]),
    ("menus.txt", &["menusfile version 1
 {#menus}
[menus:{id$} {flags} {text$} {mesh$}{do!}{#options}
[options: {id$} {if!} {text$} {do!} {door$} ]
]"]),
    ("meshes.txt", &["{#meshes}
[meshes:{id$} {flags} {mesh$} {x~} {y~} {z~} {turn_x~} {turn_y~} {turn_z~} {scale_x~} {scale_y~} {scale_z~}
]"]),
    ("mission_templates.txt", &["missionsfile version 1
 {#templates}
[templates:{id$} {name$} {flags}  {kind}
{text$} 

{#entries} [entries:{entry} {flags} {override} {ai} {count} {#items}  [items:{item} ]
]{#triggers}
[triggers:{check~} {delay~} {rearm~} {if!}{do!}
]

]"]),
    ("music.txt", &["{#tracks}
[tracks:{file$} {flags} {until}
]"]),
    ("particle_systems.txt", &["particle_systemsfile version 1
{#systems}
[systems:{id$} {flags} {mesh$}  {rate} {life~} {damping~} {gravity~} {turbulence_size~} {turbulence~} 
[keys=5:{first_time~} {first~}   {second_time~} {second~}
]{box_x~} {box_y~} {box_z~}   {speed_x~} {speed_y~} {speed_z~}   {randomness~} 
{spin~} {spin_damping~} 
]"]),
    ("parties.txt", &["partiesfile version 1
{#parties} {last_number}
[parties: {active} {number} {same_number} {id$} {name$} {flags} {menu} {template} {faction} {personality} {same_personality} {behavior} {target} {same_target} {target_x~} {target_y~} {same_target_x~} {same_target_y~} {x~} {y~} {unknown~} {#members} [members:{troop} {count} {wounded} {flags} ]
{bearing~}
]"]),
    ("party_templates.txt", &["partytemplatesfile version 1
{#templates}
[templates:{id$} {name$} {flags} {menu} {faction} {personality} [members=6:{troop} (troop>=0?{least} {most} {flags} )]
]"]),
    ("postfx.txt", &["postfx_paramsfile version 1
{#effects}
[effects:{id$} {flags} {tone_map}  {hdr_range~} {hdr_exposure~} {luminance_average~} {luminance_most~}  {bright_limit~} {bright_power~} {blur_strength~} {blur_amount~}  {ambient~} {sun~} {specular~} {reserved~}
]"]),
    ("presentations.txt", &["presentationsfile version 1
 {#presentations}
[presentations:{id$} {flags} {mesh} {#triggers}
[triggers:{interval~} {do!}
]

]"]),
    ("quests.txt", &["questsfile version 1
{#quests}
[quests:{id$} {title$} {flags} {text$} 
]"]),
    ("quick_strings.txt", &["{#strings}
[strings:{id$} {text$$}
]"]),
    ("scene_props.txt", &["scene_propsfile version 1
 {#props}
[props:{id$} {flags} {hit_points} {mesh$} {body$} {#triggers}
[triggers:{interval~} {do!}
]

]"]),
    ("scenes.txt", &["scenesfile version 1
 {#scenes}
[scenes:{id$} {name$} {flags} {mesh$} {body$} {low_x~} {low_y~} {high_x~} {high_y~} {water~} {terrain$} 
  {#passages} [passages: {scene} ]
  {#chests} [chests: {troop} ]
 {surroundings$} 
]"]),
    ("scripts.txt", &["scriptsfile version 1
{#scripts}
[scripts:{id$} {interval~}
{do!}
]"]),
    ("simple_triggers.txt", &["simple_triggers_file version 1
{#triggers}
[triggers:{interval~} {do!}
]"]),
    ("skills.txt", &["{#skills}
[skills:{id$} {name$} {flags} {most} {text$}
]"]),
    ("skins.txt", &["skins_file version 1
{#skins}
[skins:{id$} {flags}
 {body$} {calf$} {hand$}
 {head$} {#keys} [keys:{id$} {from} {to} {low~} {high~} {name$} ]
{#hairs}
[hairs: {mesh$} ]
 {#beards}
[beards:  {mesh$}
]
 {#hair_textures} [hair_textures: {texture$} ]
 {#beard_textures} [beard_textures: {texture$} ]
 {#faces} [faces: {texture$} {color} {#materials} {#colors} [materials: {material$} ][colors: {color} ]]
 {#voices} [voices: {kind} {sound$} ]
 {skeleton$} {scale~} 
{blood} {other_blood}
{#constraints}
[constraints:
{limit~} {side} {#keys} [keys: {weight~} {key}]]
]"]),
    ("sounds.txt", &["soundsfile version 3
{#files}
[files: {file$} {flags}
]{#sounds}
[sounds:{id$} {flags} {#choices} [choices:{file} {face} ]
]", "soundsfile version 2
{#files}
[files: {file$} {flags}
]{#sounds}
[sounds:{id$} {flags} {#choices} [choices:{file} ]
]"]),
    ("strings.txt", &["stringsfile version 1
{#strings}
[strings:{id$} {text$$}
]"]),
    ("tableau_materials.txt", &["{#tableaus}
[tableaus:{id$} {flags} {material$} {width} {height} {low_x} {low_y} {high_x} {high_y}{do!}
]"]),
    ("tag_uses.txt", &["[lines=*:{uses$$}
]"]),
    ("triggers.txt", &["triggersfile version 1
{#triggers}
[triggers:{check~} {delay~} {rearm~} {if!}{do!}
]"]),
    ("troops.txt", &["troopsfile version 2
{#troops} [troops:
{id$} {name$} {plural$} {image$} {flags} {scene} {reserved} {faction} {upgrade} {other_upgrade}
  [items=64:{item} {modifier} ]
  {strength} {agility} {intelligence} {charisma} {level}
[proficiencies=7: {points}]
[skills=6:{points} ]
  [faces=8:{key} ]
]", "troopsfile version 1
{#troops} [troops:
{id$} {name$} {plural$} {flags} {scene} {reserved} {faction} {upgrade} {other_upgrade}
  [items=64:{item} {modifier} ]
  {strength} {agility} {intelligence} {charisma} {level}
[proficiencies=7: {points}]
[skills=6:{points} ]
  [faces=8:{key} ]
]"]),
    ("variable_uses.txt", &["[variables=*:{uses}
]"]),
    ("variables.txt", &["[variables=*:{name$$}
]"]),
];

type Layouts = Vec<(&'static str, Vec<Vec<Part>>)>;

static LAYOUTS: LazyLock<Layouts> = LazyLock::new(|| {
    let layouts = |(file, texts): &(&'static str, &[&'static str])| {
        (*file, texts.iter().map(|text| parse(text)).collect())
    };
    TABLES.iter().map(layouts).collect()
});

/// The names of all files that are tables.
pub fn names() -> impl Iterator<Item = &'static str> {
    TABLES.iter().map(|(name, _)| *name)
}

/// The layout of a table as text, for people.
pub fn layout(file: &str) -> Option<&'static str> {
    TABLES.iter().find(|(name, _)| name.eq_ignore_ascii_case(file)).map(|(_, texts)| texts[0])
}

/// Reads the table with this name of a file.
pub fn read(file: &str, bytes: Vec<u8>) -> Result<Table> {
    let known = LAYOUTS.iter().find(|(name, _)| name.eq_ignore_ascii_case(file));
    let (_, layouts) = known.ok_or_else(|| {
        Problem::new(0, say!("no table of a module has this name", "模组没有叫这个名称的表"))
            .in_file(file)
    })?;
    // The one that says it best, spaces included.
    let mut best: Option<(usize, Table)> = None;
    let mut wrong: Option<Problem> = None;
    for layout in layouts {
        let table = match Table::read(layout, bytes.clone()) {
            Ok(table) => table,
            // The one that got furthest was meant.
            Err(problem) => {
                if wrong.as_ref().is_none_or(|other| problem.line > other.line) {
                    wrong = Some(problem);
                }
                continue;
            }
        };
        let found = table.differences()?;
        let off = found.words + found.spaces;
        if best.as_ref().is_none_or(|(least, _)| off < *least) {
            best = Some((off, table));
        }
        if off == 0 {
            break;
        }
    }
    match best {
        Some((_, table)) => Ok(table),
        None => Err(wrong.expect("every table has a layout").in_file(file)),
    }
}
