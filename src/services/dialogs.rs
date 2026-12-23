use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use rfd::FileDialog;

#[derive(Debug, Clone)]
pub enum DialogResponse {
    OpenFolder(Option<PathBuf>),
    OpenFile(Option<PathBuf>),
    CreateNewFile(Option<PathBuf>),
    SaveAs {
        tab_id: String,
        path: Option<PathBuf>,
    },
}

pub fn spawn_open_folder_dialog(
    sender: Sender<DialogResponse>,
    ctx: egui::Context,
    initial_dir: Option<String>,
) {
    thread::spawn(move || {
        let mut dialog = FileDialog::new();
        if let Some(dir) = initial_dir {
            dialog = dialog.set_directory(dir);
        }
        let result = dialog.pick_folder();
        let _ = sender.send(DialogResponse::OpenFolder(result));
        ctx.request_repaint();
    });
}

pub fn spawn_open_file_dialog(
    sender: Sender<DialogResponse>,
    ctx: egui::Context,
    initial_dir: Option<String>,
) {
    thread::spawn(move || {
        let mut dialog = FileDialog::new();
        if let Some(dir) = initial_dir {
            dialog = dialog.set_directory(dir);
        }
        let result = dialog.pick_file();
        let _ = sender.send(DialogResponse::OpenFile(result));
        ctx.request_repaint();
    });
}

pub fn spawn_create_file_dialog(
    sender: Sender<DialogResponse>,
    ctx: egui::Context,
    initial_dir: Option<String>,
) {
    thread::spawn(move || {
        let mut dialog = FileDialog::new();
        if let Some(dir) = initial_dir {
            dialog = dialog.set_directory(dir);
        }
        let result = dialog.save_file();
        let _ = sender.send(DialogResponse::CreateNewFile(result));
        ctx.request_repaint();
    });
}

pub fn spawn_save_as_dialog(
    sender: Sender<DialogResponse>,
    ctx: egui::Context,
    tab_id: String,
    initial_dir: Option<String>,
    default_name: String,
) {
    thread::spawn(move || {
        let mut dialog = FileDialog::new().set_file_name(&default_name);
        if let Some(dir) = initial_dir {
            dialog = dialog.set_directory(dir);
        }
        let result = dialog.save_file();
        let _ = sender.send(DialogResponse::SaveAs {
            tab_id,
            path: result,
        });
        ctx.request_repaint();
    });
}
