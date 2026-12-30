//! A small module and plugins over it, in a folder of their own.

#![allow(dead_code, reason = "each test file uses some of it")]

use openwarband_layers::{Found, Laid, Order, lay};
use openwarband_module::{Folder, Layers, Row, Table};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

/// As the compiler of the public module system writes them.
const MODULE: &[(&str, &str)] = &[
    (
        "item_kinds1.txt",
        "itemsfile version 3
3
 itm_no_item INVALID_ITEM INVALID_ITEM 1  invalid_item 0  3 9223372457033236481 90 0 1.500000 100 0 0 0 0 0 99 0 100 0 256 280
 0
0

 itm_sword Long_Sword Long_Sword 2  sword_a 0  scab_a 3458764513820540928  8454145 9223635954727845903 243 700 1.500000 100 0 0 0 9 0 99 0 100 0 278 285
 0
1
-50.000000  1 1 1 936748722493063168 

 itm_bread Bread Bread 1  bread_a 0  590080 0 160 0 30.000000 110 100 0 0 0 0 0 0 0 80 0 0
 1
 1
0

",
    ),
    (
        "troops.txt",
        "troopsfile version 2
3 
trp_player Player Player 0 16 0 0 1 0 0
  1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 
  4 4 4 4 1
 15 15 15 15 15 15 15
0 0 0 0 0 0 
  0 0 0 0 0 0 0 0 
trp_recruit Recruit Recruits 0 0 0 0 1 2 0
  1 0 2 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 
  6 6 4 4 4
 60 60 60 60 60 60 60
131072 0 0 0 0 1 
  1 2 3 4 5 6 7 9223372036854775810 
trp_knight Knight Knights 0 5242880 0 0 1 0 0
  1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 -1 0 
  12 9 7 7 25
 150 150 150 150 150 150 150
131072 0 0 0 0 0 
  0 0 0 0 0 0 0 0 
",
    ),
    (
        "factions.txt",
        "factionsfile version 1
2
fac_no_faction No_Faction 0 11184810 
 0.000000  0.000000 
0 fac_commoners Commoners 0 11184810 
 0.000000  0.100000 
0 ",
    ),
    (
        "skills.txt",
        "18
skl_trade Trade 3 10 Trade_skill
skl_leadership Leadership 3 10 Leads
skl_c C 0 10 C
skl_d D 0 10 D
skl_e E 0 10 E
skl_f F 0 10 F
skl_g G 0 10 G
skl_h H 0 10 H
skl_i I 0 10 I
skl_j J 0 10 J
skl_k K 0 10 K
skl_l L 0 10 L
skl_m M 0 10 M
skl_n N 0 10 N
skl_o O 0 10 O
skl_p P 0 10 P
skl_riding Riding 1 10 Rides
skl_athletics Athletics 1 10 Runs
",
    ),
    (
        "scripts.txt",
        "scriptsfile version 1
2
game_start -1
 2 1505 2 360287970189639680 100 2133 2 1224979098644774912 1 
gold -1
 3 23 2 1224979098644774912 1 30 2 1224979098644774912 1 1106 1 1585267068834414592 
",
    ),
    ("strings.txt", "stringsfile version 1\n2\nstr_no_string NO_STRING!\nstr_yes Yes.\n"),
    ("quick_strings.txt", "1\nqstr_Hello_there Hello_there\n"),
    ("variables.txt", "g_talk\ng_day\n"),
    ("variable_uses.txt", "1\n0\n"),
    ("dialog_states.txt", "start\nparty_encounter\nclose_window\nmember_chat\n"),
    (
        "conversation.txt",
        "dialogsfile version 2
2
dlga_start:member_chat 4095 0  0 Yes?  3  0 NO_VOICEOVER 
dlga_member_chat:close_window 69631 3  0 Never_mind.  2  0 NO_VOICEOVER 
",
    ),
    (
        "menus.txt",
        "menusfile version 1
 1
menu_camp 0 You_rest. none 0 2
 mno_go  0  Go_on.  1 2060 1 1 . mno_leave  0  Leave.  0  . 
",
    ),
    (
        "simple_triggers.txt",
        "simple_triggers_file version 1
3
24.000000  1 1 1 936748722493063169 
24.000000  1 1106 1 1585267068834414592 
1.000000  0 
",
    ),
    ("triggers.txt", "triggersfile version 1\n1\n1.000000 0.000000 0.000000  0  0 \n"),
    (
        "party_templates.txt",
        "partytemplatesfile version 1
2
pt_none none 0 0 0 0 -1 -1 -1 -1 -1 -1 
pt_looters Looters 3 0 1 137 1 3 45 0 -1 -1 -1 -1 -1 
",
    ),
    (
        "parties.txt",
        "partiesfile version 1
1 1
 1 0 0 p_main_party Main_Party 0 0 0 1 0 0 0 0 0 17.000000 52.500000 17.000000 52.500000 17.000000 52.500000 0.0 1 0 1 0 0 
0.000000
",
    ),
    ("sounds.txt", "soundsfile version 3\n1\n clang.ogg 0\n1\nsnd_clang 0 1 0 0 \n"),
    ("module.ini", "module_name = Small\nload_resource = weapons\nload_mod_resource = mine\nhas_forced_particles = 0\n"),
];

pub struct Small {
    pub game: PathBuf,
}

impl Small {
    pub fn new(name: &str) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("openwarband-layers-{name}-{}-{count}", std::process::id());
        let small = Self { game: std::env::temp_dir().join(name) };
        for (file, text) in MODULE {
            small.write(&format!("Modules/Small/{file}"), text);
        }
        small
    }

    pub fn write(&self, path: &str, text: &str) {
        let path = self.game.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A plugin with nothing but changes.
    pub fn plugin(&self, id: &str, changes: &str) -> &Self {
        self.write(&format!("plugins/{id}/changes.lua"), changes);
        self
    }

    pub fn module(&self) -> PathBuf {
        self.game.join("Modules/Small")
    }

    pub fn lay(&self) -> Laid {
        self.lay_for(None)
    }

    pub fn lay_for(&self, saved: Option<&Layers>) -> Laid {
        let found = Found::within(&[self.game.join("plugins")], &[]);
        let (order, mut refused) = found.sorted(&Order::default(), "Small");
        let mut laid = lay(&Folder::new(self.module()), &found, &order, saved).unwrap();
        laid.refused.append(&mut refused);
        laid
    }

    /// What is wrong with the only plugin.
    pub fn wrong(&self, changes: &str) -> String {
        let laid = self.plugin("wrong", changes).lay();
        let problem = laid.refused.get("wrong").unwrap_or_else(|| panic!("nothing: {changes}"));
        assert_eq!(laid.folder.over().count(), 0, "{changes}");
        problem.to_string()
    }

    /// All files of the module, to see that none has changed.
    pub fn bytes(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files: Vec<_> = fs::read_dir(self.module())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .map(|path| (path.clone(), fs::read(path).unwrap()))
            .collect();
        files.sort();
        files
    }
}

impl Drop for Small {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.game);
    }
}

pub fn table(laid: &Laid, file: &str) -> Table {
    laid.folder.table(file).unwrap_or_else(|problem| panic!("{problem}"))
}

pub fn row(laid: &Laid, file: &str, list: &str, id: &str) -> Row {
    let table = table(laid, file);
    let found = table.rows(list).iter().find(|row| row.text("id").is_some_and(|own| own.is(id)));
    found.unwrap_or_else(|| panic!("no {id}")).clone()
}

pub fn ids(laid: &Laid, file: &str, list: &str) -> Vec<String> {
    let table = table(laid, file);
    table.rows(list).iter().map(|row| row.text("id").unwrap().show().into_owned()).collect()
}

/// Operations with their codes and values.
pub fn operations(row: &Row, field: &str) -> Vec<(u32, Vec<i64>)> {
    row.block(field).unwrap().iter().map(|(code, values)| (code, values.to_vec())).collect()
}

pub fn exists(path: &Path) -> bool {
    path.exists()
}
