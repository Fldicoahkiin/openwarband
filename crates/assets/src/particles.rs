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
    table(&mut Words::new(text))
}

fn table(words: &mut Words) -> Result<Vec<ParticleSystem>> {
    if words.text()? != "particle_systemsfile" {
        return format("no table of particle systems");
    }
    words.skip(2)?;
    let count: usize = words.number()?;
    if count > MOST {
        return format(format!("{count} particle systems, and {MOST} are the most"));
    }
    (0..count).map(|_| system(words)).collect()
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

    /// Where reading stopped in a table that is refused.
    fn refused(text: &str) -> usize {
        let mut words = Words::new(text);
        assert!(table(&mut words).is_err(), "{}", &text[..text.len().min(60)]);
        words.text().map_or(text.len(), |next| next.as_ptr().addr() - text.as_ptr().addr())
    }

    #[test]
    fn a_table_is_read_no_further_than_its_first_mistake() {
        // A name, a flag and a mesh again and again, up to about 1 MB.
        let many = "a 1 b ".repeat(170_000);
        for count in ["10001", "4000000000", "18446744073709551615", "-1"] {
            let head = format!("particle_systemsfile version 1\n{count}\n");
            assert_eq!(refused(&(head.clone() + &many)), head.len());
        }
        assert_eq!(refused(&many), 2);
        for word in ["inf", "NaN", "much"] {
            let fire = FIRE.replace("0.8", word);
            let text = format!("particle_systemsfile version 1\n10000\n{}", fire.repeat(5000));
            let after = text.find(word).unwrap() + word.len() + 1;
            assert_eq!(refused(&text), after);
        }
    }

    #[test]
    fn a_table_that_ends_early_is_refused() {
        for text in
            ["", "particle_systemsfile", &format!("particle_systemsfile version 1\n2\n{FIRE}")]
        {
            assert_eq!(refused(text), text.len());
        }
    }

    #[test]
    fn a_module_may_have_thousands_of_systems() {
        let many = format!("particle_systemsfile version 1\n5000\n{}", FIRE.repeat(5000));
        assert_eq!(systems(&many).unwrap().len(), 5000);
    }
}
