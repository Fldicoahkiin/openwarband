//! Whoever speaks Chinese is told in Chinese what is wrong with a plugin. The language holds for the
//! whole program, so this is one of its own, and every test in it speaks Chinese.

#[allow(dead_code)]
mod support;

use openwarband_play::{Host, Language, Options, Play, Recording};
use std::time::Duration;
use support::{Folder, WRONG_NAMES, deep, steps};

/// The first problem of a plugin with these files.
fn told(name: &str, files: &[(&str, &str)]) -> String {
    let folder = Folder::new(name);
    for (file, text) in files {
        folder.write(&format!("bad/{file}"), text);
    }
    let options = Options { step_limit: Duration::from_millis(100), ..folder.options() };
    let mut play = Play::new(Host::new(options).unwrap());
    steps(&mut play, 1);
    let problems = play.plugins.problems();
    problems.first().unwrap_or_else(|| panic!("nobody noticed {name}")).to_string()
}

#[test]
fn mistakes_are_told_in_chinese() {
    Language::Chinese.speak();
    deep(|| {
        let step = |body: &str| format!("plugin.on_step(function()\n{body}\nend)");
        let pose = "local body = plugin.body({ bones = { { name = 'hips' } } })\nbody:pose({ 0, 0, 0 / 0, 0, 0, 0, 1, 1, 1, 1 })";
        for (name, main, words) in [
            (
                "zh-loop",
                step("while true do end"),
                &["用时太长", "停不下来的循环", "从下一步接着运行"][..],
            ),
            (
                "zh-argument",
                step("plugin.scene.ground('x', 0, 0)"),
                &["x 要是数字，不能是文字 \"x\""],
            ),
            (
                "zh-pose",
                pose.to_owned(),
                &["values 的第 3 个数是 NaN", "第 1 根骨头 \"hips\"", "位置 z", "除以零"],
            ),
            ("zh-file", "plugin.sound('no.ogg')".to_owned(), &["插件的文件夹里没有 no.ogg"]),
            ("zh-option", "plugin.effect('a', { x = 1 })".to_owned(), &["插件的文件夹里没有"]),
            ("zh-nil", step("nothing()"), &["(a nil value)", "用之前有没有赋值"]),
            ("zh-require", "require('gone')".to_owned(), &["gone"]),
        ] {
            let text = told(name, &[("main.lua", main.as_str())]);
            println!("{text}\n");
            for word in words {
                assert!(text.contains(word), "{word} is not in: {text}");
            }
        }
        let manifest = "return { id = 'bad', version = 'one' }";
        let text = told("zh-manifest", &[("plugin.lua", manifest), ("main.lua", "")]);
        assert!(text.contains("要是用点隔开的数字"), "{text}");
        let damaged =
            r#"{"version": 1, "events": [{"step": 0, "at": 0, "key": "w", "down": true}]}"#;
        assert!(Recording::parse(damaged).unwrap_err().starts_with("第 1 个事件："));
    });
}

#[test]
fn wrong_names_of_people_are_told_in_chinese() {
    Language::Chinese.speak();
    deep(|| {
        let wanted = [
            r#"他的动画图里没有叫 "sped" 的数值，有的是 "speed", "given", "alive""#,
            r#"没有叫 "atack" 的事件，有的是 "attack", "bumped", "struck""#,
            r#"没有叫 "jump" 的事件"#,
            r#"没有叫 "legs" 的层，有的是 "upper""#,
            "他没有这根骨头：",
            "alive 只能是 true 或 false",
            "speed 要数字",
            "这里没有 blow.pusch",
            "这里没有 options.size",
            "man/nobody.lua",
            "options.into 要是一个列表",
            "这个人已经移除",
            "这个人已经移除",
            "files 有 0 个路径",
        ];
        support::says("zh-people", WRONG_NAMES, Language::Chinese, &wanted);
    });
}
