//! Rich text shared by the e-book reader and the news reader.
//!
//! - [`content`]: (X)HTML into simple blocks (paragraphs, headings, lists,
//!   quotes, pictures, tables) with inline styles and links;
//! - [`html`]: a lenient HTML reader (unclosed tags, HTML entities) giving the
//!   same events as the XML reader;
//! - [`layout`]: the blocks laid out with egui, on pages or on one long page.

pub mod content;
pub mod html;
pub mod layout;
