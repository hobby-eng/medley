//! Public photo work for the viewer and the editor: pixel edits, edit recipes, metadata reading
//! and metadata removal. Nothing here sees a password or a recovered secret.

pub mod align;
pub mod annotate;
#[cfg(feature = "music")]
pub mod audio;
pub mod batch;
#[cfg(feature = "books")]
pub mod books;
pub mod canvas;
pub mod carry;
pub mod clean;
pub mod coding;
pub mod colour;
pub mod compare;
pub mod container;
pub mod contrast;
pub mod curves;
pub mod dicom;
pub mod draw;
pub mod edit;
pub mod effects;
pub mod exif;
#[cfg(feature = "faces")]
pub mod faces;
pub mod font;
pub mod frames;
pub mod header;
pub mod heif;
pub mod ink;
pub mod join;
pub mod listing;
mod matte;
#[cfg(any(
    feature = "faces",
    feature = "ocr",
    feature = "subject",
    feature = "translate"
))]
pub mod models;
#[cfg(feature = "ocr")]
pub mod ocr;
pub mod packbits;
pub mod panorama;
pub mod pdf;
#[cfg(feature = "books")]
pub mod pdf_compress;
#[cfg(feature = "books")]
mod pdf_page;
#[cfg(feature = "books")]
pub mod pdf_sign;
#[cfg(all(feature = "books", feature = "ocr"))]
pub mod pdf_text;
pub mod perspective;
pub mod picture;
pub mod psd;
pub mod raw;
pub mod recipe;
pub mod replace;
pub mod resolution;
pub mod scans;
pub mod select;
pub mod signature;
#[cfg(feature = "subject")]
pub mod subject;
pub mod svg;
pub mod tags;
pub mod text;
#[cfg(feature = "translate")]
pub mod translate;
pub mod video;
pub mod views;
pub mod xmp;
pub mod xmp_list;
