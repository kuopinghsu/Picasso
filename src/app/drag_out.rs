//! Dragging photos out of the grid to another app, such as a file manager,
//! an email, or a chat, which gets the files themselves. On macOS and
//! Windows only: the system's drag needs a toolkit on Linux that Picasso
//! doesn't use.

#[cfg(any(target_os = "macos", windows))]
use std::path::PathBuf;

use eframe::egui;

use super::PicassoApp;

/// Longest edge of the picture under the pointer while dragging, in pixels.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
const PREVIEW_EDGE: u32 = 96;

/// Whether photos can be dragged out of the window here.
pub(super) const SUPPORTED: bool = cfg!(any(target_os = "macos", windows));

impl PicassoApp {
    /// Asks for the photos `ids` to be dragged out once the frame is drawn,
    /// which is when the window can start a drag.
    pub(super) fn drag_out(&mut self, ids: Vec<i64>) {
        if SUPPORTED && !ids.is_empty() {
            self.dragging_out = Some(ids);
        }
    }

    /// Starts the drag asked for by [`Self::drag_out`]. The system takes
    /// the pointer until the drop, so the button's release never reaches
    /// the window; [`Self::release_after_drag`] gives it one.
    #[cfg_attr(not(any(target_os = "macos", windows)), allow(unused_variables))]
    pub(super) fn start_drag_out(&mut self, frame: &eframe::Frame) {
        let Some(ids) = self.dragging_out.take() else {
            return;
        };
        // Elsewhere no drag out of the window is offered, so there is
        // nothing more to do.
        #[cfg(any(target_os = "macos", windows))]
        self.drag_files_out(&ids, frame);
    }

    /// Hands the files of `ids` that still exist to the system's drag.
    #[cfg(any(target_os = "macos", windows))]
    fn drag_files_out(&mut self, ids: &[i64], frame: &eframe::Frame) {
        let (dragged, paths): (Vec<i64>, Vec<PathBuf>) = ids
            .iter()
            .filter_map(|id| {
                let path = match self.index_of(*id) {
                    Some(index) => self.photos.get(index).map(|photo| photo.path.clone()),
                    None => self.db.photo(*id).map(|photo| photo.path),
                }?;
                let path = PathBuf::from(path);
                path.exists().then_some((*id, path))
            })
            .unzip();
        // The picture is of a photo that is dragged, not one left out.
        let Some(&first) = dragged.first() else {
            return;
        };
        let preview = preview(&self.cache_dir, first);
        let options = drag::Options {
            skip_animatation_on_cancel_or_failure: false,
            mode: drag::DragMode::Copy,
        };
        let started = drag::start_drag(
            frame,
            drag::DragItem::Files(paths.clone()),
            drag::Image::Raw(preview),
            |_result, _position| {},
            options,
        );
        match started {
            Ok(()) => {
                // The drag writes file URLs. Asking for the older filename
                // list then re-reads those URLs, and macOS prints
                // "sandbox_extension_consume failed" because Picasso is not
                // sandboxed. Putting the list on the pasteboard now answers
                // that request without reading the URLs again.
                #[cfg(target_os = "macos")]
                put_filenames_on_drag_pasteboard(&paths);
                self.release_after_drag = true;
            }
            // No drag took the pointer, so its release comes as usual.
            Err(err) => self.activity = err.to_string(),
        }
    }

    /// Ends the press the drag began with, which the window never hears.
    pub(super) fn release_after_drag(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if !std::mem::take(&mut self.release_after_drag) {
            return;
        }
        let pos = ctx
            .input(|input| input.pointer.latest_pos())
            .unwrap_or_default();
        raw.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: ctx.input(|input| input.modifiers),
        });
    }
}

/// Puts the dragged paths on the drag pasteboard as `NSFilenamesPboardType`.
/// The session has already written the file URLs; this adds the filename
/// list those URLs would otherwise be turned into on demand.
#[cfg(target_os = "macos")]
fn put_filenames_on_drag_pasteboard(paths: &[PathBuf]) {
    use objc2_app_kit::{NSPasteboard, NSPasteboardNameDrag};
    use objc2_foundation::{NSArray, NSString};

    let names: Vec<_> = paths
        .iter()
        .filter_map(|path| path.to_str().map(NSString::from_str))
        .collect();
    if names.is_empty() {
        return;
    }
    let list = NSArray::from_retained_slice(&names);
    let kind = NSString::from_str("NSFilenamesPboardType");
    let types = NSArray::from_retained_slice(std::slice::from_ref(&kind));
    // SAFETY: `NSPasteboardNameDrag` is an AppKit constant, and the
    // pasteboard methods take the arrays and type name built above.
    unsafe {
        let pasteboard = NSPasteboard::pasteboardWithName(NSPasteboardNameDrag);
        pasteboard.addTypes_owner(&types, None);
        pasteboard.setPropertyList_forType(&list, &kind);
    }
}

/// A small PNG of photo `id` from its thumbnail, or a plain tile without one.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
fn preview(cache_dir: &std::path::Path, id: i64) -> Vec<u8> {
    let picture = crate::thumbs::ThumbStore::open(cache_dir)
        .get(id)
        .and_then(|jpeg| image::load_from_memory(&jpeg).ok())
        .map(|picture| picture.thumbnail(PREVIEW_EDGE, PREVIEW_EDGE).to_rgba8())
        .unwrap_or_else(|| {
            image::RgbaImage::from_pixel(
                PREVIEW_EDGE,
                PREVIEW_EDGE,
                image::Rgba([128, 128, 128, 200]),
            )
        });
    let mut png = Vec::new();
    let _ = picture.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
    png
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drag_picture_is_a_small_png_even_without_a_thumbnail() {
        let dir = std::env::temp_dir().join(format!("picasso-drag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = preview(&dir, 42);
        let picture = image::load_from_memory(&png).unwrap();
        assert_eq!(
            (picture.width(), picture.height()),
            (PREVIEW_EDGE, PREVIEW_EDGE)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
