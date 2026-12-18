//! Public photo work for the viewer and the editor: pixel edits, edit recipes, metadata reading
//! and metadata removal. Nothing here sees a password or a recovered secret.

pub mod annotate;
#[cfg(feature = "music")]
pub mod audio;
#[cfg(feature = "books")]
pub mod books;
pub mod canvas;
pub mod carry;
pub mod clean;
pub mod coding;
pub mod colour;
pub mod compare;
pub mod container;
pub mod curves;
pub mod draw;
pub mod edit;
pub mod effects;
pub mod exif;
#[cfg(feature = "faces")]
pub mod faces;
pub mod header;
pub mod join;
#[cfg(any(feature = "faces", feature = "ocr", feature = "translate"))]
pub mod models;
#[cfg(feature = "ocr")]
pub mod ocr;
pub mod panorama;
pub mod pdf;
#[cfg(feature = "books")]
pub mod pdf_sign;
pub mod perspective;
pub mod picture;
pub mod recipe;
pub mod replace;
pub mod resolution;
pub mod scans;
pub mod select;
pub mod signature;
pub mod tags;
pub mod text;
#[cfg(feature = "translate")]
pub mod translate;
pub mod video;
pub mod views;
pub mod xmp;
pub mod xmp_list;
