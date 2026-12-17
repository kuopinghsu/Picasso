//! Moving or copying photos to another folder. Files with the same name
//! already there are replaced, kept beside with a number, or skipped, as the
//! user picks. A moved photo keeps its stars, captions, albums, and edits
//! when it lands in the library, and they are kept in the archive when it
//! leaves it, as for a photo whose folder is removed.

use std::path::{Path, PathBuf};

use crossbeam_channel::Receiver;
use eframe::egui::{self, RichText};

use crate::i18n::{tr, trf};

use super::{about, theme, Command, Modal, PicassoApp};

/// What to do with a file whose name is taken in the folder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Clash {
    Replace,
    KeepBoth,
    Skip,
}

pub(super) struct TransferDialog {
    plan: Plan,
    /// File names already in the folder.
    clashes: Vec<String>,
    choice: Clash,
}

/// Photos to move or copy to `dest`, as (id, path).
#[derive(Clone)]
struct Plan {
    files: Vec<(i64, PathBuf)>,
    dest: PathBuf,
    copy: bool,
}

/// What happened to one file.
#[derive(Debug, PartialEq)]
enum Done {
    Moved(i64, PathBuf),
    Copied(PathBuf),
    /// A file of the library was replaced by this one.
    Replaced(PathBuf),
    Skipped,
    Failed(String, String),
}

/// A move or copy running in the background.
pub(super) struct TransferRun {
    copy: bool,
    count: usize,
    /// Where the files came from and went, to look at again if the run
    /// ends without saying what it did.
    sources: Vec<PathBuf>,
    dest: PathBuf,
    rx: Receiver<Vec<Done>>,
}

impl PicassoApp {
    /// Asks for a folder, then moves or copies the photos `ids` into it.
    pub(super) fn start_transfer(&mut self, ids: Vec<i64>, copy: bool) {
        if self.transfer.is_some() {
            self.activity = tr("Wait for the files being moved or copied").to_string();
            return;
        }
        let files: Vec<(i64, PathBuf)> = ids
            .iter()
            .filter_map(|id| {
                let photo = match self.index_of(*id) {
                    Some(index) => self.photos.get(index).cloned(),
                    None => self.db.photo(*id),
                }?;
                Some((*id, PathBuf::from(photo.path)))
            })
            .collect();
        let Some(first) = files.first() else {
            return;
        };
        let title = if copy {
            tr("Copy to folder")
        } else {
            tr("Move to folder")
        };
        let mut picker = rfd::FileDialog::new().set_title(title);
        if let Some(dir) = first.1.parent() {
            picker = picker.set_directory(dir);
        }
        let Some(dest) = picker.pick_folder() else {
            return;
        };
        let dest = dest.canonicalize().unwrap_or(dest);
        let plan = Plan { files, dest, copy };
        let clashes = clashes(&plan);
        if clashes.is_empty() {
            self.run_transfer(plan, Clash::KeepBoth);
        } else {
            self.modal = Modal::Transfer(TransferDialog {
                plan,
                clashes,
                choice: Clash::KeepBoth,
            });
        }
    }

    pub(super) fn transfer_modal(&mut self, ctx: &egui::Context) {
        let Modal::Transfer(dialog) = &mut self.modal else {
            return;
        };
        let mut close = false;
        let mut go = false;
        let response = egui::Modal::new(egui::Id::unique("transfer-clash"))
            .frame(about::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(theme::scaled(460.0));
                about::title_bar(ui, &self.logo, tr("Files with the same name"), &mut close);
                egui::Frame::new()
                    .inner_margin(theme::DIALOG_MARGIN)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let folder = dialog.plan.dest.display().to_string();
                        let count = dialog.clashes.len();
                        let intro = if count == 1 {
                            trf("{} already has a file with this name:", &[&folder])
                        } else {
                            trf(
                                "{} already has {} files with these names:",
                                &[&folder, &count],
                            )
                        };
                        ui.label(RichText::new(intro).color(theme::muted()));
                        egui::ScrollArea::vertical()
                            .max_height(120.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for name in &dialog.clashes {
                                    ui.label(name);
                                }
                            });
                        theme::radio_value(
                            ui,
                            &mut dialog.choice,
                            Clash::KeepBoth,
                            tr("Keep both, adding a number to the new name"),
                        );
                        theme::radio_value(
                            ui,
                            &mut dialog.choice,
                            Clash::Replace,
                            tr("Replace the files in the folder"),
                        );
                        theme::radio_value(
                            ui,
                            &mut dialog.choice,
                            Clash::Skip,
                            tr("Skip these files"),
                        );
                        theme::dialog_actions(ui, "transfer-actions", |ui| {
                            if ui.button(tr("Cancel")).clicked() {
                                close = true;
                            }
                            let label = if dialog.plan.copy {
                                tr("Copy")
                            } else {
                                tr("Move")
                            };
                            if ui.add(theme::primary_button(label)).clicked() {
                                go = true;
                            }
                        });
                    });
            });
        if go {
            let Modal::Transfer(dialog) = std::mem::replace(&mut self.modal, Modal::None) else {
                return;
            };
            self.run_transfer(dialog.plan, dialog.choice);
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    fn run_transfer(&mut self, plan: Plan, clash: Clash) {
        let (tx, rx) = crossbeam_channel::bounded(1);
        let count = plan.files.len();
        let copy = plan.copy;
        let sources: Vec<PathBuf> = plan.files.iter().map(|(_, path)| path.clone()).collect();
        let dest = plan.dest.clone();
        let spawned = std::thread::Builder::new()
            .name("picasso-transfer".into())
            .spawn(move || {
                let _ = tx.send(transfer(&plan, clash));
            });
        if let Err(err) = spawned {
            self.activity = err.to_string();
            return;
        }
        self.activity = trf(
            if copy {
                "Copying {} files…"
            } else {
                "Moving {} files…"
            },
            &[&count],
        );
        self.transfer = Some(TransferRun {
            copy,
            count,
            sources,
            dest,
            rx,
        });
    }

    /// Brings the library up to date once a move or copy has finished.
    pub(super) fn pump_transfer(&mut self, ctx: &egui::Context) {
        let Some(run) = &self.transfer else {
            return;
        };
        let results = match run.rx.try_recv() {
            Ok(results) => results,
            Err(crossbeam_channel::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
                return;
            }
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                // The run ended without a word: a scan finds what it did,
                // and the user is told it didn't finish.
                let (count, dest) = (run.count, run.dest.clone());
                let folders: std::collections::HashSet<i64> = run
                    .sources
                    .iter()
                    .filter_map(|source| self.folder_for(source))
                    .chain(self.folder_for(&dest))
                    .collect();
                self.transfer = None;
                for folder in folders {
                    let _ = self.cmd_tx.send(Command::Check(folder));
                }
                // Some files may have been moved or copied before it stopped.
                self.activity = trf(
                    "The move or copy of {} files stopped before it finished. Their folders are checked again to find what was done.",
                    &[&count],
                );
                self.reload();
                return;
            }
        };
        let (copy, count) = (run.copy, run.count);
        self.transfer = None;
        let mut moves = Vec::new();
        let mut left = Vec::new();
        let mut check = std::collections::HashSet::new();
        let mut done = 0;
        let mut failed = Vec::new();
        for result in results {
            match result {
                Done::Moved(id, to) => {
                    done += 1;
                    // A photo of the library it replaced gives way to it.
                    left.extend(
                        self.library_photos_at(&to)
                            .into_iter()
                            .filter(|other| *other != id),
                    );
                    // A folder excluded from scanning is out of the library too.
                    let left_out = self.excluded.iter().any(|(dir, _)| to.starts_with(dir));
                    match self.folder_for(&to).filter(|_| !left_out) {
                        Some(folder) => {
                            let name = to
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            moves.push((id, to.to_string_lossy().into_owned(), name, folder));
                        }
                        // Out of the library: its stars and edits are archived.
                        None => left.push(id),
                    }
                }
                Done::Copied(to) => {
                    done += 1;
                    check.extend(self.folder_for(&to));
                }
                Done::Replaced(to) => {
                    done += 1;
                    // The library's photo there is now another file.
                    left.extend(self.library_photos_at(&to));
                    check.extend(self.folder_for(&to));
                }
                Done::Skipped => {}
                Done::Failed(name, err) => failed.push(format!("{name}: {err}")),
            }
        }
        if !left.is_empty() {
            self.db.delete_photos(&left);
        }
        if !moves.is_empty() && self.db.move_photos(&moves).is_err() {
            // The scan finds them where they are now.
            check.extend(moves.iter().map(|(_, _, _, folder)| *folder));
        }
        for folder in check {
            let _ = self.cmd_tx.send(Command::Check(folder));
        }
        self.activity = if let Some(first) = failed.first() {
            trf(
                "Couldn't move or copy {} of {} files. {}",
                &[&failed.len(), &count, first],
            )
        } else if copy {
            trf("Copied {} files", &[&done])
        } else {
            trf("Moved {} files", &[&done])
        };
        self.reload();
    }
}

impl PicassoApp {
    /// The library's photos whose file is `path`: on macOS and Windows, one
    /// whose name differs only in case is the same file.
    fn library_photos_at(&self, path: &Path) -> Vec<i64> {
        let text = path.to_string_lossy();
        if cfg!(any(target_os = "macos", windows)) {
            self.folder_for(path)
                .map(|folder| self.db.photo_ids_at_any_case(folder, &text))
                .unwrap_or_default()
        } else {
            self.db.photo_id_at(&text).into_iter().collect()
        }
    }
}

/// The names of the files in `plan` already in its folder, each once.
fn clashes(plan: &Plan) -> Vec<String> {
    let mut names: Vec<String> = plan
        .files
        .iter()
        .filter_map(|(_, path)| {
            let name = path.file_name()?;
            let target = plan.dest.join(name);
            (target.exists() && !same_file(path, &target))
                .then(|| name.to_string_lossy().into_owned())
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    names.retain(|name| seen.insert(name.clone()));
    names
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// `path` as the file system tells names apart: macOS and Windows take
/// `IMG.jpg` and `img.JPG` for the same file.
fn name_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(any(target_os = "macos", windows)) {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

/// `name` in `dir` with ` (2)`, ` (3)`, and so on before its extension, the
/// first that is free.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|candidate| !candidate.exists())
        .expect("a free name")
}

/// Moves or copies every file of `plan`, one at a time. A file never
/// replaces one put there earlier in the same run: two photos of the same
/// name from different folders are both kept.
fn transfer(plan: &Plan, clash: Clash) -> Vec<Done> {
    let mut written = std::collections::HashSet::new();
    plan.files
        .iter()
        .map(|(id, from)| {
            let Some(name) = from.file_name() else {
                return Done::Skipped;
            };
            let mut target = plan.dest.join(name);
            let mut replaced = false;
            if same_file(from, &target) {
                // Already there: a move has nothing to do, and a copy keeps both.
                if !plan.copy {
                    return Done::Skipped;
                }
                target = free_name(&plan.dest, &name.to_string_lossy());
            } else if written.contains(&name_key(&target)) {
                target = free_name(&plan.dest, &name.to_string_lossy());
            } else if target.exists() {
                match clash {
                    Clash::Skip => return Done::Skipped,
                    Clash::KeepBoth => target = free_name(&plan.dest, &name.to_string_lossy()),
                    Clash::Replace => replaced = true,
                }
            }
            let result = if plan.copy {
                std::fs::copy(from, &target).map(|_| ())
            } else {
                move_file(from, &target)
            };
            if result.is_ok() {
                written.insert(name_key(&target));
            }
            match result {
                Err(err) => Done::Failed(name.to_string_lossy().into_owned(), err.to_string()),
                Ok(()) if plan.copy && replaced => Done::Replaced(target),
                Ok(()) if plan.copy => Done::Copied(target),
                Ok(()) => Done::Moved(*id, target),
            }
        })
        .collect()
}

/// Renames `from` to `to`, or copies it and removes the original when they
/// are on different drives. The copy is written under a name of its own
/// first, so a failed copy never leaves half a file at `to` nor harms one
/// there, and a file whose original can't be removed isn't left twice.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => {
            let partial = to.with_extension(format!("partial-{}", std::process::id()));
            let undo = |err| {
                let _ = std::fs::remove_file(&partial);
                Err(err)
            };
            if let Err(err) = std::fs::copy(from, &partial) {
                return undo(err);
            }
            if let Err(err) = std::fs::remove_file(from) {
                return undo(err);
            }
            std::fs::rename(&partial, to).inspect_err(|_| {
                // The original is gone: put the copy back where it was, so
                // the photo isn't left only under the partial name.
                if std::fs::copy(&partial, from).is_ok() {
                    let _ = std::fs::remove_file(&partial);
                }
            })
        }
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_move_or_copy_and_names_in_use_are_kept_replaced_or_skipped() {
        let dir = std::env::temp_dir().join(format!("picasso-transfer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (from, dest) = (dir.join("from"), dir.join("dest"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        for name in ["a.jpg", "b.jpg", "c.jpg"] {
            std::fs::write(from.join(name), name).unwrap();
        }
        std::fs::write(dest.join("b.jpg"), "old b").unwrap();
        let plan = |copy| Plan {
            files: ["a.jpg", "b.jpg"]
                .iter()
                .enumerate()
                .map(|(id, name)| (id as i64, from.join(name)))
                .collect(),
            dest: dest.clone(),
            copy,
        };
        assert_eq!(clashes(&plan(true)), ["b.jpg"]);

        let copied = transfer(&plan(true), Clash::KeepBoth);
        assert_eq!(
            copied,
            [
                Done::Copied(dest.join("a.jpg")),
                Done::Copied(dest.join("b (2).jpg"))
            ]
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("b.jpg")).unwrap(),
            "old b"
        );

        assert_eq!(transfer(&plan(true), Clash::Skip)[1], Done::Skipped);

        let moved = transfer(&plan(false), Clash::Replace);
        assert_eq!(
            moved,
            [
                Done::Moved(0, dest.join("a.jpg")),
                Done::Moved(1, dest.join("b.jpg"))
            ]
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("b.jpg")).unwrap(),
            "b.jpg"
        );
        assert!(!from.join("a.jpg").exists() && !from.join("b.jpg").exists());

        // A copy into the folder the photo is in keeps both.
        let here = Plan {
            files: vec![(2, from.join("c.jpg"))],
            dest: from.clone(),
            copy: true,
        };
        assert_eq!(
            transfer(&here, Clash::Replace),
            [Done::Copied(from.join("c (2).jpg"))]
        );

        // Two photos of one name from different folders: Replace takes the
        // folder's file, and the second is kept beside the first.
        let other = dir.join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("c.jpg"), "other c").unwrap();
        std::fs::write(dest.join("c.jpg"), "old c").unwrap();
        let twins = Plan {
            files: vec![(3, from.join("c.jpg")), (4, other.join("c.jpg"))],
            dest: dest.clone(),
            copy: true,
        };
        assert_eq!(clashes(&twins), ["c.jpg"]);
        assert_eq!(
            transfer(&twins, Clash::Replace),
            [
                Done::Replaced(dest.join("c.jpg")),
                Done::Copied(dest.join("c (2).jpg"))
            ]
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("c.jpg")).unwrap(),
            "c.jpg"
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("c (2).jpg")).unwrap(),
            "other c"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
