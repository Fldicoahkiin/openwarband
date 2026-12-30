//! Choosing a reader, and adding one from outside of the library.

use openwarband_model::{
    Certainty, Error, LossKind, Mesh, Model, NoFiles, Node, Placement, Reader, Readers, Result,
    Source, Space, Surface,
};

/// `TRI1`, then triangles as nine 32-bit numbers each, in centimetres with Y up and Z ahead.
struct Triangles;

impl Reader for Triangles {
    fn name(&self) -> &str {
        "TRI"
    }

    fn extensions(&self) -> &[&str] {
        &["tri"]
    }

    fn recognize(&self, source: &Source) -> Certainty {
        if source.bytes.starts_with(b"TRI1") { Certainty::Yes } else { Certainty::No }
    }

    fn read(&self, source: &Source) -> Result<Model> {
        let (numbers, rest) = source.bytes[4..].as_chunks::<4>();
        // Before anything is allocated: positions, normals and indices.
        source.spend_on::<[f32; 7]>(numbers.len() / 3, 0, "triangles")?;
        let numbers: Vec<f32> = numbers.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let (corners, _) = numbers.as_chunks::<3>();
        let count = (corners.len() / 3 * 3) as u32;
        let mut mesh = Mesh {
            positions: corners[..count as usize].to_vec(),
            normals: vec![[0.0, 1.0, 0.0]; count as usize],
            indices: (0..count).collect(),
            surfaces: vec![Surface { first: 0, count, material: None }],
            ..Mesh::default()
        };
        mesh.convert(&Space::GLTF.with_scale(0.01));
        let mut model = Model { meshes: vec![mesh], ..Model::default() };
        model.nodes.push(Node { name: "triangles".into(), ..Node::default() });
        model.placements.push(Placement { mesh: 0, node: Some(0), skin: None });
        if !rest.is_empty() {
            model.losses.add(
                LossKind::Repaired,
                format_args!("{} bytes at the end", rest.len()),
                "They are left out.",
                "Write the file again.",
            );
        }
        Ok(model)
    }
}

#[test]
fn a_plugin_can_add_a_format() {
    let mut readers = Readers::default();
    readers.add(Triangles);
    let numbers = [0.0f32, 0.0, 0.0, 100.0, 0.0, 0.0, 0.0, 200.0, 0.0];
    let mut bytes = b"TRI1".to_vec();
    bytes.extend(numbers.iter().flat_map(|n| n.to_le_bytes()));
    bytes.push(0);
    // The content decides, whatever the name says.
    let model = readers.read(&Source::new("a.glb", &bytes, &NoFiles)).unwrap();
    assert_eq!(model.format, "TRI");
    assert_eq!(model.meshes[0].positions[1..], [[-1.0, 0.0, 0.0], [0.0, 0.0, 2.0]]);
    assert_eq!(model.losses.iter().count(), 1);
}

#[test]
fn what_a_reader_gets_wrong_is_an_error() {
    struct Wrong;
    impl Reader for Wrong {
        fn name(&self) -> &str {
            "Wrong"
        }
        fn extensions(&self) -> &[&str] {
            &[]
        }
        fn recognize(&self, _: &Source) -> Certainty {
            Certainty::Yes
        }
        fn read(&self, source: &Source) -> Result<Model> {
            match source.bytes {
                b"index" => {
                    let place = Placement { mesh: 7, node: None, skin: None };
                    Ok(Model { placements: vec![place], ..Model::default() })
                }
                _ => panic!("a mistake"),
            }
        }
    }
    let mut readers = Readers::default();
    readers.add(Wrong);
    let read = |bytes| readers.read(&Source::new("a", bytes, &NoFiles)).unwrap_err();
    assert!(matches!(read(b"index"), Error::Damaged { .. }));
    assert!(read(b"panic").to_string().contains("the reader failed: a mistake"));
}

#[test]
fn an_unknown_file_is_answered_with_what_to_do() {
    let read = |bytes| {
        let source = Source::new("a.fbx", bytes, &NoFiles);
        Readers::default().read(&source).unwrap_err().to_string()
    };
    assert_eq!(read(b"BLENDER-v300"), "a.fbx: this is a Blender project. Export it as GLB");
    assert_eq!(read(b""), "a.fbx: the file is empty");
    assert!(read(b"something").contains("none of the known formats: glTF, FBX"));
}
