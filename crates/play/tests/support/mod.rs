//! Folders with plugins that tests write themselves.

use openwarband_play::{Host, Input, Key, Language, Options, Play, Problem, STACK, Status, Ticks};
use std::path::{Path, PathBuf};

/// A folder of its own for each test.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("openwarband-{name}-{}", std::process::id()));
        // What an earlier process with the same number has left.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn write(&self, path: &str, text: &str) -> &Self {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        self
    }

    pub fn options(&self) -> Options {
        Options { folders: vec![self.0.clone()], ..Options::default() }
    }

    pub fn host(&self) -> Host {
        Host::new(self.options()).unwrap()
    }

    pub fn play(&self) -> Play {
        Play::new(self.host())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs a test with the stack that scripts may need.
pub fn deep(test: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(test).unwrap();
    if let Err(panic) = thread.join() {
        std::panic::resume_unwind(panic);
    }
}

pub fn steps(play: &mut Play, count: u64) {
    for _ in 0..count {
        play.frame(Ticks::STEP);
    }
}

/// The lines that plugins wrote.
pub fn log(play: &mut Play) -> Vec<String> {
    play.plugins.log().into_iter().map(|line| line.text).collect()
}

pub fn status<'a>(host: &'a Host, id: &str) -> &'a Status {
    host.plugins().find(|p| p.id == id).unwrap_or_else(|| panic!("no plugin {id}")).status
}

#[track_caller]
pub fn no_problems(play: &mut Play) {
    let problems = play.plugins.problems();
    assert!(problems.is_empty(), "{}", texts(&problems));
}

pub fn texts(problems: &[Problem]) -> String {
    problems.iter().map(Problem::to_string).collect::<Vec<_>>().join("\n")
}

pub fn key(name: &str) -> Key {
    Key::named(name).unwrap()
}

pub fn tap(input: &mut Input, name: &str, at: f64, held: f64) {
    input.press(key(name), Ticks::from_seconds(at));
    input.release(key(name), Ticks::from_seconds(at + held));
}

/// Copies a folder, for plugins that take files from somewhere else.
pub fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.is_dir() { copy(&from, &to) } else { _ = std::fs::copy(&from, &to).unwrap() }
    }
}

/// The man of blocks and how he moves.
pub const FIGURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/figure");

/// Level ground, and the man of blocks in the folder of the plugin `test`.
pub fn with_man(name: &str, main: &str) -> Folder {
    let folder = Folder::new(name);
    copy(Path::new(FIGURE), &folder.0.join("test/man"));
    let ground =
        "plugin.scene.add_shape({ -40,-40,0, 40,-40,0, 40,40,0, -40,-40,0, 40,40,0, -40,40,0 })\n";
    folder
        .write("test/plugin.lua", "return { id = 'test', version = '1' }")
        .write("test/main.lua", &format!("{ground}{main}"));
    folder
}

/// What a plugin can get wrong about people. Each of them is logged.
pub const WRONG_NAMES: &str = r#"
local man = plugin.person("man/man.lua", 0, 0, 0, 0)
local gone = plugin.person("man/man.lua", 5, 0, 0, 0)
gone:remove()
local tries = {
    function() man:set("sped", 1) end,
    function() man:send("atack") end,
    function() man:can("jump") end,
    function() man:state(nil, "legs") end,
    function() man:bone("hed") end,
    function() man:set("alive", 1) end,
    function() man:set("speed", true) end,
    function() man:send("struck", { x = 1, pusch = 3 }) end,
    function() plugin.person("man/man.lua", 0, 0, 0, 0, { size = 2 }) end,
    function() plugin.person("man/nobody.lua", 0, 0, 0, 0) end,
    function() plugin.scene.people(0, 0, 0, 1, 0, 0, 0, { except = {} , into = man }) end,
    function() gone:place() end,
    function() gone:set("speed", 1) end,
    function() plugin.sound({}) end,
}
for _, try in ipairs(tries) do
    local _, why = pcall(try)
    plugin.log(why)
end
"#;

/// Runs a plugin that logs what is wrong, and looks for some words in every line of it.
#[track_caller]
pub fn says(name: &str, main: &str, language: Language, wanted: &[&str]) {
    let folder = with_man(name, main);
    let options = Options { language, ..folder.options() };
    let mut play = Play::new(Host::new(options).unwrap());
    no_problems(&mut play);
    let log = log(&mut play);
    assert_eq!(log.len(), wanted.len(), "{log:#?}");
    for (said, wanted) in log.iter().zip(wanted) {
        assert!(said.contains(wanted), "{said}\n  has no: {wanted}");
    }
}
