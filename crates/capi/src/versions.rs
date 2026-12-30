//! How large every structure of the header is, in each version of the interface.
//!
//! Programs keep the sizes of the header they were built with. If a structure grows, one that is
//! older hands over a shorter one, and nothing may be read or written behind its end. So:
//!
//! - Only a structure that starts with its size can grow, and only at the end.
//! - It then gets another line here. A size that has been given to anyone never changes.
//! - Functions that fill it in get a version for older programs, see `API_1_0` in `lib.rs`.
//!
//! The library does not compile if a size differs from its last line here. A test compares the names
//! and the last fields with the header, because a field may also hide in what was left over for
//! alignment.

use super::*;

/// The sizes of a structure, the first version of the header first.
pub(crate) trait Versions {
    const SIZES: &'static [usize];
    /// The version 1.x that brought each of them.
    const SINCE: &'static [u32];
}

/// `name: size with 64 bits, size with 32 bits, last field`. A line that starts with `then` is for a
/// version that has added fields: its number after the point, the new sizes, and the first and the
/// last of the fields.
macro_rules! versions {
    ($(
        $name:ident: $wide:literal $narrow:literal $last:ident
        $(then $minor:literal: $later_wide:literal $later_narrow:literal $from:ident to $to:ident)*;
    )*) => {
        $(
            impl Versions for $name {
                const SIZES: &'static [usize] =
                    &[here($wide, $narrow) $(, here($later_wide, $later_narrow))*];
                const SINCE: &'static [u32] = &[0 $(, $minor)*];
            }
            const _: () = {
                let sizes = <$name>::SIZES;
                assert!(
                    size_of::<$name>() == sizes[sizes.len() - 1],
                    "this structure has another size than versions.rs says: read there what to do",
                );
                // New fields start where the older structure ends, and not in what was left over
                // for alignment. An older program has anything there.
                let added: &[usize] = &[$(std::mem::offset_of!($name, $from)),*];
                let mut i = 0;
                while i < added.len() {
                    assert!(added[i] == sizes[i], "a new field starts before the old end");
                    i += 1;
                }
            };
        )*
        /// Names of all structures, their last fields in each version, and how many versions.
        #[cfg(test)]
        pub(crate) const LAST_FIELDS: &[(&str, &[&str])] =
            &[$((stringify!($name), &[stringify!($last) $(, stringify!($to))*])),*];
    };
}

const fn here(wide: usize, narrow: usize) -> usize {
    if cfg!(target_pointer_width = "64") { wide } else { narrow }
}

versions! {
    openwarband_name: 128 128 text;
    openwarband_options: 40 32 validation
        then 1: 48 40 steady to reserved;
    openwarband_adapter: 352 352 draw_indirect_count;
    openwarband_vertex: 76 76 weights;
    openwarband_mesh_data: 40 32 dynamic;
    openwarband_level: 16 16 size;
    openwarband_texture_data: 64 48 level_count;
    openwarband_cover_surface: 24 24 repeat;
    openwarband_cover: 92 92 surfaces;
    openwarband_material_data: 76 76 casts_shadow
        then 1: 188 188 cover to metal_share;
    openwarband_target_data: 20 20 shared;
    openwarband_camera: 72 72 far_plane;
    openwarband_sky_map: 24 24 visible;
    openwarband_shadows: 20 20 softness;
    openwarband_effects: 48 48 occlusion_strength;
    openwarband_light: 36 36 casts_shadow;
    openwarband_affine: 48 48 rows;
    openwarband_draw: 88 88 uv_offset;
    openwarband_frame: 280 260 previous_joints
        then 1: 296 276 sky_light to occlusion_culling
        then 2: 336 316 bloom_strength to reserved;
    openwarband_cascade: 76 76 view_projection;
    openwarband_report: 336 336 cascades;
    openwarband_pass_time: 36 36 milliseconds;
    openwarband_api: 216 112 read_target;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name in the declaration of a field, which may be an array or a function.
    fn name(declaration: &str) -> &str {
        let plain = |c: char| c.is_alphanumeric() || c == '_';
        let from = declaration.split_once("(OPENWARBAND_CALL *").map_or_else(
            || declaration.split('[').next().unwrap().trim_end().rsplit(|c| !plain(c)).next(),
            |(_, rest)| rest.split(|c| !plain(c)).next(),
        );
        from.unwrap()
    }

    /// Structures of the header with the names of their fields.
    fn header() -> Vec<(String, Vec<String>)> {
        let text = include_str!("../include/openwarband.h");
        let text: String =
            text.lines().map(|line| line.split("//").next().unwrap().to_owned() + "\n").collect();
        let mut out = vec![];
        for part in text.split("typedef struct ").skip(1) {
            let Some((start, _)) = part.split_once("\n} ") else { continue };
            // The other kind has no fields: `typedef struct openwarband_renderer openwarband_renderer;`
            let Some((title, body)) = start.split_once(" {") else { continue };
            if title.contains(';') {
                continue;
            }
            let fields = body.split(';').map(str::trim).filter(|field| !field.is_empty());
            out.push((title.to_owned(), fields.map(|field| name(field).to_owned()).collect()));
        }
        out
    }

    #[test]
    fn every_structure_of_the_header_is_here_with_its_last_field() {
        let mut expected: Vec<(String, String)> = header()
            .into_iter()
            .map(|(name, fields)| (name, fields.last().unwrap().clone()))
            .collect();
        let mut known: Vec<(String, String)> = LAST_FIELDS
            .iter()
            .map(|(name, last)| ((*name).to_owned(), (*last.last().unwrap()).to_owned()))
            .collect();
        expected.sort();
        known.sort();
        assert_eq!(
            known, expected,
            "add what is missing to versions.rs, and read there what to do"
        );
    }

    #[test]
    fn only_structures_that_start_with_their_size_have_grown() {
        let header = header();
        for (name, last) in LAST_FIELDS.iter().filter(|(_, last)| last.len() > 1) {
            let (_, fields) = header.iter().find(|(title, _)| title == name).unwrap();
            assert_eq!(fields[0], "struct_size", "{name} cannot grow");
            // What was last before is still there, in the same order.
            let places: Vec<_> =
                last.iter().map(|last| fields.iter().position(|field| field == last)).collect();
            assert!(places.is_sorted() && places[0].is_some(), "{name}: {last:?}");
        }
    }

    #[test]
    fn functions_that_fill_in_a_structure_are_tested_with_the_first_version() {
        let header = header();
        let (_, functions) = header.iter().find(|(title, _)| title == "openwarband_api").unwrap();
        let fill: Vec<&str> =
            functions.iter().filter_map(|field| field.strip_prefix("default_")).collect();
        // Another one belongs into `nothing_is_written_beyond_the_shorter_structure_of_an_older_program`.
        assert_eq!(fill, ["options", "material", "frame"]);
    }
}
