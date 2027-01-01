//! Menus, dialogs and signs over the picture.

mod controls;
mod drawing;
mod font;
mod page;
mod painting;
mod part;
mod read;
mod screens;
mod spots;
mod text;
mod windows;

pub use controls::{Controls, ORIGINAL_CONTROLS};
pub use drawing::{Blending, Drawn, Paint, Quad, Shape, ShapeCorner, Shelf, draw};
pub use font::{Font, Letter};
pub use page::{Data, Datum, ORIGINAL, Page, Press, Speech, put_in};
pub use painting::{Action, Lamp, Lens, Painted, Painting, Paintings, Stand, View, Worn};
pub use part::{Aim, Below, Change, Color, Flags, Kind, Part, Place};
pub use read::{Handle, Reading};
pub use screens::{Look, MOST_ITEMS, MOST_PARTS, MOST_SCREENS, MOST_TEXT, Opened, Screen, Screens};
pub use spots::{Act, Happened, Spot, What, Zone};
pub use text::{Across, Breaks, Label, Laid, Placed, Setting, set};
pub use windows::Pages;
