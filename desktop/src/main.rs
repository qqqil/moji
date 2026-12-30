#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod clipboard;
mod directory;
mod instance;
mod latex;
mod markdown;
mod mermaid;
mod model;
mod session;
mod update;
mod windows;

use std::path::PathBuf;

use app::MojiApp;

cpui::actions! {
    pub enum Command {
        NewNote = "new-note",
        FocusSearch = "focus-search",
        SaveNow = "save-now",
        TogglePreview = "toggle-preview",
        OpenFile = "open-file",
        OpenDirectory = "open-directory",
        Refresh = "refresh",
        CheckUpdate = "check-update",
    }
}

fn main() {
    let requested_path = std::env::args_os().nth(1).map(|path| {
        let path = PathBuf::from(path);
        model::canonicalize(&path).unwrap_or(path)
    });
    if instance::forward_to_existing(requested_path.as_deref()) {
        return;
    }
    let instance_listener = match instance::listen() {
        Some(listener) => Some(listener),
        None if instance::forward_to_existing(requested_path.as_deref()) => return,
        None => None,
    };
    let opened_file = requested_path.map(|path| {
        model::open_markdown(path).unwrap_or_else(|error| {
            eprintln!("无法打开 Markdown 文件：{error}");
            std::process::exit(1);
        })
    });

    let app = MojiApp::new(opened_file, instance_listener);
    if let Err(error) = cpui::run(windows::options("墨记 — 桌面笔记"), app) {
        eprintln!("无法启动墨记：{error}");
        std::process::exit(1);
    }
}
