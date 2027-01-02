//! The text tables of a module.
//!
//! A module for Mount & Blade: Warband is a folder with some forty text files. This reads every one of them
//! into rows with named fields, and writes them so that whatever was not changed stays the same to the last
//! byte.
//!
//! ```
//! use openwarband_module::{Value, read};
//!
//! let text = "partytemplatesfile version 1\r\n1\r\npt_none none 2 0 1 7 -1 -1 -1 -1 -1 -1 \r\n";
//! let mut table = read("party_templates.txt", text.into()).unwrap();
//! assert_eq!(table.rows("templates")[0].text("id").unwrap().show(), "pt_none");
//! assert_eq!(table.write().unwrap(), text.as_bytes());
//!
//! *table.row_mut("templates", 0).unwrap().get_mut("faction").unwrap() = Value::Whole(5);
//! let changed = String::from_utf8(table.write().unwrap()).unwrap();
//! assert_eq!(changed, text.replace("2 0 1 7", "2 0 5 7"));
//! ```

mod folder;
mod games;
mod layout;
mod settings;
mod shape;
mod table;
mod tables;
mod translation;
mod value;

pub use folder::{File, Folder, Layer, Layers, Texts};
pub use games::{Listed, modules};
pub use openwarband_table::Problem;
pub use settings::{Settings, other_spelling};
pub use shape::{Kind, Shape, Size, What};
pub use table::{Differences, Result, Table};
pub use tables::{layout, names, read};
pub use translation::{Translation, text_name};
pub use value::{Block, Operation, Real, Row, Text, Value};
