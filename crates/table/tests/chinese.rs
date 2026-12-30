//! What is wrong with a file, for somebody who reads Chinese. The language belongs to the whole program,
//! so this is a program of its own.

use openwarband_table::{Kind, Language, Problem, meant, parse};

#[test]
fn mistakes_are_told_in_chinese() {
    Language::Chinese.speak();
    let files = [
        "",
        "return { a = 1 } x",
        "return { a = }",
        "return { a }",
        "return { a = 1, a = 2 }",
        "return { a = 1",
        "return { a = \"x }",
        "return { a = \"\\q\" }",
        "return { a = [[x }",
        "return { a = 1x }",
        "return { a = 1 / 0 }",
        "return { a = 1 + {} }",
        "return { a = (1 }",
        "return { [1] = 2 }",
        "return { a = 1 b = 2 }",
    ];
    for file in files {
        let problem = parse(file).unwrap_err();
        let chinese = |line: &str| line.chars().any(|c| ('\u{4e00}'..'\u{9fff}').contains(&c));
        assert!(problem.to_string().lines().all(chinese), "{file}: {problem}");
        assert!(problem.to_string().starts_with("第 1 行："), "{file}: {problem}");
    }
    assert_eq!(meant("wlak", ["walk"]), "是不是想写 `walk`？");
    assert_eq!(parse("return { a = 2 }").unwrap().get("a").unwrap().kind, Kind::Number(2.0));
    assert_eq!(Problem::new(3, "x").in_file("a.lua").to_string(), "a.lua:3: x");
}
