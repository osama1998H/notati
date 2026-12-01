//! Canvases: drawings kept beside notes, for thinking in boxes, arrows and scribbles.
//!
//! [`model`] is what a drawing holds, [`file`] how it is written (an SVG picture with the drawing
//! inside), [`edit`] the editor's logic. Drawing it on screen is in `view::drawing`.

pub mod edit;
pub mod file;
pub mod model;

#[cfg(test)]
mod tests;

pub use edit::{Editor, Tool};
pub use model::{Doc, Ink, Weight};
