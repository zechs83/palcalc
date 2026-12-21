//! The Pal portraits packed into the program (see `build.rs`), decoded on first use.

use std::cell::RefCell;
use std::collections::HashMap;

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

mod table {
    include!(concat!(env!("OUT_DIR"), "/portraits.rs"));
}

/// Portraits are drawn at most this many pixels across, so they're shrunk once here.
const SIZE: u32 = 64;

thread_local! {
    static CACHE: RefCell<HashMap<String, Image>> = RefCell::new(HashMap::new());
}

/// The portrait for a Pal's internal name (ignoring case). Unknown names get an empty
/// image.
pub fn portrait(internal_name: &str) -> Image {
    CACHE.with(|cache| {
        if let Some(image) = cache.borrow().get(internal_name) {
            return image.clone();
        }
        let image = table::PORTRAITS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(internal_name))
            .and_then(|(_, bytes)| {
                image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()
            })
            .map(|decoded| {
                let small = if decoded.width() > SIZE || decoded.height() > SIZE {
                    decoded.thumbnail(SIZE, SIZE)
                } else {
                    decoded
                };
                let rgba = small.into_rgba8();
                Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                ))
            })
            .unwrap_or_default();
        cache
            .borrow_mut()
            .insert(internal_name.to_owned(), image.clone());
        image
    })
}

/// How many portraits are packed in.
pub fn count() -> usize {
    table::PORTRAITS.len()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_pal_has_a_portrait() {
        let db = palcalc_data::GameData::embedded();
        let missing: Vec<&str> = db
            .pal_entries()
            .map(|(_, p)| p.internal_name.as_str())
            .filter(|name| {
                !super::table::PORTRAITS
                    .iter()
                    .any(|(n, _)| n.eq_ignore_ascii_case(name))
            })
            .collect();
        assert!(missing.is_empty(), "no portrait for {missing:?}");
    }
}
