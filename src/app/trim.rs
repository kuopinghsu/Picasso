//! Saving part of a video as a new file beside it. The streams are copied
//! as they are, so nothing is re-encoded and the original stays unchanged.

use std::path::PathBuf;

use crossbeam_channel::Receiver;
use eframe::egui::{self, RichText};

use crate::i18n::{tr, trf};
use crate::types::format_duration;

use super::{about, theme, Modal, PicassoApp};

pub(super) struct TrimDialog {
    /// The video's photo id, to take the playback position only from it.
    id: i64,
    path: PathBuf,
    duration: f64,
    start: f64,
    end: f64,
    /// The copy being written, with where it goes.
    running: Option<(PathBuf, Receiver<Result<(), String>>)>,
    error: String,
}

impl PicassoApp {
    /// Opens the trim dialog for the video in the viewer.
    pub(super) fn open_trim(&mut self, id: i64) {
        let Some(photo) = self
            .index_of(id)
            .and_then(|index| self.photos.get(index))
            .filter(|photo| photo.is_video())
        else {
            return;
        };
        let playing = self.video.as_ref().filter(|view| view.id == id);
        let duration = playing
            .map(|view| view.player.duration())
            .filter(|duration| *duration > 0.0)
            .unwrap_or(photo.duration);
        let path = PathBuf::from(&photo.path);
        // A length the index couldn't read is asked of FFmpeg now, or Start
        // and End would have no room.
        let duration = if duration > 0.0 {
            duration
        } else {
            crate::video::info(&path).map_or(0.0, |info| info.duration)
        };
        self.modal = Modal::Trim(TrimDialog {
            id,
            path,
            duration,
            start: 0.0,
            end: duration,
            running: None,
            error: String::new(),
        });
    }

    pub(super) fn trim_modal(&mut self, ctx: &egui::Context) {
        let Modal::Trim(dialog) = &mut self.modal else {
            return;
        };
        let position = self
            .video
            .as_ref()
            .filter(|view| view.id == dialog.id)
            .map(|view| view.player.position());
        let mut close = false;
        let mut save = false;
        let finished = match &dialog.running {
            Some((out, rx)) => match rx.try_recv() {
                Ok(result) => Some((out.clone(), result)),
                Err(crossbeam_channel::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    None
                }
                // The thread ended without saying how it went.
                Err(crossbeam_channel::TryRecvError::Disconnected) => Some((
                    out.clone(),
                    Err(tr("FFmpeg couldn't copy this part of the video").to_string()),
                )),
            },
            None => None,
        };
        match finished {
            Some((out, Ok(()))) => {
                let name = out
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.modal = Modal::None;
                // Listed now rather than when the folder watch notices it.
                if let Some(folder) = self.folder_for(&out) {
                    let _ = self.cmd_tx.send(super::Command::Check(folder));
                }
                self.activity = trf("Saved {}", &[&name]);
                return;
            }
            Some((_, Err(err))) => {
                dialog.error = err;
                dialog.running = None;
            }
            None => {}
        }
        let busy = dialog.running.is_some();
        let response = egui::Modal::new(egui::Id::unique("trim-video"))
            .frame(about::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(440.0);
                about::title_bar(ui, &self.logo, tr("Trim video"), &mut close);
                egui::Frame::new()
                    .inner_margin(theme::DIALOG_MARGIN)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.label(
                            RichText::new(tr(
                                "Saves the part between Start and End as a new video beside this one. The original stays as it is. Nothing is re-encoded, so the copy begins at the key frame at or before Start.",
                            ))
                            .color(theme::muted()),
                        );
                        ui.add_enabled_ui(!busy, |ui| {
                            egui::Grid::new("trim-times")
                                .num_columns(3)
                                .spacing([12.0, 8.0])
                                .show(ui, |ui| {
                                    let duration = dialog.duration;
                                    for (label, value) in
                                        [(tr("Start"), &mut dialog.start), (tr("End"), &mut dialog.end)]
                                    {
                                        ui.label(label);
                                        ui.add(
                                            egui::DragValue::new(value)
                                                .range(0.0..=duration.max(0.0))
                                                .speed(0.1)
                                                .custom_formatter(|secs, _| {
                                                    format!("{} ({secs:.1} s)", format_duration(secs))
                                                }),
                                        );
                                        if let Some(at) = position {
                                            if ui.button(tr("Use playback position")).clicked() {
                                                *value = at.clamp(0.0, duration.max(0.0));
                                            }
                                        } else {
                                            ui.label("");
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                        let length = dialog.end - dialog.start;
                        let ready = length > 0.0 && !busy;
                        if length <= 0.0 {
                            ui.label(
                                RichText::new(tr("The end must come after the start"))
                                    .color(theme::danger()),
                            );
                        } else {
                            ui.label(trf("Length: {}", &[&format_duration(length)]));
                        }
                        if !dialog.error.is_empty() {
                            ui.label(RichText::new(&dialog.error).color(theme::danger()));
                        }
                        theme::dialog_actions(ui, "trim-actions", |ui| {
                            if ui.button(tr("Cancel")).clicked() {
                                close = true;
                            }
                            if busy {
                                theme::spinner(ui, 16.0);
                            }
                            if ui
                                .add_enabled(ready, theme::primary_button(tr("Save copy")))
                                .clicked()
                            {
                                save = true;
                            }
                        });
                    });
            });
        if save {
            let out = crate::video::trimmed_name(&dialog.path);
            let (tx, rx) = crossbeam_channel::bounded(1);
            let (path, start, end, target) =
                (dialog.path.clone(), dialog.start, dialog.end, out.clone());
            let wake = ctx.clone();
            let spawned = std::thread::Builder::new()
                .name("picasso-trim".into())
                .spawn(move || {
                    let _ = tx.send(crate::video::trim_copy(&path, &target, start, end));
                    wake.request_repaint();
                });
            match spawned {
                Ok(_) => {
                    dialog.error.clear();
                    dialog.running = Some((out, rx));
                }
                Err(err) => dialog.error = err.to_string(),
            }
            return;
        }
        // A copy being written finishes on its own; closing only hides it.
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }
}
