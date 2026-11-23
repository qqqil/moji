//! 数据层：笔记模型 + 仓库抽象（Repository）。
//!
//! 桌面端当前使用内存仓库 [`InMemoryRepo`]，方便无网络运行与演示。
//! 后续接入 Web 端 REST API 时，实现 [`NotesRepo`] 即可替换（见文件末尾注释），
//! UI 层代码无需改动。

use std::{
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

/// 一条笔记。字段与 Web 端 `shared/types.ts` 的 `Note` 对应
/// （`id / title / content / pinned / updated_at`）。
///
/// 骨架为演示简化：`id` 用 `u64` 自增、`updated_at` 用秒级时间戳。
/// 真实 REST 契约里 `id` 是 UUID 字符串、`updatedAt` 是 ISO-8601 UTC 字符串，
/// 见文件末尾「REST 后端占位」；接真实后端时把这两个字段的类型一起改掉。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: u64,
    pub title: String,
    pub content: String,
    pub pinned: bool,
    /// Unix 秒级时间戳。
    pub updated_at: u64,
}

impl Note {
    pub fn new(id: u64, title: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            content: content.into(),
            pinned: false,
            updated_at: now_secs(),
        }
    }

    /// 界面上展示的标题：空标题显示占位文案。
    pub fn display_title(&self) -> String {
        let title = self.title.trim();
        if title.is_empty() {
            "未命名笔记".to_string()
        } else {
            self.title.clone()
        }
    }

    /// 列表里的更新时间文案，如「刚刚」「5 分钟前」「2 天前」。
    pub fn updated_label(&self) -> String {
        format_relative_time(self.updated_at)
    }

    /// 搜索匹配：标题或正文包含关键字（不区分英文大小写）。
    pub fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let query = query.to_lowercase();
        self.title.to_lowercase().contains(&query) || self.content.to_lowercase().contains(&query)
    }
}

pub struct OpenedFile {
    pub path: PathBuf,
    pub note: Note,
}

pub fn open_markdown(path: PathBuf) -> io::Result<OpenedFile> {
    let path = path.canonicalize()?;
    let content = fs::read_to_string(&path)?;
    let title = path
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("未命名笔记")
        .to_string();

    Ok(OpenedFile {
        path,
        note: Note::new(u64::MAX, title, content),
    })
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn format_relative_time(updated_at: u64) -> String {
    let diff = now_secs().saturating_sub(updated_at);
    if diff < 60 {
        "刚刚".to_string()
    } else if diff < 3_600 {
        format!("{} 分钟前", diff / 60)
    } else if diff < 86_400 {
        format!("{} 小时前", diff / 3_600)
    } else {
        format!("{} 天前", diff / 86_400)
    }
}

/// 笔记仓库抽象。桌面端和未来的 REST / SQLite 后端都实现它。
pub trait NotesRepo {
    /// 列出全部笔记（顺序由仓库决定，UI 会再做置顶排序）。
    fn list(&self) -> Vec<Note>;

    /// 新建笔记并返回它（id 由仓库分配）。
    fn create(&mut self, title: String, content: String) -> Note;

    /// 保存（新增或更新）一篇笔记。
    fn update(&mut self, note: Note);

    /// 删除笔记，返回是否真的删掉。
    fn delete(&mut self, id: u64) -> bool;
}

/// 内存仓库：进程内 Vec，启动时写入 3 条中文示例笔记。
pub struct InMemoryRepo {
    notes: Vec<Note>,
    next_id: u64,
}

impl InMemoryRepo {
    pub fn seeded() -> Self {
        Self {
            notes: seed_notes(),
            next_id: 100,
        }
    }
}

impl NotesRepo for InMemoryRepo {
    fn list(&self) -> Vec<Note> {
        self.notes.clone()
    }

    fn create(&mut self, title: String, content: String) -> Note {
        let note = Note::new(self.next_id, title, content);
        self.next_id += 1;
        self.notes.push(note.clone());
        note
    }

    fn update(&mut self, note: Note) {
        match self.notes.iter_mut().find(|n| n.id == note.id) {
            Some(existing) => *existing = note,
            None => self.notes.push(note),
        }
    }

    fn delete(&mut self, id: u64) -> bool {
        let before = self.notes.len();
        self.notes.retain(|n| n.id != id);
        self.notes.len() != before
    }
}

/// 示例数据，和 Web 端「墨记」的默认笔记保持一致。
fn seed_notes() -> Vec<Note> {
    let now = now_secs();

    let welcome = Note {
        id: 1,
        title: "欢迎使用墨记".to_string(),
        pinned: true,
        updated_at: now - 120,
        content: r#"# 欢迎使用墨记 📝

**墨记** 是一款用 [GPUI Kit](https://gpui-kit.com) 构建的原生桌面笔记应用。
这里是桌面版骨架，数据暂时保存在内存中。

## 你可以试试

- 在左侧搜索框输入关键字，快速筛选笔记
- 点击列表项切换笔记，标题和正文都可以直接编辑
- 点击 **预览** 按钮查看 Markdown 渲染效果
- 点击 **删除** 按钮，会弹出确认对话框

## 快捷键

| 快捷键 | 功能 |
| --- | --- |
| `Ctrl/Cmd + N` | 新建笔记 |
| `Ctrl/Cmd + F` | 聚焦搜索框 |
| `Ctrl/Cmd + S` | 立即保存 |
| `Ctrl/Cmd + E` | 切换预览 |

> 编辑内容后会自动保存，右上角状态会在「保存中…」和「已保存」之间切换。
"#
        .to_string(),
    };

    let plan = Note {
        id: 2,
        title: "本周计划".to_string(),
        pinned: false,
        updated_at: now - 3 * 3_600,
        content: r#"# 本周计划

## 待办

- [x] 搭好桌面端 GPUI 骨架
- [ ] 接入 REST API（`/api/notes`）
- [ ] 支持 SQLite 本地持久化
- [ ] 添加笔记标签与全文搜索

## 备注

> 先把 MVP 跑通，再逐步替换数据层。
"#
        .to_string(),
    };

    let study = Note {
        id: 3,
        title: "GPUI 学习笔记".to_string(),
        pinned: false,
        updated_at: now - 2 * 86_400,
        content: r#"# GPUI 学习笔记

GPUI 是 Zed 编辑器背后的 Rust 原生 UI 框架，采用声明式组件与实体（Entity）状态模型。

```rust
fn main() {
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| AppRoot)
        })
        .expect("failed to open window");
    });
}
```

要点：

1. 视图实现 `Render`，用 `div()` / `h_flex()` / `v_flex()` 组织布局。
2. 状态用 `Entity<T>` 持有，跨组件通过 `cx.subscribe` / `Entity::update` 通信。
3. 交互会触发 `cx.notify()`，框架只重绘需要更新的部分。
"#
        .to_string(),
    };

    vec![welcome, plan, study]
}

// ---------------------------------------------------------------------------
// REST 后端占位（默认注释掉，不发起任何网络请求）
//
// 真实 Web 契约（对照 src/lib/api.ts、server/routes/notes.ts、shared/types.ts）：
//   GET    /api/notes        -> { notes: Note[], total: number }
//   POST   /api/notes        -> 201 { note: Note }
//   GET    /api/notes/:id    -> { note: Note }
//   PATCH  /api/notes/:id    -> { note: Note }     只传需要修改的字段（title/content/pinned）
//   DELETE /api/notes/:id    -> 204，无响应体
//   Note = { id: string(UUID), title, content, pinned, createdAt, updatedAt }
//          updatedAt 为 ISO-8601 UTC 字符串（JS toISOString()）
//   鉴权：Authorization: Bearer $NOTES_API_TOKEN（服务端未配置 Token 时可省略）
//   错误体：{ error: { code, message } }，常见 400/401/404/413
//
// 与本骨架的差异（接后端时需同步修改）：
//   - 骨架 Note.id 是 u64 自增；真实是 UUID 字符串 -> 改成 String
//   - 骨架 updated_at 是秒级 u64；真实是 ISO-8601 字符串 -> 改成 String
//   - 更新用 PATCH（部分字段），不是 PUT 全量替换
//   - 列表/单条响应都有信封（notes/total、note），不是裸数组
//
// 接入步骤：
//   1. Cargo.toml 增加 reqwest（blocking + json）与 serde；或改用 gpui 的异步 HTTP
//      客户端，在 cx.background_spawn 里发送，避免阻塞 UI 线程。
//   2. 按真实契约实现 NotesRepo（id: String 版本），然后在 NotesApp::new 里把
//      `Box::new(InMemoryRepo::seeded())` 换成 `Box::new(RestRepo::new(base_url, token))`。
//   3. Token 从 config.json（Unix 下 0600）读取，不要硬编码或提交进仓库。
//
// 伪代码（按上面的类型调整后取消注释）：
// ```rust
// struct RestRepo { base: String, token: Option<String>, client: reqwest::blocking::Client }
//
// #[derive(serde::Deserialize)]
// struct NotesResponse { notes: Vec<NoteDto>, total: usize }
// #[derive(serde::Deserialize)]
// struct NoteResponse { note: NoteDto }
// #[derive(serde::Deserialize)]
// struct NoteDto {
//     id: String,
//     title: String,
//     content: String,
//     pinned: bool,
//     #[serde(rename = "updatedAt")]
//     updated_at: String,
// }
//
// fn auth(&self, req: reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder {
//     match &self.token {
//         Some(token) => req.bearer_auth(token),
//         None => req,
//     }
// }
//
// // list:    GET  {base}/notes        -> NotesResponse.notes
// // create:  POST {base}/notes        body {"title","content","pinned"}  -> NoteResponse.note
// // update:  PATCH {base}/notes/{id}  body 只含改动字段              -> NoteResponse.note
// // delete:  DELETE {base}/notes/{id} -> 204
// ```
