//! Shared layer for office formats: ZIP containers ([`zip`]) and XML helpers
//! ([`xml`]). OOXML (.xlsx, .docx) and ODF (.ods, .odt) are both ZIP files of
//! XML parts.

pub mod extract;
pub mod text;
pub mod xml;
pub mod zip;
