//! 墨记桌面端主视图。
//!
//! 布局：左侧 Sidebar（搜索 + 置顶/全部笔记列表 + 新建按钮），
//! 右侧工具栏（标题 / 置顶 / 预览 / 删除 / 保存状态）+ 编辑器 / Markdown 预览 + 状态栏。

use std::{fs, path::PathBuf, time::Duration};

use gpui_kit::base::async_util::{Sender, unbounded};
use gpui_kit::component::{
    button::*,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    sidebar::{
        Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenuItem,
    },
    status_bar::StatusBar,
    text::{TextView, TextViewState},
    *,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::directory::{DirectoryNode, OpenDirectory};
use crate::latex::LatexPlugin;
use crate::mermaid::MermaidPlugin;
use crate::model::{InMemoryRepo, Note, NotesRepo, OpenedFile, now_secs};
use crate::{FocusSearch, NewNote, OpenDirectory as OpenDirectoryAction, SaveNow, TogglePreview};

const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(120);
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(160);

/// 自动保存状态，展示在工具栏与状态栏。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveStatus {
    Saved,
    Saving,
    Error,
}

impl SaveStatus {
    fn label(self) -> &'static str {
        match self {
            SaveStatus::Saved => "已保存",
            SaveStatus::Saving => "保存中…",
            SaveStatus::Error => "保存失败",
        }
    }
}

struct ExternalFile {
    note_id: u64,
    path: PathBuf,
}

struct SaveRequest {
    generation: u64,
    path: PathBuf,
    content: String,
}

pub struct NotesApp {
    /// 数据层。默认内存仓库；后续可换成 REST 后端（见 model.rs 末尾）。
    repo: Box<dyn NotesRepo>,
    /// 当前视图使用的笔记缓存（与 repo 同步）。
    notes: Vec<Note>,
    selected_id: Option<u64>,
    external_file: Option<ExternalFile>,
    directory: Option<OpenDirectory>,
    directory_loading: bool,
    directory_error: Option<String>,
    directory_prompt: bool,
    directory_input: Entity<InputState>,

    search: Entity<InputState>,
    title: Entity<InputState>,
    editor: Entity<TextareaState>,
    preview_state: Entity<TextViewState>,
    mermaid: MermaidPlugin,
    latex_block: LatexPlugin,
    latex_inline: LatexPlugin,

    preview: bool,
    resizing: bool,
    resize_focus: Option<FocusHandle>,
    dark: bool,
    save_status: SaveStatus,
    save_generation: u64,
    save_sender: Sender<SaveRequest>,

    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _preview_task: Option<Task<()>>,
    _resize_task: Option<Task<()>>,
    _directory_task: Option<Task<()>>,
    _file_task: Option<Task<()>>,
    _save_task: Option<Task<()>>,
    _write_task: Task<()>,
}

impl NotesApp {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        opened_file: Option<OpenedFile>,
    ) -> Self {
        let mut repo: Box<dyn NotesRepo> = Box::new(InMemoryRepo::seeded());
        let opened_id = opened_file.as_ref().map(|file| file.note.id);
        let external_file = opened_file.as_ref().map(|file| ExternalFile {
            note_id: file.note.id,
            path: file.path.clone(),
        });
        if let Some(file) = opened_file {
            repo.update(file.note);
        }
        let mut notes = repo.list();
        notes.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(b.updated_at.cmp(&a.updated_at))
        });
        let first = opened_id
            .and_then(|id| notes.iter().find(|note| note.id == id).cloned())
            .or_else(|| notes.first().cloned());

        let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索笔记"));
        let directory_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入目录路径，按 Enter 打开")
                .default_value(std::env::var("HOME").unwrap_or_else(|_| "/".to_string()))
        });
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("未命名笔记")
                .default_value(first.as_ref().map(|n| n.title.clone()).unwrap_or_default())
        });
        let initial_text = first
            .as_ref()
            .map(|note| note.content.clone())
            .unwrap_or_default();
        let editor = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("开始写作…支持 Markdown 语法")
                .default_value(initial_text.clone())
        });
        let preview_state = cx.new(|cx| {
            TextViewState::markdown(&initial_text, cx)
                .selectable(true)
                .scrollable(true)
        });
        let mermaid = MermaidPlugin::new(&preview_state);
        let latex_block = LatexPlugin::block(&preview_state);
        let latex_inline = LatexPlugin::inline(&preview_state);

        let (save_sender, save_receiver) = unbounded::<SaveRequest>();
        let _write_task = cx.spawn(async move |this, cx| {
            while let Ok(request) = save_receiver.recv().await {
                let generation = request.generation;
                let result = cx
                    .background_spawn(async move {
                        fs::write(&request.path, &request.content).map_err(|error| {
                            format!("无法保存 Markdown 文件 {}：{error}", request.path.display())
                        })
                    })
                    .await;
                if let Err(error) = &result {
                    eprintln!("{error}");
                }
                let _ = this.update(cx, |this, cx| {
                    if this.save_generation == generation {
                        this.save_status = if result.is_ok() {
                            SaveStatus::Saved
                        } else {
                            SaveStatus::Error
                        };
                        cx.notify();
                    }
                });
            }
        });

        let focus_handle = cx.focus_handle();

        let _subscriptions = vec![
            cx.observe_window_bounds(window, |this, window, cx| {
                this.on_window_resize(window, cx);
            }),
            cx.subscribe_in(
                &search,
                window,
                |_this, _state, _ev: &InputEvent, _window, cx| {
                    // 搜索框内容变化时重新过滤列表。
                    cx.notify();
                },
            ),
            cx.subscribe_in(
                &directory_input,
                window,
                |this, _state, ev: &InputEvent, window, cx| {
                    if matches!(ev, InputEvent::PressEnter { .. }) {
                        this.on_directory_submit(window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &title,
                window,
                |this, state, ev: &InputEvent, _window, cx| {
                    if matches!(ev, InputEvent::Change) {
                        let value = state.read(cx).value();
                        this.on_title_input(value, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &editor,
                window,
                |this, state, ev: &InputEvent, _window, cx| {
                    if matches!(ev, InputEvent::Change) {
                        let value = state.read(cx).value();
                        this.on_content_input(value, cx);
                    }
                },
            ),
        ];

        // 启动后把焦点放到搜索框，方便直接输入关键字。
        let search_for_focus = search.clone();
        window.defer(cx, move |window, cx| {
            search_for_focus.update(cx, |state, cx| state.focus(window, cx));
        });

        Self {
            repo,
            notes,
            selected_id: first.map(|n| n.id),
            external_file,
            directory: None,
            directory_loading: false,
            directory_error: None,
            directory_prompt: false,
            directory_input,
            search,
            title,
            editor,
            preview_state,
            mermaid,
            latex_block,
            latex_inline,
            preview: false,
            resizing: false,
            resize_focus: None,
            dark: false,
            save_status: SaveStatus::Saved,
            save_generation: 0,
            save_sender,
            focus_handle,
            _subscriptions,
            _preview_task: None,
            _resize_task: None,
            _directory_task: None,
            _file_task: None,
            _save_task: None,
            _write_task,
        }
    }

    fn selected_note(&self) -> Option<&Note> {
        let id = self.selected_id?;
        self.notes.iter().find(|n| n.id == id)
    }

    fn set_preview_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self._preview_task = None;
        self.preview_state
            .update(cx, |state, cx| state.set_text(text, cx));
    }

    fn on_window_resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_resizing = self.resizing;
        if !was_resizing {
            self.resize_focus = window.focused(cx);
        }
        self.resizing = true;
        self._resize_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(RESIZE_DEBOUNCE).await;
            let focus = this
                .update_in(cx, |this, _window, cx| {
                    this.resizing = false;
                    cx.notify();
                    this.resize_focus.take()
                })
                .ok()
                .flatten();
            cx.background_executor()
                .timer(Duration::from_millis(50))
                .await;
            if let Some(focus) = focus {
                let _ = this.update_in(cx, move |_, window, cx| focus.focus(window, cx));
            }
        }));
        if !was_resizing {
            cx.notify();
        }
    }

    fn select_note(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.notes.iter().find(|n| n.id == id).cloned() else {
            return;
        };
        self.selected_id = Some(id);
        window.set_window_title(&format!("{} — 墨记", note.display_title()));
        self.title.update(cx, |state, cx| {
            state.set_value(note.title.clone(), window, cx)
        });
        self.editor.update(cx, |state, cx| {
            state.set_value(note.content.clone(), window, cx)
        });
        self.set_preview_text(&note.content, cx);
        self.save_status = SaveStatus::Saved;
        cx.notify();
    }

    fn apply_opened_file(&mut self, file: OpenedFile, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title(&format!("{} — 墨记", file.note.display_title()));
        self.external_file = Some(ExternalFile {
            note_id: file.note.id,
            path: file.path.clone(),
        });
        self.selected_id = Some(file.note.id);
        self.repo.update(file.note.clone());
        self.notes = self.repo.list();
        self.title.update(cx, |state, cx| {
            state.set_value(file.note.title.clone(), window, cx)
        });
        self.editor.update(cx, |state, cx| {
            state.set_value(file.note.content.clone(), window, cx)
        });
        self.set_preview_text(&file.note.content, cx);
        self.preview = false;
        self.directory_error = None;
        self.save_status = SaveStatus::Saved;
        cx.notify();
    }

    fn open_directory_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .external_file
            .as_ref()
            .is_some_and(|file| file.path == path)
        {
            return;
        }
        self._save_task = None;
        self.persist(cx);
        let display_path = path.clone();
        self._file_task = Some(cx.spawn_in(window, async move |this, window| {
            let result = window
                .background_executor()
                .spawn(async move { crate::model::open_markdown(path) })
                .await;
            let _ = this.update_in(window, |this, window, cx| match result {
                Ok(file) => this.apply_opened_file(file, window, cx),
                Err(error) => {
                    this.directory_error =
                        Some(format!("打开文件失败 {}：{error}", display_path.display()));
                    cx.notify();
                }
            });
        }));
    }

    fn on_open_directory_action(
        &mut self,
        _: &OpenDirectoryAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_directory(window, cx);
    }

    fn on_open_directory_click(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_directory(window, cx);
    }

    fn open_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.directory_prompt = true;
        self.directory_loading = false;
        self.directory_error = None;
        let input = self.directory_input.clone();
        cx.spawn_in(window, async move |_, window| {
            window
                .background_executor()
                .timer(Duration::from_millis(50))
                .await;
            let _ = window.update(|window, cx| {
                input.update(cx, |state, cx| state.focus(window, cx));
            });
        })
        .detach();
        cx.notify();
    }

    fn on_directory_submit_click(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.on_directory_submit(window, cx);
    }

    fn on_directory_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.directory_input.read(cx).value();
        let input = input.trim();
        if input.is_empty() {
            self.directory_error = Some("请输入目录路径".to_string());
            cx.notify();
            return;
        }
        let path = if input == "~" {
            std::env::var_os("HOME").map(PathBuf::from)
        } else if let Some(rest) = input.strip_prefix("~/") {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(rest))
        } else {
            Some(PathBuf::from(input))
        };
        let Some(path) = path else {
            self.directory_error = Some("无法展开目录路径".to_string());
            cx.notify();
            return;
        };

        self.directory_loading = true;
        self.directory_error = None;
        self._directory_task = Some(cx.spawn_in(window, async move |this, window| {
            let result = window
                .background_executor()
                .spawn(async move { OpenDirectory::read(path) })
                .await;
            let _ = this.update_in(window, |this, _window, cx| {
                this.directory_loading = false;
                match result {
                    Ok(directory) => {
                        this.directory = Some(directory);
                        this.directory_prompt = false;
                        this.directory_error = None;
                    }
                    Err(error) => {
                        this.directory_error = Some(format!("打开目录失败：{error}"));
                    }
                }
                cx.notify();
            });
        }));
    }

    fn on_close_directory_click(
        &mut self,
        _: &ClickEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.directory = None;
        self.directory_prompt = false;
        self.directory_error = None;
        cx.notify();
    }

    fn create_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.repo.create("未命名笔记".to_string(), String::new());
        self.notes = self.repo.list();
        self.selected_id = Some(note.id);
        self.preview = true;
        self.title
            .update(cx, |state, cx| state.set_value("未命名笔记", window, cx));
        self.editor
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.set_preview_text("", cx);
        self.save_status = SaveStatus::Saved;
        // 新笔记直接聚焦标题，马上可以改名。
        self.title.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    fn delete_note(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.repo.delete(id) {
            return;
        }
        self.notes = self.repo.list();
        self.notes.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(b.updated_at.cmp(&a.updated_at))
        });

        match self.notes.first().cloned() {
            Some(next) => {
                self.selected_id = Some(next.id);
                self.title
                    .update(cx, |state, cx| state.set_value(next.title, window, cx));
                self.editor.update(cx, |state, cx| {
                    state.set_value(next.content.clone(), window, cx)
                });
                self.set_preview_text(&next.content, cx);
            }
            None => {
                self.selected_id = None;
                self.title
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.editor
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.set_preview_text("", cx);
            }
        }
        self.save_status = SaveStatus::Saved;
        cx.notify();
    }

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id else {
            return;
        };
        let snapshot = if let Some(note) = self.notes.iter_mut().find(|n| n.id == id) {
            note.pinned = !note.pinned;
            note.updated_at = now_secs();
            Some(note.clone())
        } else {
            None
        };
        if let Some(snapshot) = snapshot {
            self.repo.update(snapshot);
            cx.notify();
        }
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.dark = !self.dark;
        let mode = if self.dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Theme::change(mode, None, cx);
        cx.notify();
    }

    fn on_title_input(&mut self, value: SharedString, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id else {
            return;
        };
        let changed = if let Some(note) = self.notes.iter_mut().find(|n| n.id == id) {
            if note.title == value.as_ref() {
                false
            } else {
                note.title = value.to_string();
                true
            }
        } else {
            false
        };
        if changed {
            self.mark_dirty(cx);
        }
    }

    fn on_content_input(&mut self, value: SharedString, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id else {
            return;
        };
        let changed = if let Some(note) = self.notes.iter_mut().find(|n| n.id == id) {
            if note.content == value.as_ref() {
                false
            } else {
                note.content = value.to_string();
                true
            }
        } else {
            false
        };
        if changed {
            self._preview_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PREVIEW_DEBOUNCE).await;
                let _ = this.update(cx, |this, cx| {
                    this.preview_state
                        .update(cx, |state, cx| state.set_text(value.as_ref(), cx));
                });
            }));
            self.mark_dirty(cx);
        }
    }

    /// 先显示「保存中…」，防抖 700ms 后写入仓库及外部文件。
    fn mark_dirty(&mut self, cx: &mut Context<Self>) {
        self.save_generation = self.save_generation.wrapping_add(1);
        self.save_status = SaveStatus::Saving;
        self._save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
            let _ = this.update(cx, |this, cx| this.persist(cx));
        }));
        cx.notify();
    }

    fn persist(&mut self, cx: &mut Context<Self>) {
        self.save_generation = self.save_generation.wrapping_add(1);
        let generation = self.save_generation;
        let Some(id) = self.selected_id else {
            self.save_status = SaveStatus::Saved;
            cx.notify();
            return;
        };
        let title = self.title.read(cx).value().to_string();
        let content = self.editor.read(cx).value().to_string();
        let snapshot = if let Some(note) = self.notes.iter_mut().find(|n| n.id == id) {
            note.title = title;
            note.content = content;
            note.updated_at = now_secs();
            Some(note.clone())
        } else {
            None
        };
        self.save_status = SaveStatus::Saved;
        if let Some(snapshot) = snapshot {
            let request = self
                .external_file
                .as_ref()
                .filter(|file| file.note_id == snapshot.id)
                .map(|file| SaveRequest {
                    generation,
                    path: file.path.clone(),
                    content: snapshot.content.clone(),
                });
            self.repo.update(snapshot);
            if let Some(request) = request {
                self.save_status = SaveStatus::Saving;
                if self.save_sender.try_send(request).is_err() {
                    eprintln!("无法保存 Markdown 文件：后台保存队列已关闭");
                    self.save_status = SaveStatus::Error;
                }
            }
        }
        cx.notify();
    }

    // ------------------------------------------------------------------
    // actions（键盘快捷键 / 按钮共用）
    // ------------------------------------------------------------------

    fn on_new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |state, cx| state.focus(window, cx));
    }

    fn on_save_now(&mut self, _: &SaveNow, _window: &mut Window, cx: &mut Context<Self>) {
        // 取消进行中的防抖任务，立刻保存。
        self._save_task = None;
        self.persist(cx);
    }

    fn toggle_preview_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preview = !self.preview;
        if self.preview {
            let editor = self.editor.clone();
            cx.spawn_in(window, async move |_, window| {
                window
                    .background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let _ = window.update(|window, cx| {
                    editor.update(cx, |state, cx| state.focus(window, cx));
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn on_toggle_preview(
        &mut self,
        _: &TogglePreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_preview_mode(window, cx);
    }

    fn on_new_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn on_preview_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_preview_mode(window, cx);
    }

    fn on_pin_click(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_pin(cx);
    }

    fn on_theme_click(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_theme(cx);
    }

    fn on_delete_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id else {
            return;
        };
        let title = self
            .selected_note()
            .map(|note| note.display_title())
            .unwrap_or_else(|| "这篇笔记".to_string());

        let weak = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _window, _cx| {
            let weak = weak.clone();
            alert
                .title("删除笔记")
                .description(format!("确定要删除「{title}」吗？删除后无法恢复。"))
                .show_cancel(true)
                .ok_text("删除")
                .cancel_text("取消")
                .on_ok(move |_, window, cx| {
                    let weak = weak.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = weak.update(cx, |this, cx| this.delete_note(id, window, cx));
                    });
                    true
                })
        });
    }

    // ------------------------------------------------------------------
    // 渲染
    // ------------------------------------------------------------------

    fn note_item(&self, note: &Note, cx: &mut Context<Self>) -> SidebarMenuItem {
        let id = note.id;
        let selected = self.selected_id == Some(id);
        let pinned = note.pinned;
        let updated = note.updated_label();

        SidebarMenuItem::new(note.display_title())
            .icon(if pinned {
                IconName::StarFill
            } else {
                IconName::FileText
            })
            .active(selected)
            .suffix(move |_window, cx| {
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(updated.clone())
            })
            .on_click(cx.listener(move |this, _ev, window, cx| this.select_note(id, window, cx)))
    }

    fn directory_item(
        &self,
        node: &DirectoryNode,
        depth: usize,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Option<SidebarMenuItem> {
        if !node.matches(query) {
            return None;
        }
        let children = node
            .children
            .iter()
            .filter_map(|child| self.directory_item(child, depth + 1, query, cx))
            .collect::<Vec<_>>();
        if node.is_dir {
            Some(
                SidebarMenuItem::new(node.name.clone())
                    .icon(if depth == 0 {
                        IconName::FolderOpen
                    } else {
                        IconName::Folder
                    })
                    .default_open(depth == 0)
                    .click_to_open(true)
                    .children(children),
            )
        } else {
            let path = node.path.clone();
            let selected = self
                .external_file
                .as_ref()
                .is_some_and(|file| file.path == path);
            Some(
                SidebarMenuItem::new(node.name.clone())
                    .icon(IconName::FileText)
                    .active(selected)
                    .on_click(cx.listener(move |this, _ev, window, cx| {
                        this.open_directory_file(path.clone(), window, cx)
                    })),
            )
        }
    }

    fn render_sidebar(&self, query: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let mut visible: Vec<&Note> = self
            .notes
            .iter()
            .filter(|note| note.matches(query))
            .collect();
        visible.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(b.updated_at.cmp(&a.updated_at))
        });

        let pinned: Vec<&Note> = visible.iter().filter(|n| n.pinned).copied().collect();
        let others: Vec<&Note> = visible.iter().filter(|n| !n.pinned).copied().collect();

        let mut groups: Vec<SidebarGroup<SidebarMenuItem>> = Vec::new();
        if !pinned.is_empty() {
            groups.push(
                SidebarGroup::new("置顶").children(
                    pinned
                        .iter()
                        .map(|note| self.note_item(note, cx))
                        .collect::<Vec<_>>(),
                ),
            );
        }
        if !others.is_empty() {
            groups.push(
                SidebarGroup::new(format!("全部笔记 · {}", others.len())).children(
                    others
                        .iter()
                        .map(|note| self.note_item(note, cx))
                        .collect::<Vec<_>>(),
                ),
            );
        }
        if groups.is_empty() {
            groups.push(
                SidebarGroup::new("笔记")
                    .child(SidebarMenuItem::new("没有匹配的笔记").disable(true)),
            );
        }

        if let Some(directory) = &self.directory {
            let mut items = self
                .directory_item(&directory.root, 0, query, cx)
                .into_iter()
                .collect::<Vec<_>>();
            if directory.truncated {
                items.push(SidebarMenuItem::new("目录内容较多，仅显示前 5000 项").disable(true));
            }
            items.push(
                SidebarMenuItem::new("关闭目录")
                    .icon(IconName::Close)
                    .on_click(cx.listener(Self::on_close_directory_click)),
            );
            groups = vec![SidebarGroup::new("目录").children(items)];
        }
        if self.directory_loading {
            groups.insert(
                0,
                SidebarGroup::new("目录")
                    .child(SidebarMenuItem::new("正在读取目录…").disable(true)),
            );
        }
        if let Some(error) = &self.directory_error {
            groups.insert(
                0,
                SidebarGroup::new("目录").child(SidebarMenuItem::new(error.clone()).disable(true)),
            );
        }

        let note_count = self.notes.len();
        let pinned_count = self.notes.iter().filter(|n| n.pinned).count();

        Sidebar::new("notes-sidebar")
            .collapsible(SidebarCollapsible::None)
            .w(px(304.))
            .header(
                SidebarHeader::new().p_3().child(
                    v_flex()
                        .gap_3()
                        .w_full()
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    h_flex()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .size_8()
                                                .flex_shrink_0()
                                                .rounded(cx.theme().radius)
                                                .bg(cx.theme().primary)
                                                .text_color(cx.theme().primary_foreground)
                                                .child(IconName::BookOpen),
                                        )
                                        .child(
                                            v_flex()
                                                .child(
                                                    div()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .child("墨记"),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child("本地笔记 · GPUI"),
                                                ),
                                        ),
                                )
                                .child(
                                    Button::new("theme-toggle")
                                        .ghost()
                                        .small()
                                        .icon(if self.dark {
                                            IconName::Sun
                                        } else {
                                            IconName::Moon
                                        })
                                        .tooltip("切换浅色 / 深色主题")
                                        .on_click(cx.listener(Self::on_theme_click)),
                                ),
                        )
                        .child(Input::new(&self.search).cleanable(true).w_full())
                        .when(self.directory_prompt, |this| {
                            this.child(
                                h_flex()
                                    .w_full()
                                    .gap_2()
                                    .items_center()
                                    .child(Input::new(&self.directory_input).w_full())
                                    .child(
                                        Button::new("directory-submit")
                                            .label("打开")
                                            .on_click(cx.listener(Self::on_directory_submit_click)),
                                    ),
                            )
                        }),
                ),
            )
            .footer(
                SidebarFooter::new().p_3().child(
                    v_flex()
                        .gap_2()
                        .w_full()
                        .child(
                            Button::new("open-directory")
                                .label("打开目录")
                                .icon(IconName::FolderOpen)
                                .w_full()
                                .on_click(cx.listener(Self::on_open_directory_click)),
                        )
                        .child(
                            Button::new("new-note")
                                .primary()
                                .label("新建笔记")
                                .icon(IconName::Plus)
                                .w_full()
                                .on_click(cx.listener(Self::on_new_click)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("共 {note_count} 篇 · 置顶 {pinned_count} 篇")),
                        ),
                ),
            )
            .children(groups)
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selected_note().cloned();
        let has_note = selected.is_some();
        let pinned = selected.as_ref().map(|n| n.pinned).unwrap_or(false);
        let updated = selected
            .as_ref()
            .map(|n| n.updated_label())
            .unwrap_or_default();
        let status_text = format!("● {}", self.save_status.label());
        let status_color = match self.save_status {
            SaveStatus::Saved => cx.theme().green,
            SaveStatus::Saving | SaveStatus::Error => cx.theme().muted_foreground,
        };

        h_flex()
            .h(px(56.))
            .flex_shrink_0()
            .px_4()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(self.preview, |this| {
                        this.child(
                            Input::new(&self.title)
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false)
                                .text_lg()
                                .disabled(!has_note),
                        )
                    })
                    .when(!self.preview, |this| {
                        this.child(
                            div().text_lg().child(
                                selected
                                    .as_ref()
                                    .map(|note| note.display_title())
                                    .unwrap_or_default(),
                            ),
                        )
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(status_color)
                    .flex_shrink_0()
                    .child(status_text),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .flex_shrink_0()
                    .child(updated),
            )
            .child(
                Button::new("pin-note")
                    .ghost()
                    .small()
                    .icon(IconName::Star)
                    .tooltip("置顶 / 取消置顶")
                    .selected(pinned)
                    .disabled(!has_note)
                    .on_click(cx.listener(Self::on_pin_click)),
            )
            .child(
                Button::new("toggle-preview")
                    .ghost()
                    .small()
                    .icon(if self.preview {
                        IconName::EyeOff
                    } else {
                        IconName::Eye
                    })
                    .tooltip("切换阅读 / 预览模式 (Ctrl/Cmd + E)")
                    .selected(self.preview)
                    .disabled(!has_note)
                    .on_click(cx.listener(Self::on_preview_click)),
            )
            .child(
                Button::new("delete-note")
                    .ghost()
                    .small()
                    .danger()
                    .icon(IconName::Delete)
                    .tooltip("删除笔记")
                    .disabled(!has_note)
                    .on_click(cx.listener(Self::on_delete_click)),
            )
    }

    fn render_empty_state(&self, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .flex_1()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(IconName::FileText),
            )
            .child(div().font_weight(FontWeight::MEDIUM).child("还没有笔记"))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("点击左下角「新建笔记」，或按 Ctrl/Cmd + N 开始"),
            )
            .into_any_element()
    }

    fn render_content(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.selected_id.is_none() {
            return self.render_empty_state(cx);
        }
        if self.resizing {
            return v_flex()
                .flex_1()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("缩放结束后恢复内容"),
                )
                .into_any_element();
        }
        if !self.preview {
            return div()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .child(
                    TextView::new(&self.preview_state)
                        .selectable(true)
                        .scrollable(true)
                        .plugin(self.latex_block.clone())
                        .plugin(self.latex_inline.clone())
                        .plugin(self.mermaid.clone())
                        .size_full()
                        .p_5(),
                )
                .into_any_element();
        }

        h_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div().flex_1().min_w_0().h_full().child(
                    Textarea::new(&self.editor)
                        .bordered(false)
                        .appearance(false)
                        .h_full()
                        .w_full(),
                ),
            )
            .child(
                div()
                    .w(px(1.))
                    .h_full()
                    .flex_shrink_0()
                    .bg(cx.theme().border),
            )
            .child(
                div().flex_1().min_w_0().h_full().overflow_hidden().child(
                    TextView::new(&self.preview_state)
                        .selectable(true)
                        .scrollable(true)
                        .plugin(self.latex_block.clone())
                        .plugin(self.latex_inline.clone())
                        .plugin(self.mermaid.clone())
                        .size_full()
                        .p_5(),
                ),
            )
            .into_any_element()
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pinned_count = self.notes.iter().filter(|n| n.pinned).count();
        StatusBar::new()
            .flex_shrink_0()
            .left(div().child(format!(
                "共 {} 篇笔记 · 置顶 {} 篇",
                self.notes.len(),
                pinned_count
            )))
            .left(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(if self.preview {
                        "预览模式"
                    } else {
                        "阅读模式"
                    }),
            )
            .right(
                div().text_color(cx.theme().muted_foreground).child(
                    "Ctrl/Cmd+O 打开目录 · Ctrl/Cmd+N 新建 · Ctrl/Cmd+F 搜索 · Ctrl/Cmd+S 保存 · Ctrl/Cmd+E 切换模式",
                ),
            )
    }
}

impl Render for NotesApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_lowercase();

        h_flex()
            .id("notes-app")
            .size_full()
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_new_note))
            .on_action(cx.listener(Self::on_open_directory_action))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_save_now))
            .on_action(cx.listener(Self::on_toggle_preview))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_sidebar(&query, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.render_toolbar(cx))
                    .child(self.render_content(cx))
                    .child(self.render_status_bar(cx)),
            )
    }
}
