use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs, io,
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

use cpui::{
    App, AppControl, Appearance, FileDialog, FileDialogOutcome, IconName, Id, Key, Options,
    Response, Tone, TreeUi, Ui, Waker, Window,
};

use crate::{
    Command,
    directory::{self, DirectoryNode, DirectoryTree, ListingChange, SearchNode, SearchResult},
    instance::InstanceRequest,
    markdown::{MarkdownScroll, MarkdownView, PreviewEvent},
    model::{InMemoryRepo, Note, NotesRepo, OpenedFile, now_secs},
    session::{RecentKind, SavedScroll, SessionStore},
    update::{self, UpdateState},
};

const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(120);
const SAVE_DEBOUNCE: Duration = Duration::from_millis(700);
/// How often the directories that are open are read again, to notice changes on disk.
const DIRECTORY_POLL_INTERVAL: Duration = Duration::from_millis(1000);
/// How long typing pauses before the open directory is searched.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(200);
/// How often the results of a search are looked for again.
const SEARCH_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum DocKey {
    File(PathBuf),
    Note(u64),
}

impl From<SavedScroll> for MarkdownScroll {
    fn from(scroll: SavedScroll) -> Self {
        Self {
            offset: scroll.offset,
            row: scroll.row,
            row_offset: scroll.row_offset,
        }
    }
}

impl From<MarkdownScroll> for SavedScroll {
    fn from(scroll: MarkdownScroll) -> Self {
        Self {
            offset: scroll.offset,
            row: scroll.row,
            row_offset: scroll.row_offset,
        }
    }
}

struct SaveRequest {
    window: Window,
    generation: u64,
    path: PathBuf,
    content: String,
    completion: Option<Sender<Result<(), String>>>,
}

enum AppEvent {
    SaveFinished {
        window: Window,
        generation: u64,
        result: Result<(), String>,
    },
    /// The listing of a directory that was expanded for the first time.
    DirectoryChildren {
        window: Window,
        generation: u64,
        path: PathBuf,
        read: u64,
        result: Result<Vec<DirectoryNode>, String>,
    },
    /// The listings that changed on disk since they were last read.
    DirectoryChanged {
        window: Window,
        generation: u64,
        changed: Vec<ListingChange>,
    },
    /// The entries of the open directory whose name contains the search query, and how long
    /// looking for them took.
    DirectorySearch {
        window: Window,
        generation: u64,
        search: u64,
        result: SearchResult,
        elapsed: Duration,
    },
    File {
        window: Window,
        generation: u64,
        path: PathBuf,
        result: Result<OpenedFile, String>,
    },
    UpdateChecked {
        result: Result<update::Release, String>,
    },
}

enum UiCommand {
    OpenPath(PathBuf),
    ToggleTheme,
    CheckUpdate,
    OpenUrl(String),
}

pub struct MojiApp {
    states: HashMap<Window, WindowState>,
    next_window: u64,
    dark: bool,
    theme_initialized: bool,
    tx: Sender<AppEvent>,
    rx: Receiver<AppEvent>,
    preview_tx: Sender<PreviewEvent>,
    preview_rx: Receiver<PreviewEvent>,
    save_tx: Option<Sender<SaveRequest>>,
    instance_listener: Option<TcpListener>,
    instance_rx: Option<Receiver<InstanceRequest>>,
    update: UpdateState,
    update_started: bool,
}

impl MojiApp {
    pub fn new(opened_file: Option<OpenedFile>, instance_listener: Option<TcpListener>) -> Self {
        let (tx, rx) = channel();
        let (preview_tx, preview_rx) = channel();
        let mut states = HashMap::new();
        states.insert(Window::MAIN, WindowState::new(opened_file));
        Self {
            states,
            next_window: 1,
            dark: false,
            theme_initialized: false,
            tx,
            rx,
            preview_tx,
            preview_rx,
            save_tx: None,
            instance_listener,
            instance_rx: None,
            update: UpdateState::Idle,
            update_started: false,
        }
    }

    fn start_update_check(&mut self, waker: Waker) {
        self.update = UpdateState::Checking;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = update::fetch_latest();
            let _ = tx.send(AppEvent::UpdateChecked { result });
            waker.wake();
        });
    }

    fn start_workers(&mut self, app: &mut AppControl<'_>) {
        if self.save_tx.is_none() {
            let (save_tx, save_rx) = channel::<SaveRequest>();
            let tx = self.tx.clone();
            let waker = app.waker();
            std::thread::spawn(move || {
                while let Ok(request) = save_rx.recv() {
                    let result = fs::write(&request.path, &request.content).map_err(|error| {
                        format!("无法保存 Markdown 文件 {}：{error}", request.path.display())
                    });
                    if let Err(error) = &result {
                        eprintln!("{error}");
                    }
                    if let Some(completion) = request.completion {
                        let _ = completion.send(result.clone());
                    }
                    let _ = tx.send(AppEvent::SaveFinished {
                        window: request.window,
                        generation: request.generation,
                        result,
                    });
                    waker.wake();
                }
            });
            self.save_tx = Some(save_tx);
        }
        if let Some(listener) = self.instance_listener.take() {
            let (tx, rx) = channel();
            crate::windows::listen_for_instances(listener, tx, app.waker());
            self.instance_rx = Some(rx);
        }
        if !self.update_started {
            self.update_started = true;
            self.start_update_check(app.waker());
        }
    }

    fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::SaveFinished {
                window,
                generation,
                result,
            } => {
                if let Some(state) = self.states.get_mut(&window)
                    && state.save_generation == generation
                {
                    state.save_status = if result.is_ok() {
                        SaveStatus::Saved
                    } else {
                        SaveStatus::Error
                    };
                    if let Err(error) = result {
                        state.directory_error = Some(error);
                    }
                }
            }
            AppEvent::DirectoryChildren {
                window,
                generation,
                path,
                read,
                result,
            } => {
                if let Some(state) = self.states.get_mut(&window)
                    && state.directory_generation == generation
                    && let Some(tree) = state.directory.as_mut()
                {
                    tree.apply_load(path, read, result);
                }
            }
            AppEvent::DirectoryChanged {
                window,
                generation,
                changed,
            } => {
                if let Some(state) = self.states.get_mut(&window)
                    && state.directory_generation == generation
                    && let Some(tree) = state.directory.as_mut()
                {
                    tree.apply_poll(changed);
                }
            }
            AppEvent::DirectorySearch {
                window,
                generation,
                search,
                result,
                elapsed,
            } => {
                if let Some(state) = self.states.get_mut(&window)
                    && state.directory_generation == generation
                {
                    state.apply_directory_search(search, result, elapsed);
                }
            }
            AppEvent::File {
                window,
                generation,
                path,
                result,
            } => {
                if let Some(state) = self.states.get_mut(&window)
                    && state.file_generation == generation
                {
                    state.file_loading = false;
                    match result {
                        Ok(file) => state.apply_opened_file(file),
                        Err(error) => {
                            state.directory_error =
                                Some(format!("打开文件失败 {}：{error}", path.display()));
                        }
                    }
                }
            }
            AppEvent::UpdateChecked { result } => {
                self.update = match result {
                    Ok(release) => {
                        if update::is_newer(&release.version, update::CURRENT_VERSION) {
                            UpdateState::Available {
                                version: release.version,
                                url: release.url,
                            }
                        } else {
                            UpdateState::UpToDate
                        }
                    }
                    Err(error) => UpdateState::Failed(error),
                };
            }
        }
    }

    fn handle_instance(&mut self, request: InstanceRequest, app: &mut AppControl<'_>) {
        match request.path {
            Some(path) => self.open_path_update(path, app),
            None => {
                if let Some(window) = app.windows().first().copied() {
                    app.focus_window(window);
                } else {
                    let state = WindowState::new(None);
                    self.states.insert(Window::MAIN, state);
                    app.open_window(Window::MAIN, crate::windows::options("墨记 — 桌面笔记"));
                }
            }
        }
    }

    fn open_path_update(&mut self, path: PathBuf, app: &mut AppControl<'_>) {
        let display_path = path.clone();
        let path = match crate::model::canonicalize(&path) {
            Ok(path) => path,
            Err(error) => {
                if let Some(state) = self.states.get_mut(&Window::MAIN) {
                    state.directory_error =
                        Some(format!("打开文件失败 {}：{error}", display_path.display()));
                }
                return;
            }
        };
        if let Some(window) = self
            .find_file(&path)
            .filter(|window| app.windows().contains(window))
        {
            app.focus_window(window);
            if let Some(state) = self.states.get_mut(&window) {
                state.reload_file(window, path, &self.tx, &app.waker());
            }
            return;
        }
        if let Some(window) = app.windows().first().copied() {
            app.focus_window(window);
            let waker = app.waker();
            let tx = self.tx.clone();
            let save_tx = self.save_tx.clone();
            if let Some(state) = self.states.get_mut(&window) {
                state.switch_file(window, path, &tx, &waker, &save_tx);
            }
            return;
        }
        match crate::model::open_markdown(path) {
            Ok(file) => {
                let (window, state, options) = self.new_document(file);
                self.states.insert(window, state);
                app.open_window(window, options);
            }
            Err(error) => {
                if let Some(state) = self.states.get_mut(&Window::MAIN) {
                    state.directory_error =
                        Some(format!("打开文件失败 {}：{error}", display_path.display()));
                }
            }
        }
    }

    fn open_path_ui(&mut self, from: Window, path: PathBuf, ui: &mut Ui<'_>) {
        let display_path = path.clone();
        let path = match crate::model::canonicalize(&path) {
            Ok(path) => path,
            Err(error) => {
                if let Some(state) = self.states.get_mut(&from) {
                    state.directory_error =
                        Some(format!("打开文件失败 {}：{error}", display_path.display()));
                }
                return;
            }
        };
        if let Some(window) = self
            .find_file(&path)
            .filter(|window| ui.is_window_open(*window))
        {
            if window != from {
                ui.open_window(window, crate::windows::options("墨记"));
            }
            let waker = ui.waker();
            let tx = self.tx.clone();
            let save_tx = self.save_tx.clone();
            if let Some(state) = self.states.get_mut(&window) {
                if window == from {
                    state.switch_file(window, path, &tx, &waker, &save_tx);
                } else {
                    state.reload_file(window, path, &tx, &waker);
                }
            }
            return;
        }
        let waker = ui.waker();
        let tx = self.tx.clone();
        let save_tx = self.save_tx.clone();
        if let Some(state) = self.states.get_mut(&from) {
            state.switch_file(from, path, &tx, &waker, &save_tx);
        }
    }

    fn find_file(&self, path: &Path) -> Option<Window> {
        self.states.iter().find_map(|(window, state)| {
            state
                .external_file
                .as_ref()
                .filter(|file| file.path == path)
                .map(|_| *window)
        })
    }

    fn new_document(&mut self, file: OpenedFile) -> (Window, WindowState, Options) {
        let window = Window::named(("document", self.next_window));
        self.next_window = self.next_window.wrapping_add(1);
        let options = crate::windows::options(&format!("{} — 墨记", file.note.display_title()));
        let state = WindowState::new(Some(file));
        (window, state, options)
    }
}

impl App for MojiApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.theme_initialized {
            self.dark = ui.theme().is_dark();
            self.theme_initialized = true;
        }
        let window = ui.window();
        if !self.states.contains_key(&window) {
            ui.text("窗口已关闭");
            return;
        }
        let mut commands = {
            let state = self.states.get_mut(&window).expect("window state exists");
            state.show_ui(
                window,
                ui,
                self.dark,
                &self.preview_tx,
                &self.save_tx,
                &self.tx,
                &self.update,
            )
        };
        for command in commands.drain(..) {
            match command {
                UiCommand::OpenPath(path) => self.open_path_ui(window, path, ui),
                UiCommand::ToggleTheme => {
                    self.dark = !self.dark;
                    ui.set_appearance(if self.dark {
                        Appearance::Dark
                    } else {
                        Appearance::Light
                    });
                }
                UiCommand::CheckUpdate => {
                    if self.update != UpdateState::Checking {
                        let waker = ui.waker();
                        self.start_update_check(waker);
                    }
                }
                UiCommand::OpenUrl(url) => {
                    if let Err(error) = open_external(&url)
                        && let Some(state) = self.states.get_mut(&window)
                    {
                        state.directory_error = Some(format!("打开链接失败：{error}"));
                    }
                }
            }
        }
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        self.start_workers(app);
        let events = self.rx.try_iter().collect::<Vec<_>>();
        for event in events {
            self.handle_event(event);
        }
        let previews = self.preview_rx.try_iter().collect::<Vec<_>>();
        for event in previews {
            let window = match &event {
                PreviewEvent::Parsed { window, .. }
                | PreviewEvent::Image { window, .. }
                | PreviewEvent::Mermaid { window, .. }
                | PreviewEvent::Latex { window, .. } => *window,
            };
            if let Some(state) = self.states.get_mut(&window) {
                state.preview.apply(event);
            }
        }
        let requests = self
            .instance_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect::<Vec<_>>())
            .unwrap_or_default();
        for request in requests {
            self.handle_instance(request, app);
        }
        if app.windows().is_empty() {
            app.quit();
        }
    }

    fn close_requested(&mut self, window: Window) -> bool {
        if let Some(state) = self.states.get_mut(&window) {
            state.flush_scroll_memory();
            state.persist_sync(&self.save_tx, window);
            return state.save_status != SaveStatus::Error;
        }
        true
    }
}

struct WindowState {
    repo: Box<dyn NotesRepo>,
    notes: Vec<Note>,
    selected_id: Option<u64>,
    external_file: Option<ExternalFile>,
    directory: Option<DirectoryTree>,
    pending_directory: Option<PathBuf>,
    directory_loading: bool,
    directory_generation: u64,
    /// When the open directories are read again, whether a thread is reading them now, and
    /// how long its last look took.
    directory_poll_due: Option<Instant>,
    directory_polling: Arc<AtomicBool>,
    directory_poll_cost: Arc<AtomicU64>,
    /// What the search found, the query it belongs to, and the search on its way.
    search_result: Option<SearchResult>,
    search_query: String,
    search_pending: Option<(String, u64)>,
    search_due: Option<Instant>,
    search_refresh_due: Option<Instant>,
    search_count: u64,
    /// The query the sidebar last looked at, to notice what is typed.
    search_seen: String,
    file_loading: bool,
    file_generation: u64,
    directory_error: Option<String>,
    session: SessionStore,
    search: String,
    preview: MarkdownView,
    preview_key: Option<DocKey>,
    builtin_notes: HashSet<u64>,
    scroll_memory: HashMap<DocKey, MarkdownScroll>,
    scroll_owner: Option<(DocKey, Id)>,
    scroll_restore: Option<MarkdownScroll>,
    preview_mode: bool,
    preview_due: Option<Instant>,
    save_status: SaveStatus,
    save_generation: u64,
    save_due: Option<Instant>,
    sidebar_width: f32,
    editor_width: f32,
    focus_search: bool,
    focus_title: bool,
    focus_editor: bool,
    confirm_delete: Option<u64>,
}

impl WindowState {
    fn new(opened_file: Option<OpenedFile>) -> Self {
        let mut session = SessionStore::load();
        let pending_directory = session.last_directory().map(PathBuf::from);
        let mut opened_file = opened_file;
        let explicit_file = opened_file.is_some();
        let mut restore_error = None;
        if opened_file.is_none()
            && let Some(path) = session.last_file().map(PathBuf::from)
        {
            match crate::model::open_markdown(path) {
                Ok(file) => opened_file = Some(file),
                Err(error) => restore_error = Some(format!("恢复上次文件失败：{error}")),
            }
        }
        if explicit_file && let Some(file) = &opened_file {
            session.record_file(file.path.clone());
        }

        let mut repo: Box<dyn NotesRepo> = Box::new(InMemoryRepo::seeded());
        let opened_id = opened_file.as_ref().map(|file| file.note.id);
        let builtin_notes = repo
            .list()
            .into_iter()
            .map(|note| note.id)
            .collect::<HashSet<_>>();
        let scroll_memory = session
            .file_scrolls()
            .map(|(path, scroll)| (DocKey::File(path.to_path_buf()), scroll.into()))
            .chain(
                session
                    .note_scrolls()
                    .filter(|(id, _)| builtin_notes.contains(id))
                    .map(|(id, scroll)| (DocKey::Note(id), scroll.into())),
            )
            .collect();
        let external_file = opened_file.as_ref().map(|file| ExternalFile {
            note_id: file.note.id,
            path: file.path.clone(),
        });
        if let Some(file) = opened_file {
            repo.update(file.note);
        }
        let mut notes = repo.list();
        sort_notes(&mut notes);
        let selected_id = opened_id.or_else(|| notes.first().map(|note| note.id));
        Self {
            repo,
            notes,
            selected_id,
            external_file,
            directory: None,
            pending_directory,
            directory_loading: false,
            directory_generation: 0,
            directory_poll_due: None,
            directory_polling: Arc::new(AtomicBool::new(false)),
            directory_poll_cost: Arc::new(AtomicU64::new(0)),
            search_result: None,
            search_query: String::new(),
            search_pending: None,
            search_due: None,
            search_refresh_due: None,
            search_count: 0,
            search_seen: String::new(),
            file_loading: false,
            file_generation: 0,
            directory_error: restore_error,
            session,
            search: String::new(),
            preview: MarkdownView::with_style(Default::default()),
            preview_key: None,
            builtin_notes,
            scroll_memory,
            scroll_owner: None,
            scroll_restore: None,
            preview_mode: false,
            preview_due: Some(Instant::now()),
            save_status: SaveStatus::Saved,
            save_generation: 0,
            save_due: None,
            sidebar_width: 304.0,
            editor_width: 480.0,
            focus_search: true,
            focus_title: false,
            focus_editor: false,
            confirm_delete: None,
        }
    }

    fn selected_note(&self) -> Option<&Note> {
        let id = self.selected_id?;
        self.notes.iter().find(|note| note.id == id)
    }

    fn selected_note_mut(&mut self) -> Option<&mut Note> {
        let id = self.selected_id?;
        self.notes.iter_mut().find(|note| note.id == id)
    }

    fn current_file_path(&self) -> Option<PathBuf> {
        let id = self.selected_id?;
        self.external_file
            .as_ref()
            .filter(|file| file.note_id == id)
            .map(|file| file.path.clone())
    }

    fn current_doc_key(&self) -> Option<DocKey> {
        if let Some(path) = self.current_file_path() {
            Some(DocKey::File(path))
        } else {
            self.selected_id.map(DocKey::Note)
        }
    }

    fn select_note(&mut self, id: u64) {
        if self.selected_id != Some(id) && self.external_file.is_some() {
            self.flush_scroll_memory();
        }
        self.selected_id = Some(id);
        self.save_status = SaveStatus::Saved;
        self.preview_due = Some(Instant::now());
    }

    fn flush_scroll_memory(&mut self) {
        let mut files = Vec::new();
        let mut notes = Vec::new();
        for (key, scroll) in &self.scroll_memory {
            let saved: SavedScroll = (*scroll).into();
            match key {
                DocKey::File(path) => files.push((path.clone(), saved)),
                DocKey::Note(id) if self.builtin_notes.contains(id) => {
                    notes.push((*id, saved));
                }
                DocKey::Note(_) => {}
            }
        }
        self.session.set_scrolls(&files, &notes);
    }

    fn apply_opened_file(&mut self, file: OpenedFile) {
        self.session.record_file(file.path.clone());
        self.flush_scroll_memory();
        self.external_file = Some(ExternalFile {
            note_id: file.note.id,
            path: file.path.clone(),
        });
        self.selected_id = Some(file.note.id);
        self.repo.update(file.note);
        self.notes = self.repo.list();
        sort_notes(&mut self.notes);
        self.preview_mode = false;
        self.preview = MarkdownView::default();
        self.preview_key = None;
        self.scroll_owner = None;
        self.scroll_restore = None;
        self.preview_due = Some(Instant::now());
        self.directory_error = None;
        self.save_status = SaveStatus::Saved;
    }

    fn switch_file(
        &mut self,
        window: Window,
        path: PathBuf,
        tx: &Sender<AppEvent>,
        waker: &Waker,
        save_tx: &Option<Sender<SaveRequest>>,
    ) {
        if self.external_file.is_some() && self.save_status != SaveStatus::Saved {
            self.persist_sync(save_tx, window);
            if self.save_status == SaveStatus::Error {
                return;
            }
        }
        self.reload_file(window, path, tx, waker);
    }

    fn reload_file(&mut self, window: Window, path: PathBuf, tx: &Sender<AppEvent>, waker: &Waker) {
        let pending = (self.current_file_path().as_deref() == Some(path.as_path())
            && self.save_status != SaveStatus::Saved)
            .then(|| {
                self.selected_note()
                    .map(|note| note.content.clone())
                    .unwrap_or_default()
            });
        self.save_due = None;
        self.file_loading = true;
        self.file_generation = self.file_generation.wrapping_add(1);
        let generation = self.file_generation;
        let tx = tx.clone();
        let waker = waker.clone();
        std::thread::spawn(move || {
            let result = (|| {
                if let Some(content) = pending {
                    fs::write(&path, content).map_err(|error| error.to_string())?;
                }
                crate::model::open_markdown(path.clone()).map_err(|error| error.to_string())
            })();
            let _ = tx.send(AppEvent::File {
                window,
                generation,
                path,
                result,
            });
            waker.wake();
        });
    }

    fn load_directory(
        &mut self,
        window: Window,
        path: PathBuf,
        record: bool,
        tx: &Sender<AppEvent>,
        waker: &Waker,
    ) {
        self.directory_generation = self.directory_generation.wrapping_add(1);
        self.directory_error = None;
        self.clear_search();
        let root = match DirectoryNode::root(path) {
            Ok(root) => root,
            Err(error) => {
                self.directory = None;
                self.directory_loading = false;
                self.directory_error = Some(format!("打开目录失败：{error}"));
                return;
            }
        };
        if record {
            self.session.record_directory(root.path.clone());
        }
        let path = root.path.clone();
        self.directory = Some(DirectoryTree::new(root));
        self.directory_loading = true;
        self.directory_poll_due = Some(Instant::now() + DIRECTORY_POLL_INTERVAL);
        self.load_directory_children(window, path, tx, waker);
    }

    /// Reads the listing of a directory that was expanded for the first time.
    fn load_directory_children(
        &mut self,
        window: Window,
        path: PathBuf,
        tx: &Sender<AppEvent>,
        waker: &Waker,
    ) {
        let Some(read) = self.directory.as_mut().and_then(|tree| tree.begin_load(&path)) else {
            return;
        };
        let generation = self.directory_generation;
        let tx = tx.clone();
        let waker = waker.clone();
        std::thread::spawn(move || {
            let result = directory::read_children(&path).map_err(|error| error.to_string());
            let _ = tx.send(AppEvent::DirectoryChildren {
                window,
                generation,
                path,
                read,
                result,
            });
            waker.wake();
        });
    }

    /// Reads the listings of the open directories again and reports the ones that changed.
    fn poll_directory(&mut self, window: Window, tx: &Sender<AppEvent>, waker: &Waker) {
        if self.directory_polling.swap(true, Ordering::SeqCst) {
            return;
        }
        let reads = match self.directory.as_mut() {
            Some(tree) => tree.begin_poll(),
            None => Vec::new(),
        };
        if reads.is_empty() {
            self.directory_polling.store(false, Ordering::SeqCst);
            return;
        }
        let generation = self.directory_generation;
        let polling = self.directory_polling.clone();
        let cost = self.directory_poll_cost.clone();
        let tx = tx.clone();
        let waker = waker.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            // Lets the next look start once this one is over, whatever happens.
            struct Polling(Arc<AtomicBool>);

            impl Drop for Polling {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::SeqCst);
                }
            }

            let _polling = Polling(polling);
            let mut changed = Vec::new();
            for read in reads {
                let fresh = directory::read_children(&read.path);
                if let Some(change) = read.change(fresh) {
                    changed.push(change);
                }
            }
            cost.store(started.elapsed().as_micros() as u64, Ordering::Relaxed);
            if !changed.is_empty() {
                let _ = tx.send(AppEvent::DirectoryChanged {
                    window,
                    generation,
                    changed,
                });
                waker.wake();
            }
        });
    }

    /// Looks for the entries of the open directory whose name contains `query`, in the
    /// background.
    fn start_search(&mut self, window: Window, query: &str, tx: &Sender<AppEvent>, waker: &Waker) {
        let Some(root) = self.directory.as_ref().map(|tree| tree.root().clone()) else {
            return;
        };
        self.search_count = self.search_count.wrapping_add(1);
        let search = self.search_count;
        self.search_pending = Some((query.to_string(), search));
        let generation = self.directory_generation;
        let query = query.to_string();
        let tx = tx.clone();
        let waker = waker.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = directory::search(&root, &query);
            let _ = tx.send(AppEvent::DirectorySearch {
                window,
                generation,
                search,
                result,
                elapsed: started.elapsed(),
            });
            waker.wake();
        });
    }

    fn apply_directory_search(&mut self, search: u64, result: SearchResult, elapsed: Duration) {
        if self
            .search_pending
            .as_ref()
            .is_none_or(|(_, pending)| *pending != search)
        {
            return;
        }
        if let Some((query, _)) = self.search_pending.take() {
            self.search_query = query;
            self.search_result = Some(result);
            // A search that takes long is not repeated every few seconds.
            self.search_refresh_due =
                Some(Instant::now() + SEARCH_REFRESH_INTERVAL.max(elapsed * 10));
        }
    }

    fn clear_search(&mut self) {
        self.search_result = None;
        self.search_query.clear();
        self.search_pending = None;
        self.search_due = None;
        self.search_refresh_due = None;
    }

    fn close_directory(&mut self) {
        self.directory_generation = self.directory_generation.wrapping_add(1);
        self.directory = None;
        self.directory_loading = false;
        self.directory_error = None;
        self.directory_poll_due = None;
        self.clear_search();
        self.session.close_directory();
    }

    fn close_file(&mut self, save_tx: &Option<Sender<SaveRequest>>, window: Window) {
        if self.external_file.is_none() {
            return;
        }
        self.file_generation = self.file_generation.wrapping_add(1);
        self.file_loading = false;
        self.persist_sync(save_tx, window);
        if self.save_status == SaveStatus::Error {
            return;
        }
        let file = self.external_file.take().expect("external file exists");
        self.repo.delete(file.note_id);
        self.notes = self.repo.list();
        sort_notes(&mut self.notes);
        self.selected_id = self.notes.first().map(|note| note.id);
        self.preview = MarkdownView::default();
        self.preview_due = Some(Instant::now());
        self.flush_scroll_memory();
        self.session.close_file();
        self.directory_error = None;
        self.save_status = SaveStatus::Saved;
    }

    fn create_note(&mut self) {
        self.file_generation = self.file_generation.wrapping_add(1);
        self.file_loading = false;
        let note = self.repo.create("未命名笔记".to_string(), String::new());
        self.notes = self.repo.list();
        self.selected_id = Some(note.id);
        self.preview_mode = true;
        self.preview_due = Some(Instant::now());
        self.save_status = SaveStatus::Saved;
        self.focus_title = true;
    }

    fn delete_note(&mut self, id: u64) {
        if !self.repo.delete(id) {
            return;
        }
        self.file_generation = self.file_generation.wrapping_add(1);
        self.file_loading = false;
        self.notes = self.repo.list();
        sort_notes(&mut self.notes);
        self.selected_id = self.notes.first().map(|note| note.id);
        self.preview = MarkdownView::default();
        self.preview_due = Some(Instant::now());
        self.save_status = SaveStatus::Saved;
    }

    fn toggle_pin(&mut self) {
        if let Some(note) = self.selected_note_mut() {
            note.pinned = !note.pinned;
            note.updated_at = now_secs();
            let snapshot = note.clone();
            self.repo.update(snapshot);
        }
    }

    fn mark_dirty(&mut self) {
        self.save_status = SaveStatus::Saving;
        self.save_due = Some(Instant::now() + SAVE_DEBOUNCE);
        self.preview_due = Some(Instant::now() + PREVIEW_DEBOUNCE);
    }

    fn persist(&mut self, save_tx: &Option<Sender<SaveRequest>>, window: Window) {
        self.save_due = None;
        self.save_generation = self.save_generation.wrapping_add(1);
        let generation = self.save_generation;
        let Some(note) = self.selected_note_mut() else {
            self.save_status = SaveStatus::Saved;
            return;
        };
        note.updated_at = now_secs();
        let snapshot = note.clone();
        self.repo.update(snapshot.clone());
        self.save_status = SaveStatus::Saved;
        if let Some(file) = self
            .external_file
            .as_ref()
            .filter(|file| file.note_id == snapshot.id)
        {
            self.save_status = SaveStatus::Saving;
            let request = SaveRequest {
                window,
                generation,
                path: file.path.clone(),
                content: snapshot.content,
                completion: None,
            };
            if let Some(tx) = save_tx {
                if tx.send(request).is_err() {
                    self.save_status = SaveStatus::Error;
                    self.directory_error = Some("后台保存队列已关闭".to_string());
                }
            } else {
                self.save_status = SaveStatus::Error;
            }
        }
    }

    fn persist_sync(&mut self, save_tx: &Option<Sender<SaveRequest>>, window: Window) {
        self.save_due = None;
        self.save_generation = self.save_generation.wrapping_add(1);
        let generation = self.save_generation;
        let Some(note) = self.selected_note_mut() else {
            return;
        };
        note.updated_at = now_secs();
        let snapshot = note.clone();
        self.repo.update(snapshot.clone());
        let Some(file) = self
            .external_file
            .as_ref()
            .filter(|file| file.note_id == snapshot.id)
        else {
            self.save_status = SaveStatus::Saved;
            return;
        };
        self.save_status = SaveStatus::Saving;
        let result = if let Some(tx) = save_tx {
            let (completion, wait) = channel();
            let request = SaveRequest {
                window,
                generation,
                path: file.path.clone(),
                content: snapshot.content,
                completion: Some(completion),
            };
            match tx.send(request) {
                Ok(()) => wait
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap_or_else(|error| Err(format!("等待保存完成失败：{error}"))),
                Err(error) => Err(format!("后台保存队列已关闭：{error}")),
            }
        } else {
            fs::write(&file.path, &snapshot.content)
                .map_err(|error| format!("保存失败 {}：{error}", file.path.display()))
        };
        match result {
            Ok(()) => self.save_status = SaveStatus::Saved,
            Err(error) => {
                self.save_status = SaveStatus::Error;
                self.directory_error = Some(error);
            }
        }
    }

    /// Reads the open directories again on a timer, so that changes on disk show up.
    fn tick_directory(&mut self, window: Window, ui: &mut Ui<'_>, tx: &Sender<AppEvent>) {
        let Some(tree) = self.directory.as_ref() else {
            return;
        };
        self.directory_loading = tree.is_reading(&tree.root().path);
        // Reading huge directories takes long: wait ten times as long as the last look took,
        // so that the reading never takes more than a tenth of the time.
        let interval = DIRECTORY_POLL_INTERVAL.max(Duration::from_micros(
            self.directory_poll_cost.load(Ordering::Relaxed).saturating_mul(10),
        ));
        let due = *self
            .directory_poll_due
            .get_or_insert_with(|| Instant::now() + interval);
        if due <= Instant::now() {
            self.directory_poll_due = Some(Instant::now() + interval);
            let waker = ui.waker();
            self.poll_directory(window, tx, &waker);
        }
        if let Some(due) = self.directory_poll_due {
            ui.request_repaint_after(due.saturating_duration_since(Instant::now()));
        }
    }

    /// Searches the whole open directory in the background once typing pauses, and again from
    /// time to time, so that matches show up wherever they are.
    fn tick_search(&mut self, window: Window, ui: &mut Ui<'_>, tx: &Sender<AppEvent>) {
        let query = self.search.to_lowercase();
        if query != self.search_seen {
            self.search_seen = query.clone();
            self.search_due = None;
            self.search_refresh_due = None;
            self.search_pending = None;
            if query.is_empty() {
                self.search_result = None;
                self.search_query.clear();
            }
        }
        if self.directory.is_none() || query.is_empty() {
            return;
        }
        if self
            .search_pending
            .as_ref()
            .is_some_and(|(pending, _)| *pending == query)
        {
            return;
        }
        let wanted = self.search_result.is_none() || self.search_query != query;
        let due = if wanted {
            Some(
                *self
                    .search_due
                    .get_or_insert_with(|| Instant::now() + SEARCH_DEBOUNCE),
            )
        } else {
            self.search_refresh_due
        };
        if due.is_some_and(|due| due <= Instant::now()) {
            if wanted {
                self.search_due = None;
            }
            let waker = ui.waker();
            self.start_search(window, &query, tx, &waker);
        } else if let Some(due) = due {
            ui.request_repaint_after(due.saturating_duration_since(Instant::now()));
        }
    }

    fn tick(
        &mut self,
        window: Window,
        ui: &mut Ui<'_>,
        tx: &Sender<AppEvent>,
        preview_tx: &Sender<PreviewEvent>,
        save_tx: &Option<Sender<SaveRequest>>,
        commands: &mut Vec<UiCommand>,
    ) {
        if let Some(path) = self.pending_directory.take() {
            let waker = ui.waker();
            self.load_directory(window, path, false, tx, &waker);
        }
        self.tick_directory(window, ui, tx);
        self.tick_search(window, ui, tx);
        if self.save_due.is_some_and(|due| due <= Instant::now()) {
            self.persist(save_tx, window);
        } else if let Some(due) = self.save_due {
            ui.request_repaint_after(due.saturating_duration_since(Instant::now()));
        }
        if self.preview_due.is_some_and(|due| due <= Instant::now()) {
            self.preview_due = None;
            let content = self
                .selected_note()
                .map(|note| note.content.clone())
                .unwrap_or_default();
            self.preview_key = self.current_doc_key();
            let waker = ui.waker();
            self.preview.parse(window, &content, preview_tx, &waker);
        } else if let Some(due) = self.preview_due {
            ui.request_repaint_after(due.saturating_duration_since(Instant::now()));
        }
        for path in ui.dropped_files().to_vec() {
            if is_markdown_path(&path) {
                commands.push(UiCommand::OpenPath(path));
            }
        }
        match ui.file_dialog_outcome(("open-file", window)) {
            Some(FileDialogOutcome::Chosen(paths)) => {
                if let Some(path) = paths.first() {
                    commands.push(UiCommand::OpenPath(path.clone()));
                }
            }
            Some(FileDialogOutcome::Unavailable) => {
                self.directory_error = Some("系统无法显示文件选择对话框".to_string());
            }
            _ => {}
        }
        match ui.file_dialog_outcome(("open-directory", window)) {
            Some(FileDialogOutcome::Chosen(paths)) => {
                if let Some(path) = paths.first() {
                    let waker = ui.waker();
                    self.load_directory(window, path.clone(), true, tx, &waker);
                }
            }
            Some(FileDialogOutcome::Unavailable) => {
                self.directory_error = Some("系统无法显示目录选择对话框".to_string());
            }
            _ => {}
        }
    }

    fn show_ui(
        &mut self,
        window: Window,
        ui: &mut Ui<'_>,
        dark: bool,
        preview_tx: &Sender<PreviewEvent>,
        save_tx: &Option<Sender<SaveRequest>>,
        tx: &Sender<AppEvent>,
        update: &UpdateState,
    ) -> Vec<UiCommand> {
        let mut commands = Vec::new();
        self.tick(window, ui, tx, preview_tx, save_tx, &mut commands);
        self.handle_actions(window, ui, save_tx, tx, &mut commands);
        ui.menu_bar().children(|ui| {
            ui.menu("文件").children(|ui| {
                ui.menu_item("打开文件…").action(Command::OpenFile);
                ui.menu_item("打开目录…").action(Command::OpenDirectory);
                ui.menu_item("刷新当前文档").action(Command::Refresh);
            });
            ui.menu("帮助").children(|ui| {
                ui.menu_item("检查更新").action(Command::CheckUpdate);
            });
        });
        let title = self
            .selected_note()
            .map(|note| note.display_title())
            .unwrap_or_else(|| "墨记 — 桌面笔记".to_string());
        ui.set_title(if title.contains("墨记") {
            title
        } else {
            format!("{title} — 墨记")
        });

        let mut sidebar_width = self.sidebar_width;
        ui.resizable(&mut sidebar_width)
            .min(230)
            .first(|ui| {
                self.show_sidebar(window, ui, tx, save_tx, update, &mut commands);
            })
            .second(|ui| {
                ui.column().fill().children(|ui| {
                    self.show_toolbar(window, ui, save_tx);
                    self.show_content(window, ui, dark, preview_tx, save_tx, &mut commands);
                    self.show_status_bar(ui);
                });
            });
        self.sidebar_width = sidebar_width;

        if let Some(id) = self.confirm_delete {
            let title = self
                .notes
                .iter()
                .find(|note| note.id == id)
                .map(|note| note.display_title())
                .unwrap_or_default();
            if ui
                .alert_dialog("delete-note", "删除笔记")
                .description(format!("确定要删除「{title}」吗？删除后无法恢复。"))
                .cancel("取消")
                .confirm("删除")
                .danger()
                .confirmed()
            {
                self.delete_note(id);
                self.confirm_delete = None;
            }
        }
        commands
    }

    fn handle_actions(
        &mut self,
        window: Window,
        ui: &mut Ui<'_>,
        save_tx: &Option<Sender<SaveRequest>>,
        tx: &Sender<AppEvent>,
        commands: &mut Vec<UiCommand>,
    ) {
        if ui.action(Command::NewNote) {
            self.create_note();
        }
        if ui.action(Command::FocusSearch) {
            self.focus_search = true;
        }
        if ui.action(Command::SaveNow) {
            self.persist(save_tx, window);
        }
        if ui.action(Command::TogglePreview) {
            self.preview_mode = !self.preview_mode;
            self.focus_editor = self.preview_mode;
        }
        if ui.action(Command::OpenFile) {
            ui.show_file_dialog(
                ("open-file", window),
                FileDialog::open_file()
                    .title("选择要打开的 Markdown 文件")
                    .filter("Markdown", &["md", "markdown", "mdown", "mkd"]),
            );
        }
        if ui.action(Command::OpenDirectory) {
            ui.show_file_dialog(
                ("open-directory", window),
                FileDialog::open_folder().title("选择要打开的目录"),
            );
        }
        if ui.action(Command::Refresh) {
            self.refresh(window, ui, tx);
        }
        if ui.action(Command::CheckUpdate) {
            commands.push(UiCommand::CheckUpdate);
        }
    }

    fn refresh(&mut self, window: Window, ui: &mut Ui<'_>, tx: &Sender<AppEvent>) {
        let waker = ui.waker();
        if let Some(path) = self.current_file_path() {
            self.reload_file(window, path, tx, &waker);
        }
        if self.directory.is_some() {
            self.directory_poll_due = Some(Instant::now() + DIRECTORY_POLL_INTERVAL);
            self.poll_directory(window, tx, &waker);
            let query = self.search.to_lowercase();
            if !query.is_empty() {
                self.start_search(window, &query, tx, &waker);
            }
        }
    }

    fn show_sidebar(
        &mut self,
        window: Window,
        ui: &mut Ui<'_>,
        tx: &Sender<AppEvent>,
        save_tx: &Option<Sender<SaveRequest>>,
        update: &UpdateState,
        commands: &mut Vec<UiCommand>,
    ) {
        ui.column().fill().bg_surface().children(|ui| {
            ui.column().w_fill().p(12).gap(10).children(|ui| {
                ui.row().w_fill().items_center().children(|ui| {
                    ui.icon(IconName::Bookmark);
                    ui.column().children(|ui| {
                        ui.text("墨记").font_bold();
                        ui.text("本地笔记 · CPUI").text_sm().muted();
                    });
                    ui.spacer();
                    let dark = dark_icon(ui);
                    if ui
                        .button(if dark {
                            "切换浅色主题"
                        } else {
                            "切换深色主题"
                        })
                        .icon(if dark { IconName::Sun } else { IconName::Moon })
                        .ghost()
                        .small()
                        .icon_only()
                        .tooltip("切换浅色 / 深色主题")
                        .clicked()
                    {
                        commands.push(UiCommand::ToggleTheme);
                    }
                });
                let response = ui
                    .text_input(&mut self.search)
                    .placeholder("搜索笔记")
                    .icon(IconName::Search)
                    .clearable()
                    .autofocus()
                    .response();
                if std::mem::take(&mut self.focus_search) {
                    ui.focus(&response);
                }
            });
            let query = self.search.to_lowercase();
            ui.scroll().w_fill().h_fill().px(8).children(|ui| {
                self.show_recent(window, ui, tx, save_tx, &query, commands);
                if self.directory_loading {
                    ui.text("正在读取目录…").muted().text_sm();
                }
                if let Some(error) = self.directory_error.clone() {
                    ui.alert(error).warning();
                }
                let mut close_directory = false;
                let mut loads = Vec::new();
                let mut expanded = None;
                if let Some(directory) = &self.directory {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.sidebar_label("目录");
                        ui.spacer();
                        if ui
                            .button("关闭目录")
                            .icon(IconName::Close)
                            .ghost()
                            .small()
                            .icon_only()
                            .tooltip("关闭目录")
                            .clicked()
                        {
                            close_directory = true;
                        }
                    });
                    // While a search is on, its results stand in for the directory; until they
                    // are in, the tree is shown as it was.
                    let search = self.search_result.as_ref().filter(|_| !query.is_empty());
                    let mut selected = self
                        .current_file_path()
                        .map(if search.is_some() {
                            TreeKey::Search
                        } else {
                            TreeKey::Browse
                        });
                    let before = selected.clone();
                    if let Some(search) = search {
                        if search.root.children.is_empty()
                            && !search.root.node.matches(&self.search_query)
                        {
                            ui.text("没有匹配的项").muted().text_sm();
                        } else {
                            ui.tree(&mut selected).children(|tree| {
                                search_item(tree, &search.root, 0);
                            });
                            if search.truncated {
                                ui.text(format!(
                                    "匹配项较多，仅显示前 {} 项",
                                    directory::MAX_SEARCH_MATCHES
                                ))
                                .muted()
                                .text_sm();
                            }
                        }
                        if self.search_pending.is_some() {
                            ui.text("正在搜索…").muted().text_sm();
                        }
                    } else {
                        let mut open = directory
                            .expanded()
                            .iter()
                            .cloned()
                            .map(TreeKey::Browse)
                            .collect::<BTreeSet<_>>();
                        ui.tree(&mut selected).expanded(&mut open).children(|tree| {
                            directory_item(tree, directory.root(), 0, directory, &mut loads);
                        });
                        expanded = Some(
                            open.into_iter()
                                .filter_map(|key| match key {
                                    TreeKey::Browse(path) => Some(path),
                                    _ => None,
                                })
                                .collect::<BTreeSet<_>>(),
                        );
                    }
                    if selected != before
                        && let Some(TreeKey::Browse(path) | TreeKey::Search(path)) = selected
                    {
                        if is_markdown_path(&path) {
                            commands.push(UiCommand::OpenPath(path));
                        }
                    }
                } else {
                    self.show_notes(ui, &query);
                }
                if close_directory {
                    self.close_directory();
                } else if let Some(directory) = self.directory.as_mut() {
                    if let Some(expanded) = expanded {
                        directory.set_expanded(expanded);
                    }
                    directory.prune();
                    let waker = ui.waker();
                    for path in loads {
                        self.load_directory_children(window, path, tx, &waker);
                    }
                }
            });
            let count = self.notes.len();
            let pinned = self.notes.iter().filter(|note| note.pinned).count();
            ui.column().w_fill().p(12).gap(6).children(|ui| {
                ui.button("新建笔记")
                    .icon(IconName::Plus)
                    .primary()
                    .w_fill()
                    .action(Command::NewNote);
                ui.text(format!("共 {count} 篇 · 置顶 {pinned} 篇"))
                    .text_sm()
                    .muted();
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    ui.text(format!("版本 v{}", update::CURRENT_VERSION))
                        .text_sm()
                        .muted();
                    ui.spacer();
                    match update {
                        UpdateState::Checking => {
                            ui.text("检查更新中…").text_sm().muted();
                        }
                        UpdateState::Available { .. } => {
                            ui.badge("有新版本").tone(Tone::Success);
                        }
                        UpdateState::UpToDate => {
                            if ui
                                .button("已是最新")
                                .icon(IconName::Refresh)
                                .ghost()
                                .small()
                                .tooltip("当前已是最新版本，点击重新检查")
                                .clicked()
                            {
                                commands.push(UiCommand::CheckUpdate);
                            }
                        }
                        UpdateState::Failed(error) => {
                            if ui
                                .button("重试检查更新")
                                .icon(IconName::Refresh)
                                .ghost()
                                .small()
                                .tooltip(format!("检查更新失败：{error}"))
                                .clicked()
                            {
                                commands.push(UiCommand::CheckUpdate);
                            }
                        }
                        UpdateState::Idle => {
                            if ui
                                .button("检查更新")
                                .icon(IconName::Refresh)
                                .ghost()
                                .small()
                                .tooltip("从 GitHub Releases 检查新版本")
                                .clicked()
                            {
                                commands.push(UiCommand::CheckUpdate);
                            }
                        }
                    }
                });
                if let UpdateState::Available { version, url } = update {
                    if ui
                        .button(format!("新版本 v{version}"))
                        .icon(IconName::Download)
                        .ghost()
                        .small()
                        .w_fill()
                        .tooltip(format!(
                            "发现新版本 v{version}，点击打开发布页面；通过 pacman 安装时可用 paru -Syu 升级"
                        ))
                        .clicked()
                    {
                        commands.push(UiCommand::OpenUrl(url.clone()));
                    }
                }
            });
        });
    }

    fn show_recent(
        &mut self,
        window: Window,
        ui: &mut Ui<'_>,
        tx: &Sender<AppEvent>,
        save_tx: &Option<Sender<SaveRequest>>,
        query: &str,
        commands: &mut Vec<UiCommand>,
    ) {
        let recent = self
            .session
            .recent()
            .iter()
            .filter(|entry| entry.matches(query))
            .cloned()
            .collect::<Vec<_>>();
        if recent.is_empty() {
            return;
        }
        ui.sidebar_label("最近打开");
        for entry in recent {
            ui.key(entry.path.clone(), |ui| {
                let path = entry.path.clone();
                let active = match entry.kind {
                    RecentKind::File => self.current_file_path().as_deref() == Some(path.as_path()),
                    RecentKind::Directory => self
                        .directory
                        .as_ref()
                        .is_some_and(|directory| directory.root().path == path),
                };
                ui.row().w_fill().items_center().children(|ui| {
                    let mut selected = active.then_some(path.clone());
                    if ui
                        .sidebar_item(&mut selected, Some(path.clone()), entry.name())
                        .icon(match entry.kind {
                            RecentKind::File => IconName::FileText,
                            RecentKind::Directory => IconName::Folder,
                        })
                        .badge(match entry.kind {
                            RecentKind::File => "文档",
                            RecentKind::Directory => "目录",
                        })
                        .changed()
                    {
                        match entry.kind {
                            RecentKind::File => commands.push(UiCommand::OpenPath(path.clone())),
                            RecentKind::Directory => {
                                let waker = ui.waker();
                                self.load_directory(window, path.clone(), true, tx, &waker);
                            }
                        }
                    }
                    if ui
                        .button("从最近打开中移除")
                        .icon(IconName::Close)
                        .ghost()
                        .small()
                        .icon_only()
                        .tooltip("关闭并从最近打开中移除")
                        .clicked()
                    {
                        self.session.remove_recent(&path, entry.kind);
                        match entry.kind {
                            RecentKind::File if active => self.close_file(save_tx, window),
                            RecentKind::Directory if active => self.close_directory(),
                            _ => {}
                        }
                    }
                });
            });
        }
    }

    fn show_notes(&mut self, ui: &mut Ui<'_>, query: &str) {
        let mut visible = self
            .notes
            .iter()
            .filter(|note| note.matches(query))
            .cloned()
            .collect::<Vec<_>>();
        sort_notes(&mut visible);
        let pinned = visible
            .iter()
            .filter(|note| note.pinned)
            .cloned()
            .collect::<Vec<_>>();
        let others = visible
            .iter()
            .filter(|note| !note.pinned)
            .cloned()
            .collect::<Vec<_>>();
        if !pinned.is_empty() {
            ui.sidebar_label("置顶");
            for note in pinned {
                self.note_item(ui, &note);
            }
        }
        if !others.is_empty() {
            ui.sidebar_label(format!("全部笔记 · {}", others.len()));
            for note in others {
                self.note_item(ui, &note);
            }
        }
        if visible.is_empty() {
            ui.text("没有匹配的笔记").muted().text_sm();
        }
    }

    fn note_item(&mut self, ui: &mut Ui<'_>, note: &Note) {
        let id = note.id;
        ui.key(id, |ui| {
            if ui
                .sidebar_item(&mut self.selected_id, Some(id), note.display_title())
                .icon(if note.pinned {
                    IconName::Star
                } else {
                    IconName::FileText
                })
                .badge(note.updated_label())
                .changed()
            {
                self.select_note(id);
            }
        });
    }

    fn show_toolbar(
        &mut self,
        window: Window,
        ui: &mut Ui<'_>,
        save_tx: &Option<Sender<SaveRequest>>,
    ) {
        let selected = self.selected_note().cloned();
        let has_note = selected.is_some();
        let border = ui.theme().border;
        ui.row()
            .w_fill()
            .h(56)
            .px(12)
            .gap(8)
            .items_center()
            .border(1, border)
            .children(|ui| {
                if self.preview_mode && has_note {
                    let response = {
                        let note = self.selected_note_mut().expect("selected note");
                        ui.text_input(&mut note.title)
                            .placeholder("未命名笔记")
                            .unframed()
                            .large()
                            .response()
                    };
                    if response.changed() {
                        self.mark_dirty();
                    }
                    if std::mem::take(&mut self.focus_title) {
                        ui.focus(&response);
                    }
                } else {
                    ui.text(
                        selected
                            .as_ref()
                            .map(|note| note.display_title())
                            .unwrap_or_default(),
                    )
                    .text_size(18)
                    .font_bold()
                    .truncate()
                    .selectable();
                }
                ui.spacer();
                ui.badge(self.save_status.label())
                    .tone(match self.save_status {
                        SaveStatus::Saved => Tone::Success,
                        SaveStatus::Saving => Tone::Neutral,
                        SaveStatus::Error => Tone::Danger,
                    });
                if let Some(updated) = selected.as_ref().map(|note| note.updated_label()) {
                    ui.text(updated).text_sm().muted();
                }
                ui.button("刷新")
                    .icon(IconName::Refresh)
                    .ghost()
                    .small()
                    .action(Command::Refresh)
                    .loading(self.directory_loading || self.file_loading)
                    .disabled(
                        (self.current_file_path().is_none() && self.directory.is_none())
                            || self.directory_loading
                            || self.file_loading,
                    );
                if ui
                    .button("置顶 / 取消置顶")
                    .icon(IconName::Star)
                    .ghost()
                    .small()
                    .icon_only()
                    .tooltip("置顶 / 取消置顶")
                    .disabled(!has_note)
                    .clicked()
                {
                    self.toggle_pin();
                }
                ui.button("切换阅读 / 预览模式")
                    .icon(if self.preview_mode {
                        IconName::EyeOff
                    } else {
                        IconName::Eye
                    })
                    .ghost()
                    .small()
                    .icon_only()
                    .tooltip("切换阅读 / 预览模式 (Ctrl/Cmd + E)")
                    .disabled(!has_note)
                    .action(Command::TogglePreview);
                if self.current_file_path().is_some()
                    && ui
                        .button("关闭当前文件")
                        .icon(IconName::Close)
                        .ghost()
                        .small()
                        .icon_only()
                        .tooltip("关闭文件（不删除原文件）")
                        .clicked()
                {
                    self.close_file(save_tx, window);
                }
                if ui
                    .button("删除笔记")
                    .icon(IconName::Trash)
                    .ghost()
                    .danger()
                    .small()
                    .icon_only()
                    .tooltip("删除笔记")
                    .disabled(!has_note)
                    .clicked()
                {
                    self.confirm_delete = self.selected_id;
                    ui.open_dialog("delete-note");
                }
            });
    }

    fn show_content(
        &mut self,
        window: Window,
        ui: &mut Ui<'_>,
        dark: bool,
        preview_tx: &Sender<PreviewEvent>,
        save_tx: &Option<Sender<SaveRequest>>,
        commands: &mut Vec<UiCommand>,
    ) {
        if self.selected_id.is_none() {
            ui.empty("还没有笔记")
                .icon(IconName::FileText)
                .description("点击左下角「新建笔记」，或按 Ctrl/Cmd + N 开始")
                .children(|ui| {
                    ui.button("新建笔记").action(Command::NewNote).primary();
                });
            return;
        }
        let note_path = self.current_file_path();
        if !self.preview_mode {
            if let Some(link) =
                self.show_preview(window, ui, note_path.as_deref(), dark, preview_tx)
            {
                self.open_link(link, note_path.as_deref(), commands);
            }
            return;
        }

        let rows = ((ui.window_size().1 - 190.0) / 22.0).clamp(8.0, 200.0) as u32;
        let mut editor_width = self.editor_width;
        let mut editor_response = None;
        let mut clicked_link = None;
        ui.resizable(&mut editor_width)
            .min(280)
            .max(1000)
            .first(|ui| {
                ui.column().fill().p(14).children(|ui| {
                    let response = {
                        let note = self.selected_note_mut().expect("selected note");
                        ui.text_input(&mut note.content)
                            .placeholder("开始写作…支持 Markdown 语法")
                            .multiline(rows)
                            .unframed()
                            .response()
                    };
                    if response.changed() {
                        self.mark_dirty();
                    }
                    if std::mem::take(&mut self.focus_editor) {
                        ui.focus(&response);
                    }
                    self.handle_editor_clipboard(ui, &response);
                    editor_response = Some(response);
                });
            })
            .second(|ui| {
                clicked_link =
                    self.show_preview(window, ui, note_path.as_deref(), dark, preview_tx);
            });
        self.editor_width = editor_width;
        let _ = editor_response;
        let _ = save_tx;
        if let Some(link) = clicked_link {
            self.open_link(link, note_path.as_deref(), commands);
        }
    }

    fn show_preview(
        &mut self,
        window: Window,
        ui: &mut Ui<'_>,
        note_path: Option<&Path>,
        dark: bool,
        preview_tx: &Sender<PreviewEvent>,
    ) -> Option<String> {
        let width = ui.window_size().0;
        let max_width = if self.preview_mode {
            (width - self.sidebar_width - self.editor_width - 90.0).max(160.0)
        } else {
            (width - self.sidebar_width - 90.0).max(240.0)
        };
        let output = self
            .preview
            .show(ui, window, note_path, dark, max_width, preview_tx);
        let area = output.area;
        let key = self.current_doc_key();
        let ready = self.preview.is_ready() && key.is_some() && self.preview_key == key;
        if ready && let Some(key) = key {
            let area_id = area.id();
            if self.scroll_owner.as_ref() != Some(&(key.clone(), area_id)) {
                self.scroll_owner = Some((key.clone(), area_id));
                self.scroll_restore = self.scroll_memory.get(&key).copied();
            }
            if let Some(target) = self.scroll_restore {
                if output.virtualized
                    && let Some(row) = target.row
                    && output.rows > 0
                {
                    ui.set_top_row(&area, row.min(output.rows - 1), target.row_offset);
                } else {
                    ui.set_scroll_offset(&area, target.offset);
                }
                if self.preview.is_settled() {
                    self.scroll_restore = None;
                }
            } else if let Some(metrics) = ui.scroll_metrics(&area) {
                let scroll = if output.virtualized {
                    let (row, row_offset) = ui.top_row(&area);
                    MarkdownScroll {
                        offset: metrics.offset,
                        row: Some(row),
                        row_offset,
                    }
                } else {
                    MarkdownScroll {
                        offset: metrics.offset,
                        row: None,
                        row_offset: 0.0,
                    }
                };
                self.scroll_memory.insert(key, scroll);
            }
        }
        output.clicked_link
    }

    fn handle_editor_clipboard(&mut self, ui: &mut Ui<'_>, response: &Response) {
        if response.pasted()
            && let Some(image) = ui.clipboard_image()
        {
            match crate::clipboard::save_pasted_image(&image, self.current_file_path().as_deref()) {
                Ok(destination) => {
                    let markdown = format!("![图片](<{destination}>)");
                    let range = ui
                        .text_selection(response)
                        .map(|selection| selection.range())
                        .unwrap_or_else(|| {
                            let len = self
                                .selected_note()
                                .map(|note| note.content.len())
                                .unwrap_or(0);
                            len..len
                        });
                    ui.replace_text(response, range, &markdown);
                    self.mark_dirty();
                }
                Err(error) => self.directory_error = Some(format!("保存粘贴图片失败：{error}")),
            }
        }
        if ui.key_pressed_on(response, Key::Copy)
            && let Some(selection) = ui.text_selection(response)
        {
            let range = selection.range();
            if range.start < range.end {
                let selected = self
                    .selected_note()
                    .and_then(|note| note.content.get(range));
                if let Some(image) = selected.and_then(|text| {
                    crate::clipboard::markdown_image(text, self.current_file_path().as_deref())
                }) {
                    ui.copy_image(image);
                }
            }
        }
    }

    fn open_link(&mut self, link: String, note_path: Option<&Path>, commands: &mut Vec<UiCommand>) {
        if link.starts_with("http://") || link.starts_with("https://") {
            if let Err(error) = open_external(&link) {
                self.directory_error = Some(format!("打开链接失败：{error}"));
            }
            return;
        }
        let path = PathBuf::from(link.strip_prefix("file://").unwrap_or(&link));
        let path = if path.is_absolute() {
            path
        } else if let Some(parent) = note_path.and_then(Path::parent) {
            parent.join(path)
        } else {
            path
        };
        if is_markdown_path(&path) {
            commands.push(UiCommand::OpenPath(path));
        } else if let Err(error) = open_external(&path.to_string_lossy()) {
            self.directory_error = Some(format!("打开链接失败：{error}"));
        }
    }

    fn show_status_bar(&self, ui: &mut Ui<'_>) {
        let border = ui.theme().border;
        let file_path = self.current_file_path();
        let path = file_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "未关联文件".to_string());
        let mut copy_path = None;
        ui.row().w_fill().px(12).py(5).gap(16).border(1, border).children(|ui| {
            if let Some(path) = &file_path {
                let clicked = ui
                    .rich_text::<()>(|t| {
                        t.text("路径：");
                        t.link(path.display().to_string(), ());
                    })
                    .text_sm()
                    .muted()
                    .w_fill()
                    .truncate()
                    .selectable()
                    .clicked_key()
                    .is_some();
                if clicked {
                    copy_path = Some(path.clone());
                }
            } else {
                ui.text(format!("路径：{path}")).text_sm().muted().w_fill().truncate();
            }
            ui.text("编码：UTF-8").text_sm().muted();
        });
        if let Some(path) = copy_path {
            ui.copy_text(path.display());
        }
    }
}

/// What a row of the directory tree stands for: an entry of the open directory, a search
/// result, or a line that only tells what is going on. The tree keeps expansion by value, so
/// the kinds must not share values.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum TreeKey {
    Browse(PathBuf),
    Search(PathBuf),
    Notice(PathBuf),
}

/// Declares `node` and, once it is expanded, the entries of the directory it stands for: they
/// are read in the background the first time, and `loads` is told where that is needed.
fn directory_item(
    tree: &mut TreeUi<'_, '_, TreeKey>,
    node: &DirectoryNode,
    depth: usize,
    directory: &DirectoryTree,
    loads: &mut Vec<PathBuf>,
) {
    let icon = directory_icon(node, depth);
    if !node.is_dir {
        tree.item(TreeKey::Browse(node.path.clone()), &node.name)
            .icon(icon)
            .show();
        return;
    }
    tree.item(TreeKey::Browse(node.path.clone()), &node.name)
        .icon(icon)
        .children(|tree| match directory.listing(&node.path) {
            Some(Ok(children)) => {
                for child in children.iter().take(directory::MAX_LISTED_ENTRIES) {
                    directory_item(tree, child, depth + 1, directory, loads);
                }
                if children.len() > directory::MAX_LISTED_ENTRIES {
                    tree.item(
                        TreeKey::Notice(node.path.clone()),
                        format!("该目录项较多，仅显示前 {} 项", directory::MAX_LISTED_ENTRIES),
                    )
                    .show();
                }
            }
            Some(Err(error)) => {
                tree.item(
                    TreeKey::Notice(node.path.clone()),
                    format!("无法读取：{error}"),
                )
                .show();
            }
            None => {
                if !directory.is_reading(&node.path) {
                    loads.push(node.path.clone());
                }
                tree.item(TreeKey::Notice(node.path.clone()), "正在读取…")
                    .show();
            }
        });
}

/// Declares a search result and the matches below it.
fn search_item(tree: &mut TreeUi<'_, '_, TreeKey>, node: &SearchNode, depth: usize) {
    let icon = directory_icon(&node.node, depth);
    if node.children.is_empty() {
        tree.item(TreeKey::Search(node.node.path.clone()), &node.node.name)
            .icon(icon)
            .show();
    } else {
        tree.item(TreeKey::Search(node.node.path.clone()), &node.node.name)
            .icon(icon)
            .default_open(true)
            .children(|tree| {
                for child in &node.children {
                    search_item(tree, child, depth + 1);
                }
            });
    }
}

fn directory_icon(node: &DirectoryNode, depth: usize) -> IconName {
    if node.is_dir {
        if depth == 0 {
            IconName::FolderOpen
        } else {
            IconName::Folder
        }
    } else if node.is_markdown_file() {
        file_icon(node)
    } else {
        IconName::File
    }
}

fn file_icon(node: &DirectoryNode) -> IconName {
    let extension = node
        .path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "md" | "markdown" | "mdown" | "mkd" | "txt" | "text" | "log" | "pdf" | "doc" | "docx"
        | "rtf" | "odt" => IconName::FileText,
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "bmp" | "ico" | "avif" => {
            IconName::FileImage
        }
        "rs" | "ts" | "tsx" | "js" | "jsx" | "json" | "toml" | "yaml" | "yml" | "xml" | "html"
        | "css" | "py" | "java" | "c" | "h" | "cpp" | "go" | "rb" | "php" | "swift" | "sh"
        | "sql" => IconName::FileCode,
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" => IconName::FileArchive,
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => IconName::Music,
        "mp4" | "mov" | "mkv" | "avi" | "webm" => IconName::FileVideo,
        "db" | "sqlite" | "sqlite3" => IconName::Database,
        "ttf" | "otf" | "woff" | "woff2" => IconName::Type,
        _ => IconName::File,
    }
}

fn sort_notes(notes: &mut [Note]) {
    notes.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then(b.updated_at.cmp(&a.updated_at))
    });
}

fn is_markdown_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "md" | "markdown" | "mdown" | "mkd"
            )
        })
}

fn open_external(target: &str) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(target).spawn()?;
    Ok(())
}

fn dark_icon(ui: &Ui<'_>) -> bool {
    ui.theme().is_dark()
}
