use std::{net::TcpListener, sync::mpsc::Sender};

use cpui::{Keymap, Options, Waker};

use crate::{Command, instance::InstanceRequest};

pub fn options(title: &str) -> Options {
    Options::new(title)
        .size(1180, 780)
        .min_size(900, 600)
        .centered()
        .app_id("moji-notes")
        .keymap(keymap())
}

fn keymap() -> Keymap {
    Keymap::new()
        .bind("mod-n", Command::NewNote)
        .bind("mod-shift-o", Command::OpenFile)
        .bind("mod-o", Command::OpenDirectory)
        .bind("mod-r", Command::Refresh)
        .bind("mod-f", Command::FocusSearch)
        .bind("mod-s", Command::SaveNow)
        .bind("mod-e", Command::TogglePreview)
}

pub fn listen_for_instances(listener: TcpListener, tx: Sender<InstanceRequest>, waker: Waker) {
    std::thread::spawn(move || {
        loop {
            match crate::instance::receive(&listener) {
                Ok(request) => {
                    if tx.send(request).is_err() {
                        break;
                    }
                    waker.wake();
                }
                Err(error) => eprintln!("无法读取已有窗口请求：{error}"),
            }
        }
    });
}
