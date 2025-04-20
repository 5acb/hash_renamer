use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;

use eframe::egui;
use rfd::FileDialog;
use sha2::{Digest, Sha256};

struct MyApp {
    selected_dir: Option<PathBuf>,
    status: Arc<Mutex<String>>,
    is_running: Arc<AtomicBool>,
    progress: Arc<Mutex<f32>>,
    current_file: Arc<Mutex<String>>,
}

impl Default for MyApp {
    fn default() -> Self {
        Self {
            selected_dir: None,
            status: Arc::new(Mutex::new("Choose a directory to begin renaming.".to_string())),
            is_running: Arc::new(AtomicBool::new(false)),
            progress: Arc::new(Mutex::new(0.0)),
            current_file: Arc::new(Mutex::new(String::new())),
        }
    }
}

impl eframe::App for MyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("SHA256 Renamer");

            if ui.button("Select Directory").clicked() {
                if let Some(path) = FileDialog::new().pick_folder() {
                    self.selected_dir = Some(path);
                    *self.status.lock().unwrap() = "Directory selected. Click 'Rename Files' to proceed.".to_string();
                }
            }

            if let Some(path) = &self.selected_dir {
                ui.label(format!("Selected: {}", path.display()));
            }

            let progress = *self.progress.lock().unwrap();
            ui.add(egui::ProgressBar::new(progress).show_percentage());

            let current_file = self.current_file.lock().unwrap();
            if !current_file.is_empty() {
                ui.label(format!("Current file: {}", current_file));
            }

            if !self.is_running.load(Ordering::SeqCst) {
                if ui.button("Rename Files").clicked() {
                    if let Some(path) = self.selected_dir.clone() {
                        *self.status.lock().unwrap() = "Renaming in progress...".to_string();
                        self.is_running.store(true, Ordering::SeqCst);
                        self.progress.lock().unwrap().clone_from(&0.0);

                        let status = self.status.clone();
                        let running = self.is_running.clone();
                        let progress = self.progress.clone();
                        let current_file = self.current_file.clone();

                        thread::spawn(move || {
                            let result = rename_files_in_directory(&path, &running, &progress, &current_file);
                            let mut status = status.lock().unwrap();
                            *status = match result {
                                Ok(_) => "Renaming complete.".to_string(),
                                Err(e) => format!("Error: {}", e),
                            };
                            running.store(false, Ordering::SeqCst);
                        });
                    }
                }
            } else {
                if ui.button("Abort").clicked() {
                    self.is_running.store(false, Ordering::SeqCst);
                    *self.status.lock().unwrap() = "Aborting...".to_string();
                }
            }

            ui.label(&*self.status.lock().unwrap());
        });

        ctx.request_repaint();
    }
}

fn compute_sha256_hash(file_path: &PathBuf) -> Result<String, std::io::Error> {
    let file = File::open(file_path)?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];

    loop {
        let bytes_read = reader.read(&mut buffer)?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }

    Ok(hex::encode(hasher.finalize()))
}

fn rename_files_in_directory(
    dir_path: &PathBuf,
    running: &AtomicBool,
    progress: &Mutex<f32>,
    current_file: &Mutex<String>,
) -> Result<(), std::io::Error> {
    let entries: Vec<_> = fs::read_dir(dir_path)?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .collect();

    let total = entries.len() as f32;

    for (i, entry) in entries.into_iter().enumerate() {
        if !running.load(Ordering::SeqCst) {
            break;
        }

        let path = entry.path();
        {
            let mut name = current_file.lock().unwrap();
            *name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        }

        let hash = compute_sha256_hash(&path)?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let new_file_name = if ext.is_empty() {
            format!("{}", hash.to_lowercase())
        } else {
            format!("{}.{}", hash.to_lowercase(), ext.to_lowercase())
        };
        let new_path = path.with_file_name(new_file_name);
        fs::rename(&path, new_path)?;

        let mut prog = progress.lock().unwrap();
        *prog = (i + 1) as f32 / total;
    }

    Ok(())
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "SHA256 Renamer GUI",
        options,
        Box::new(|_cc| Ok(Box::new(MyApp::default()))),
    )
}

