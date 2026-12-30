//! Tables of real modules. `OPENWARBAND_MODULES` names a folder with one folder for each of them.

use openwarband_module::{Settings, names, read};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "needs OPENWARBAND_MODULES"]
fn every_table_is_understood_and_written_as_it_was() {
    let folder =
        PathBuf::from(std::env::var_os("OPENWARBAND_MODULES").expect("OPENWARBAND_MODULES"));
    let mut modules: Vec<_> = fs::read_dir(&folder).unwrap().flatten().map(|e| e.path()).collect();
    modules.sort();
    let (mut tables, mut odd) = (0, vec![]);
    for module in modules.iter().filter(|path| path.is_dir()) {
        let module_name = module.file_name().unwrap().to_string_lossy();
        for file in names() {
            let Ok(bytes) = fs::read(module.join(file)) else { continue };
            tables += 1;
            match read(file, bytes.clone()) {
                Err(problem) => panic!("{module_name}: {problem}"),
                Ok(table) => {
                    assert!(
                        table.write().unwrap() == bytes,
                        "{module_name}/{file} is not the same"
                    );
                    let found = table.differences().unwrap();
                    assert_eq!(found.words, 0, "{module_name}/{file}: {found:?}");
                    if found != Default::default() {
                        odd.push(format!("{module_name}/{file}: {found:?}"));
                    }
                }
            }
        }
        for file in ["module.ini", "game_variables.txt"] {
            let Ok(bytes) = fs::read(module.join(file)) else { continue };
            let settings = Settings::read(&bytes);
            assert!(settings.write() == bytes, "{module_name}/{file} is not the same");
            let lines: Vec<_> = settings.odd().collect();
            println!(
                "{module_name}/{file}: {} settings, odd lines {lines:?}",
                settings.iter().count()
            );
        }
    }
    println!("{tables} tables, {} with something odd between or behind the words", odd.len());
    odd.iter().for_each(|line| println!("  {line}"));
}
