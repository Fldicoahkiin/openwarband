//! The particle systems of a module: flames, sparks, smoke, dust.
//!
//! Column meanings and flag values are those of the public module system
//! (`header_particle_systems.py` and the comments in `module_particle_systems.py`).

use crate::{Result, format, tables::Words};

/// Systems that a module may have. The game has 60.
const MOST: usize = 10_000;

/// Two moments in the life of a particle, from 0 to 1, with a value at each. In between it goes
/// straight from one to the other, and it stays the same before and after.
pub type Keys = [[f32; 2]; 2];

/// How the flat mesh of a particle faces who looks at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Billboard {
    /// Not at all.
    None,
    /// It turns about its upright axis.
    Upright,
    /// It faces the eye.
    Full,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticleSystem {
    pub name: String,
    pub flags: u64,
    pub mesh: String,
    /// Particles a second.
    pub rate: f32,
    /// Seconds.
    pub life: f32,
    pub damping: f32,
    pub gravity: f32,
    /// Metres.
    pub turbulence_size: f32,
    pub turbulence: f32,
    pub alpha: Keys,
    /// Red, green and blue.
    pub color: [Keys; 3],
    pub scale: Keys,
    /// Edges of the box that particles start in, in metres.
    pub emit_box: [f32; 3],
    /// Metres a second.
    pub velocity: [f32; 3],
    pub randomness: f32,
    /// Degrees a second.
    pub rotation: f32,
    pub rotation_damping: f32,
}

impl ParticleSystem {
    /// Goes on for as long as it is there. The others only burst.
    pub fn always_emits(&self) -> bool {
        self.flags & 0x2 != 0
    }

    /// The velocity is one of the world, and not of what the particles come from.
    pub fn global_direction(&self) -> bool {
        self.flags & 0x10 != 0
    }

    pub fn billboard(&self) -> Billboard {
        match self.flags >> 8 & 3 {
            0 => Billboard::None,
            2 => Billboard::Full,
            _ => Billboard::Upright,
        }
    }

    pub fn turns_to_velocity(&self) -> bool {
        self.flags & 0x400 != 0
    }

    pub fn any_rotation(&self) -> bool {
        self.flags & 0x1000 != 0
    }

    pub fn any_size(&self) -> bool {
        self.flags & 0x2000 != 0
    }
}

/// Reads `particle_systems.txt`.
pub(crate) fn systems(text: &str) -> Result<Vec<ParticleSystem>> {
    let mut words = Words::new(text);
    if words.text()? != "particle_systemsfile" {
        return format("no table of particle systems");
    }
    words.skip(2)?;
    let count: usize = words.number()?;
    if count > MOST {
        return format(format!("{count} particle systems, and {MOST} are the most"));
    }
    (0..count).map(|_| system(&mut words)).collect()
}

fn system(words: &mut Words) -> Result<ParticleSystem> {
    let (name, flags, mesh) = (words.text()?.into(), words.number()?, words.text()?.into());
    let mut number = || match words.number::<f32>() {
        Ok(number) if !number.is_finite() => format(format!("{number} in a particle system")),
        other => other,
    };
    let mut numbers = [0.0; 6 + 20 + 9];
    for place in &mut numbers {
        *place = number()?;
    }
    let keys = |n: usize| [[numbers[n], numbers[n + 1]], [numbers[n + 2], numbers[n + 3]]];
    let triple = |n: usize| [numbers[n], numbers[n + 1], numbers[n + 2]];
    let [rate, life, damping, gravity, turbulence_size, turbulence] =
        std::array::from_fn(|n| numbers[n]);
    Ok(ParticleSystem {
        name,
        flags,
        mesh,
        rate,
        life,
        damping,
        gravity,
        turbulence_size,
        turbulence,
        alpha: keys(6),
        color: [keys(10), keys(14), keys(18)],
        scale: keys(22),
        emit_box: triple(26),
        velocity: triple(29),
        randomness: numbers[32],
        rotation: numbers[33],
        rotation_damping: numbers[34],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    // Written for this test, in the layout of the module system.
    const FIRE: &str = "psys_test_fire 12818 test_mesh  25 0.8 0.2 -0.1 10.0 0.5 \n\
        0.5 0.4   1.0 0.0\n0.5 1.0   1.0 0.9\n0.5 0.7   1.0 0.3\n0.5 0.2   1.0 0.0\n\
        0.1 0.2   1.0 0.5\n0.2 0.1 0.01   0.0 0.0 0.4   0.1 \n100.0 0.5 \n";

    #[test]
    fn a_system_is_read_column_by_column() {
        let table = format!("particle_systemsfile version 1\n1\n{FIRE}");
        let fire = &systems(&table).unwrap()[0];
        assert_eq!((&*fire.name, &*fire.mesh), ("psys_test_fire", "test_mesh"));
        assert_eq!((fire.rate, fire.life, fire.damping, fire.gravity), (25.0, 0.8, 0.2, -0.1));
        assert_eq!((fire.turbulence_size, fire.turbulence), (10.0, 0.5));
        assert_eq!((fire.alpha, fire.scale), ([[0.5, 0.4], [1.0, 0.0]], [[0.1, 0.2], [1.0, 0.5]]));
        assert_eq!(fire.color[2], [[0.5, 0.2], [1.0, 0.0]]);
        assert_eq!((fire.emit_box, fire.velocity), ([0.2, 0.1, 0.01], [0.0, 0.0, 0.4]));
        assert_eq!((fire.randomness, fire.rotation, fire.rotation_damping), (0.1, 100.0, 0.5));
        assert!(fire.always_emits() && fire.global_direction());
        assert!(fire.any_rotation() && fire.any_size());
        assert_eq!(fire.billboard(), Billboard::Full);
    }

    #[test]
    fn numbers_from_the_file_decide_on_no_memory() {
        let start = Instant::now();
        let refused = [
            format!("particle_systemsfile version 1\n18446744073709551615\n{FIRE}"),
            format!("particle_systemsfile version 1\n4000000000\n{FIRE}"),
            format!("particle_systemsfile version 1\n10000\n{FIRE}"),
            format!("particle_systemsfile version 1\n1\n{}", FIRE.replace("0.8", "inf")),
            format!("particle_systemsfile version 1\n1\n{}", FIRE.replace("0.8", "NaN")),
            // About 1 MB of systems, with more of them than may be.
            format!("particle_systemsfile version 1\n12000\n{}", "a 1 b ".repeat(170_000)),
            "a".repeat(1_000_000),
            String::new(),
        ];
        for table in refused {
            assert!(systems(&table).is_err(), "{}", &table[..table.len().min(60)]);
        }
        let many = format!("particle_systemsfile version 1\n5000\n{}", FIRE.repeat(5000));
        assert!(many.len() > 900_000);
        assert_eq!(systems(&many).unwrap().len(), 5000);
        assert!(start.elapsed().as_secs_f32() < 2.0);
    }
}
