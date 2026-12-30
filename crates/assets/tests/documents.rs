//! Scene files are written as they were read.
//!
//! `OPENWARBAND_SCENES` names folders with scene files, with `;` between them. They are only read.

use openwarband_assets::{LayerId, SceneDocument, Values};
use std::path::{Path, PathBuf};

fn files() -> Vec<PathBuf> {
    let folders = std::env::var("OPENWARBAND_SCENES")
        .expect("OPENWARBAND_SCENES names folders with scene files");
    let mut files = vec![];
    for folder in folders.split(';').filter(|folder| !folder.is_empty()) {
        let entries = std::fs::read_dir(folder).unwrap_or_else(|e| panic!("{folder}: {e}"));
        let before = files.len();
        files.extend(
            entries
                .map(|entry| entry.unwrap().path())
                .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("sco"))),
        );
        println!("{folder}: {} files", files.len() - before);
    }
    assert!(!files.is_empty());
    files
}

fn read(path: &Path) -> (Vec<u8>, SceneDocument) {
    let bytes = std::fs::read(path).unwrap();
    let document = SceneDocument::parse(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    (bytes, document)
}

/// Where two files part, for people.
fn parting(a: &[u8], b: &[u8]) -> Option<usize> {
    let first = a.iter().zip(b).position(|(a, b)| a != b);
    first.or((a.len() != b.len()).then_some(a.len().min(b.len())))
}

#[test]
#[ignore = "needs OPENWARBAND_SCENES"]
fn every_file_is_written_as_it_was_read() {
    let mut bytes = 0;
    for path in files() {
        let (before, document) = read(&path);
        let after = document.write().unwrap();
        assert_eq!(parting(&before, &after), None, "{path:?}");
        bytes += before.len();
    }
    println!("{bytes} bytes");
}

/// Everything is encoded anew, and not only copied. What comes out may be other bytes, and has to
/// say the same.
#[test]
#[ignore = "needs OPENWARBAND_SCENES"]
fn every_file_says_the_same_when_all_of_it_is_encoded_anew() {
    let mut same = 0;
    let files = files();
    for path in &files {
        let (before, document) = read(path);
        let mut other = document.clone();
        for record in &mut other.objects {
            let object = record.object().clone();
            let mut moved = object.clone();
            moved.position[0] += 1.0;
            *record = record.with(moved).with(object);
        }
        if let Some(ground) = &mut other.ground {
            for layer in ground.layers().to_vec() {
                let changed = match layer.values() {
                    Values::Shares(v) => Values::Shares(v.iter().map(|v| !v).collect()),
                    Values::Heights(v) => Values::Heights(v.iter().map(|v| v + 1.0).collect()),
                    Values::Colors(v) => Values::Colors(v.iter().map(|v| !v).collect()),
                };
                ground.put(layer.with(changed).with(layer.values().clone()));
            }
        }
        let after = other.write().unwrap();
        same += usize::from(after == before);
        // Layers without values have got some now, all of them 0.
        let (mut a, b) = (document.scene(), SceneDocument::parse(&after).unwrap().scene());
        if let (Some(a), Some(b)) = (&mut a.paint, &b.paint) {
            let corners = a.columns * a.rows;
            for (i, layer) in b.grounds.iter().enumerate() {
                if a.grounds.get(i).is_none_or(|other| other.name != layer.name) {
                    assert!(layer.values.iter().all(|v| *v == 0), "{path:?} {}", layer.name);
                    a.grounds.insert(i, layer.clone());
                }
            }
            // One scene has a ground without any layers.
            a.heights = a.heights.take().or(b.heights.as_ref().map(|_| vec![0.0; corners]));
            a.colors = a.colors.take().or(b.colors.as_ref().map(|_| vec![0; corners]));
        }
        assert!(a == b, "{path:?} says something else");
    }
    println!("{same} of {} came out as the same bytes", files.len());
}

/// Bytes at the end of a file that are the same in another one.
fn same_end(a: &[u8], b: &[u8]) -> usize {
    a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count()
}

#[test]
#[ignore = "needs OPENWARBAND_SCENES"]
fn a_change_touches_only_its_own_bytes() {
    let mut changed = 0;
    for path in files() {
        let (before, mut document) = read(&path);
        let middle = document.objects.len() / 2;
        let Some(record) = document.objects.get(middle).cloned() else { continue };
        let mut object = record.object().clone();
        object.position = [1.25, -2.5, 1e-3];
        document.objects[middle] = record.with(object);
        let after = document.write().unwrap();
        assert_eq!(after.len(), before.len(), "{path:?}");
        let first = parting(&before, &after).unwrap();
        assert!(before.len() - same_end(&before, &after) - first <= 12, "{path:?}");
        // The old record comes back with every byte.
        document.objects[middle] = record;
        assert!(document.write().unwrap() == before, "{path:?}");

        let Some(ground) = &mut document.ground else { continue };
        let Some(layer) = ground.layer(LayerId::Heights).cloned() else { continue };
        let Values::Heights(heights) = layer.values() else { panic!("{layer:?}") };
        let mut raised = heights.to_vec();
        raised[0] += 0.5;
        ground.put(layer.with(Values::Heights(raised.into())));
        let after = document.write().unwrap();
        let scene = SceneDocument::parse(&after).unwrap().scene();
        assert_eq!(scene.paint.unwrap().heights.unwrap()[0], heights[0] + 0.5);
        document.ground.as_mut().unwrap().put(layer);
        assert!(document.write().unwrap() == before, "{path:?}");
        changed += 1;
    }
    println!("{changed} grounds were changed and brought back");
}
