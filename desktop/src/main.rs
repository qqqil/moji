//! 墨记（Moji）桌面端入口 —— 基于 GPUI Kit 的原生笔记应用骨架。
//!
//! 运行（Linux 桌面环境 / 有显示器与图形驱动）：
//! ```bash
//! cd desktop
//! cargo run
//! ```
//! 编译检查（headless 环境）：
//! ```bash
//! cargo check
//! ```

mod app;
mod clipboard;
mod directory;
mod instance;
mod latex;
mod mermaid;
mod model;
mod session;

use std::{borrow::Cow, path::PathBuf};

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::component::{GlobalState, menu::AppMenuBar};
use gpui_kit::*;

// 快捷键 action：在 `main` 中用 KeyBinding 绑定，在 `app.rs` 的根元素上处理。
gpui_kit::actions!(
    moji,
    [NewNote, FocusSearch, SaveNow, TogglePreview, OpenDirectory]
);

icon_assets!(
    DirectoryIcons,
    [
        Database,
        FileArchive,
        FileCode,
        FileImage,
        FileMusic,
        FileSpreadsheet,
        FileType,
        FileVideoCamera,
        FolderBookmark,
        FolderCode,
        FolderCog,
        Images
    ]
);

struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = DirectoryIcons.load(path)? {
            return Ok(Some(bytes));
        }
        Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(DirectoryIcons.list(path)?);
        Ok(paths)
    }
}

fn build_menus() -> Vec<Menu> {
    vec![Menu {
        name: "文件".into(),
        items: vec![MenuItem::action("打开目录…", OpenDirectory)],
        disabled: false,
    }]
}

fn main() {
    let requested_path = std::env::args_os().nth(1).map(|path| {
        let path = PathBuf::from(path);
        path.canonicalize().unwrap_or(path)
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
    let window_title = opened_file
        .as_ref()
        .map(|file| format!("{} — 墨记", file.note.display_title()))
        .unwrap_or_else(|| "墨记 — 桌面笔记".to_string());

    gpui_kit::application()
        .with_assets(AppAssets)
        .run(move |cx| {
            // 必须先初始化 GPUI Kit（主题、组件、资源）。
            gpui_kit::init(cx);

            cx.set_menus(build_menus());
            GlobalState::global_mut(cx)
                .set_app_menus(build_menus().into_iter().map(|menu| menu.owned()).collect());
            let app_menu_bar = AppMenuBar::new(cx);

            cx.bind_keys([
                KeyBinding::new("cmd-n", NewNote, None),
                KeyBinding::new("ctrl-n", NewNote, None),
                KeyBinding::new("cmd-o", OpenDirectory, None),
                KeyBinding::new("ctrl-o", OpenDirectory, None),
                KeyBinding::new("cmd-f", FocusSearch, None),
                KeyBinding::new("ctrl-f", FocusSearch, None),
                KeyBinding::new("cmd-s", SaveNow, None),
                KeyBinding::new("ctrl-s", SaveNow, None),
                KeyBinding::new("cmd-e", TogglePreview, None),
                KeyBinding::new("ctrl-e", TogglePreview, None),
                KeyBinding::new("cmd-e", TogglePreview, Some("Input")),
                KeyBinding::new("ctrl-e", TogglePreview, Some("Input")),
                KeyBinding::new("cmd-e", TogglePreview, Some("TextView")),
                KeyBinding::new("ctrl-e", TogglePreview, Some("TextView")),
            ]);

            let window_options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(size(px(1180.), px(780.)), cx)),
                window_min_size: Some(gpui_kit::Size {
                    width: px(900.),
                    height: px(600.),
                }),
                ..Default::default()
            };

            gpui_kit::open_window(window_options, cx, move |window, cx| {
                window.activate_window();
                window.set_window_title(&window_title);
                cx.new(move |cx| {
                    app::NotesApp::new(
                        window,
                        cx,
                        opened_file,
                        app_menu_bar.clone(),
                        instance_listener,
                    )
                })
            })
            .expect("打开窗口失败");
        });
}
