//! "Tömörítés zip-be": packs the selected files and folders into a new zip
//! next to them (Z3b). Folders are walked through the host one listing at a
//! time; each file is read and deflated as it arrives, so the window stays
//! responsive. Nothing is overwritten: the zip gets a free name.

use crate::model::{base_name, extension, join};
use fluxos_egui::files::{self, Entry, Error, Pending};
use fluxos_egui::{sys, t, tf, time, FileErrorText};
use fluxos_office::zip::{to_dos, Writer, MAX_WRITE};

/// The format without ZIP64 holds at most this many entries.
const MAX_ENTRIES: usize = 65_000;

/// Already compressed formats are stored as they are (deflating them only costs time).
fn worth_deflating(name: &str) -> bool {
    !matches!(
        extension(name).as_str(),
        "zip" | "jpg" | "jpeg" | "png" | "gif" | "webp" | "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "epub"
            | "mp3" | "ogg" | "opus" | "m4a" | "mp4" | "webm" | "gz" | "7z" | "rar" | "pdf"
    )
}

fn dos(ms: f64) -> (u16, u16) {
    if ms <= 0.0 {
        return to_dos(1980, 1, 1, 0, 0, 0);
    }
    let d = time::from_unix_ms(ms + sys::tz_offset_min() as f64 * 60_000.0);
    to_dos(d.date.year, d.date.month, d.date.day, d.hour, d.minute, d.second)
}

/// The name a new zip gets for these selected names in `dir`.
pub fn zip_name(dir: &str, selected: &[Entry]) -> String {
    let stem = match selected {
        [one] if one.is_dir => one.name.clone(),
        [one] => match one.name.rfind('.') {
            Some(i) if i > 0 => one.name[..i].to_string(),
            _ => one.name.clone(),
        },
        _ if dir.is_empty() || dir.starts_with('@') && !dir.contains('/') => t("Archívum").to_string(),
        _ => base_name(dir).to_string(),
    };
    format!("{stem}.zip")
}

struct Item {
    path: String,
    rel: String,
    is_dir: bool,
    modified_ms: f64,
}

enum Step {
    List(Item, Pending<Vec<Entry>>),
    Read(Item, Pending<Vec<u8>>),
    Write(Pending<()>),
}

pub struct Compress {
    /// Where the zip is written.
    pub target: String,
    todo: Vec<Item>,
    step: Option<Step>,
    writer: Option<Writer>,
    /// Bytes read so far.
    pub bytes: u64,
    pub files: usize,
    /// Set when it ended: Ok(message) or Err(message).
    pub result: Option<Result<String, String>>,
}

impl Compress {
    pub fn new(dir: &str, selected: &[Entry], out_name: &str) -> Self {
        let mut todo: Vec<Item> = selected
            .iter()
            .map(|e| Item { path: join(dir, &e.name), rel: e.name.clone(), is_dir: e.is_dir, modified_ms: e.modified_ms })
            .collect();
        todo.reverse(); // taken from the end
        Compress {
            target: join(dir, out_name),
            todo,
            step: None,
            writer: Some(Writer::new()),
            bytes: 0,
            files: 0,
            result: None,
        }
    }

    fn fail(&mut self, msg: String) {
        self.result = Some(Err(msg));
        self.step = None;
        self.todo.clear();
        self.writer = None;
    }

    /// Advances as far as it can without waiting. True while it runs.
    pub fn update(&mut self) -> bool {
        let start = sys::now_ms();
        while self.result.is_none() && sys::now_ms() - start < 40.0 {
            match &mut self.step {
                Some(Step::List(_, p)) => {
                    let Some(r) = p.poll() else { return true };
                    let Some(Step::List(item, _)) = self.step.take() else { unreachable!() };
                    match r {
                        Ok(mut entries) => {
                            entries.sort_by(|a, b| b.name.cmp(&a.name));
                            self.todo.extend(entries.into_iter().map(|e| Item {
                                path: join(&item.path, &e.name),
                                rel: format!("{}/{}", item.rel, e.name),
                                is_dir: e.is_dir,
                                modified_ms: e.modified_ms,
                            }));
                        }
                        Err(e) => self.fail(format!("{}: {}", item.rel, e.text())),
                    }
                }
                Some(Step::Read(_, p)) => {
                    let Some(r) = p.poll() else { return true };
                    let Some(Step::Read(item, _)) = self.step.take() else { unreachable!() };
                    match r {
                        Ok(bytes) => {
                            self.bytes += bytes.len() as u64;
                            let w = self.writer.as_mut().expect("writer while running");
                            if w.len() + bytes.len() > MAX_WRITE {
                                self.fail(t("A zip-fájl túl nagy lenne (legfeljebb 2 GB).").into());
                                continue;
                            }
                            w.add_at(&item.rel, &bytes, worth_deflating(&item.rel), dos(item.modified_ms));
                            self.files += 1;
                        }
                        Err(e) => self.fail(format!("{}: {}", item.rel, e.text())),
                    }
                }
                Some(Step::Write(p)) => {
                    let Some(r) = p.poll() else { return true };
                    self.step = None;
                    self.result = Some(match r {
                        Ok(()) => Ok(tf("Tömörítve: {0} ({1} fájl)", &[&base_name(&self.target), &self.files])),
                        Err(e) => Err(format!("{}: {}", base_name(&self.target), e.text())),
                    });
                }
                None => {
                    if self.writer.as_ref().is_some_and(|w| w.count() >= MAX_ENTRIES) {
                        self.fail(t("Túl sok fájl egy zip-fájlhoz.").into());
                        continue;
                    }
                    match self.todo.pop() {
                        Some(item) if item.is_dir => {
                            self.writer.as_mut().expect("writer while running").add_dir(&item.rel, dos(item.modified_ms));
                            let p = files::list(&item.path);
                            self.step = Some(Step::List(item, p));
                        }
                        Some(item) => {
                            let p = files::read(&item.path);
                            self.step = Some(Step::Read(item, p));
                        }
                        None => {
                            let bytes = self.writer.take().expect("writer while running").finish();
                            self.step = Some(Step::Write(files::write(&self.target, &bytes)));
                        }
                    }
                }
            }
        }
        self.result.is_none()
    }

    /// The error a cancelled run reports.
    pub fn cancel(&mut self) {
        self.fail(Error::Cancelled.text().into());
    }
}
