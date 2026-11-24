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
mod latex;
mod mermaid;
mod model;
mod session;

use gpui_kit::component::{GlobalState, menu::AppMenuBar};
use gpui_kit::*;

// 快捷键 action：在 `main` 中用 KeyBinding 绑定，在 `app.rs` 的根元素上处理。
gpui_kit::actions!(
    moji,
    [NewNote, FocusSearch, SaveNow, TogglePreview, OpenDirectory]
);

fn build_menus() -> Vec<Menu> {
    vec![Menu {
        name: "文件".into(),
        items: vec![MenuItem::action("打开目录…", OpenDirectory)],
        disabled: false,
    }]
}

fn main() {
    let opened_file = std::env::args_os().nth(1).map(|path| {
        model::open_markdown(std::path::PathBuf::from(path)).unwrap_or_else(|error| {
            eprintln!("无法打开 Markdown 文件：{error}");
            std::process::exit(1);
        })
    });
    let window_title = opened_file
        .as_ref()
        .map(|file| format!("{} — 墨记", file.note.display_title()))
        .unwrap_or_else(|| "墨记 — 桌面笔记".to_string());

    gpui_kit::application().run(move |cx| {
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
            cx.new(move |cx| app::NotesApp::new(window, cx, opened_file, app_menu_bar.clone()))
        })
        .expect("打开窗口失败");
    });
}
