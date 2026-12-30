//! Whether two people play the same module.

use crate::message::Sum;
use openwarband_module::Folder;
use ring::digest::{Context, SHA256};
use std::io;

/// The tables whose lines are named by numbers in messages, or decide what happens. Whoever has other sounds or
/// other clouds plays along all the same.
const COUNT: [&str; 14] = [
    "actions.txt",
    "factions.txt",
    "item_kinds1.txt",
    "mission_templates.txt",
    "party_templates.txt",
    "presentations.txt",
    "quick_strings.txt",
    "scene_props.txt",
    "scenes.txt",
    "scripts.txt",
    "simple_triggers.txt",
    "strings.txt",
    "triggers.txt",
    "troops.txt",
];

/// The sum of the tables of a module, with everything that lies over it. It is the same whether lines end as on Windows or as elsewhere.
pub fn sum_of(folder: &Folder) -> io::Result<Sum> {
    let mut all = Context::new(&SHA256);
    for name in COUNT {
        let bytes = match folder.read(name) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => vec![],
            Err(error) => return Err(io::Error::new(error.kind(), format!("{name}: {error}"))),
        };
        let bytes: Vec<u8> = bytes.into_iter().filter(|byte| *byte != b'\r').collect();
        all.update(name.as_bytes());
        all.update(&(bytes.len() as u64).to_le_bytes());
        all.update(&bytes);
    }
    let mut sum = Sum::default();
    sum.copy_from_slice(all.finish().as_ref());
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwarband_module::File;
    use std::fs;

    #[test]
    fn a_sum_tells_modules_apart_by_their_tables() {
        let folder = std::env::temp_dir().join(format!("openwarband-sum-{}", std::process::id()));
        let of = |files: &[(&str, &str)]| {
            _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            files.iter().for_each(|(name, text)| fs::write(folder.join(name), text).unwrap());
            sum_of(&Folder::new(&folder)).unwrap()
        };
        let one = of(&[("scripts.txt", "a\nb\n"), ("troops.txt", "c")]);
        assert_eq!(
            one,
            of(&[("troops.txt", "c"), ("scripts.txt", "a\r\nb\r\n"), ("sounds.txt", "x")])
        );
        assert_ne!(one, of(&[("scripts.txt", "a\nb\nc"), ("troops.txt", "")]));
        assert_ne!(one, of(&[("scripts.txt", "a\nb\n")]));
        // A plugin that changes a table makes another module of it.
        let mut own = Folder::new(&folder);
        let before = sum_of(&own).unwrap();
        own.put("troops.txt", File::Here(b"d".as_slice().into()));
        assert_ne!(sum_of(&own).unwrap(), before);
        _ = fs::remove_dir_all(&folder);
    }
}
