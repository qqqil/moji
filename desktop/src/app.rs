//! 墨记桌面端主视图。
//!
//! 布局：左侧 Sidebar（搜索 + 置顶/全部笔记列表 + 新建按钮），
//! 右侧工具栏（标题 / 置顶 / 预览 / 删除 / 保存状态）+ 编辑器 / Markdown 预览 + 状态栏。

use std::time::Duration;

use gpui_kit::component::{
    button::*,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    sidebar::{
        Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenuItem,
    },
    status_bar::StatusBar,
    text::TextView,
    *,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::model::{now_secs, InMemoryRepo, Note, NotesRepo};
use crate::{FocusSearch, NewNote, SaveNow, TogglePreview};

/// 自动保存状态，展示在工具栏与状态栏。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveStatus {
    Saved,
    Saving,
}

impl SaveStatus {
    fn label(self) -> &'static str {
        match self {
            SaveStatus::Saved => "已保存",
            SaveStatus::Saving => "保存中…",
        }
    }
}

pub struct NotesApp {
    /// 数据层。默认内存仓库；后续可换成 REST 后端（见 model.rs 末尾）。
    repo: Box<dyn NotesRepo>,
    /// 当前视图使用的笔记缓存（与 repo 同步）。
    notes: Vec<Note>,
    selected_id: Option<u64>,

    search: Entity<InputState>,
    title: Entity<InputState>,
    editor: Entity<TextareaState>,

    preview: bool,
    dark: bool,
    save_status: SaveStatus,

    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _save_task: Option<Task<()>>,
}

impl NotesApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let repo: Box<dyn NotesRepo> = Box::new(InMemoryRepo::seeded());
        let mut notes = repo.list();
        notes.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.updated_at.cmp(&a.updated_at)));
        let first = notes.first().cloned();

        let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索笔记"));
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("未命名笔记")
                .default_value(first.as_ref().map(|n| n.title.clone()).unwrap_or_default())
        });
        let editor = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("开始写作…支持 Markdown 语法")
                .default_value(
                    first
                        .as_ref()
                        .map(|n| n.content.clone())
                        .unwrap_or_default(),
                )
        });

        let focus_handle = cx.focus_handle();

        let _subscriptions = vec![
            cx.subscribe_in(&search, window, |_this, _state, _ev: &InputEvent, _window, cx| {
                // 搜索框内容变化时重新过滤列表。
                cx.notify();
            }),
            cx.subscribe_in(&title, window, |this, state, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let value = state.read(cx).value();
                    this.on_title_input(value, cx);
                }
            }),
            cx.subscribe_in(&editor, window, |this, state, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let value = state.read(cx).value();
                    this.on_content_input(value, cx);
                }
            }),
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
            search,
            title,
            editor,
            preview: true,
            dark: false,
            save_status: SaveStatus::Saved,
            focus_handle,
            _subscriptions,
            _save_task: None,
        }
    }

    fn selected_note(&self) -> Option<&Note> {
        let id = self.selected_id?;
        self.notes.iter().find(|n| n.id == id)
    }

    fn select_note(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.notes.iter().find(|n| n.id == id).cloned() else {
            return;
        };
        self.selected_id = Some(id);
        self.title
            .update(cx, |state, cx| state.set_value(note.title.clone(), window, cx));
        self.editor
            .update(cx, |state, cx| state.set_value(note.content.clone(), window, cx));
        self.save_status = SaveStatus::Saved;
        cx.notify();
    }

    fn create_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.repo.create("未命名笔记".to_string(), String::new());
        self.notes = self.repo.list();
        self.selected_id = Some(note.id);
        self.title
            .update(cx, |state, cx| state.set_value("未命名笔记", window, cx));
        self.editor
            .update(cx, |state, cx| state.set_value("", window, cx));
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
        self.notes
            .sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.updated_at.cmp(&a.updated_at)));

        match self.notes.first().cloned() {
            Some(next) => {
                self.selected_id = Some(next.id);
                self.title
                    .update(cx, |state, cx| state.set_value(next.title, window, cx));
                self.editor
                    .update(cx, |state, cx| state.set_value(next.content, window, cx));
            }
            None => {
                self.selected_id = None;
                self.title
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.editor
                    .update(cx, |state, cx| state.set_value("", window, cx));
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
            self.mark_dirty(cx);
        }
    }

    /// 模拟自动保存：先显示「保存中…」，防抖 700ms 后再落库。
    fn mark_dirty(&mut self, cx: &mut Context<Self>) {
        self.save_status = SaveStatus::Saving;
        self._save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
            let _ = this.update(cx, |this, cx| this.persist(cx));
        }));
        cx.notify();
    }

    /// 把当前输入写回 note + repo，并标记为已保存。
    fn persist(&mut self, cx: &mut Context<Self>) {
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
        if let Some(snapshot) = snapshot {
            self.repo.update(snapshot);
        }
        self.save_status = SaveStatus::Saved;
        cx.notify();
    }

    // ------------------------------------------------------------------
    // actions（键盘快捷键 / 按钮共用）
    // ------------------------------------------------------------------

    fn on_new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |state, cx| state.focus(window, cx));
    }

    fn on_save_now(&mut self, _: &SaveNow, _window: &mut Window, cx: &mut Context<Self>) {
        // 取消进行中的防抖任务，立刻保存。
        self._save_task = None;
        self.persist(cx);
    }

    fn on_toggle_preview(
        &mut self,
        _: &TogglePreview,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preview = !self.preview;
        cx.notify();
    }

    fn on_new_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn on_preview_click(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.preview = !self.preview;
        cx.notify();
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
            .on_click(cx.listener(move |this, _ev, window, cx| {
                this.select_note(id, window, cx)
            }))
    }

    fn render_sidebar(&self, query: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let mut visible: Vec<Note> = self
            .notes
            .iter()
            .filter(|note| note.matches(query))
            .cloned()
            .collect();
        visible.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.updated_at.cmp(&a.updated_at)));

        let pinned: Vec<Note> = visible.iter().filter(|n| n.pinned).cloned().collect();
        let others: Vec<Note> = visible.iter().filter(|n| !n.pinned).cloned().collect();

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
                                .items_center()
                                .justify_between()
                                .child(
                                    h_flex()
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
                        .child(Input::new(&self.search).cleanable(true).w_full()),
                ),
            )
            .footer(
                SidebarFooter::new().p_3().child(
                    v_flex()
                        .gap_2()
                        .w_full()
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
            SaveStatus::Saving => cx.theme().muted_foreground,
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
                div().flex_1().min_w_0().child(
                    Input::new(&self.title)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .text_lg()
                        .disabled(!has_note),
                ),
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
                    .tooltip("切换预览 (Ctrl/Cmd + E)")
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
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child("还没有笔记"),
            )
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

        let preview_text = self.editor.read(cx).value();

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
            .when(self.preview, |this| {
                this.child(
                    div()
                        .w(px(1.))
                        .h_full()
                        .flex_shrink_0()
                        .bg(cx.theme().border),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(
                            TextView::markdown("markdown-preview", preview_text)
                                .selectable(true)
                                .scrollable(true)
                                .size_full()
                                .p_5(),
                        ),
                )
            })
            .into_any_element()
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pinned_count = self.notes.iter().filter(|n| n.pinned).count();
        StatusBar::new()
            .flex_shrink_0()
            .left(
                div()
                    .child(format!("共 {} 篇笔记 · 置顶 {} 篇", self.notes.len(), pinned_count)),
            )
            .left(div().text_color(cx.theme().muted_foreground).child(
                if self.preview {
                    "编辑 + 预览"
                } else {
                    "纯编辑"
                },
            ))
            .right(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("Ctrl/Cmd+N 新建 · Ctrl/Cmd+F 搜索 · Ctrl/Cmd+S 保存 · Ctrl/Cmd+E 预览"),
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