import { useCallback, useEffect, useRef, useState } from 'react';
import {
  CircleAlert,
  Database,
  FilePlus2,
  FileText,
  LoaderCircle,
  Upload,
  X,
} from 'lucide-react';
import { ApiDialog } from './components/ApiDialog';
import { ConfirmDialog } from './components/ConfirmDialog';
import { Editor } from './components/Editor';
import { Preview } from './components/Preview';
import { Sidebar } from './components/Sidebar';
import { Toolbar } from './components/Toolbar';
import type { ViewMode } from './components/Toolbar';
import { useNotes } from './hooks/useNotes';
import { notesApi, setApiToken } from './lib/api';

export default function App() {
  const {
    notes,
    currentNote,
    query,
    setQuery,
    isLoading,
    isNoteLoading,
    isRefreshing,
    saveState,
    error,
    needsAuth,
    setError,
    selectNote,
    updateCurrentNote,
    createNote,
    deleteNote,
    saveNow,
    refresh,
  } = useNotes();
  const [viewMode, setViewMode] = useState<ViewMode>(() => window.innerWidth < 800 ? 'edit' : 'split');
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [apiOpen, setApiOpen] = useState(false);
  const [deleteTargetId, setDeleteTargetId] = useState<string | null>(null);
  const [isDeleting, setIsDeleting] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (needsAuth) setApiOpen(true);
  }, [needsAuth]);

  const handleCreate = useCallback(async () => {
    const created = await createNote({ title: '未命名笔记', content: '' });
    if (created) {
      setSidebarOpen(false);
      if (window.innerWidth < 800) setViewMode('edit');
    }
  }, [createNote]);

  useEffect(() => {
    const handleShortcut = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey)) return;
      if (event.key.toLowerCase() === 's') {
        event.preventDefault();
        void saveNow();
      } else if (event.key.toLowerCase() === 'n') {
        event.preventDefault();
        void handleCreate();
      }
    };
    window.addEventListener('keydown', handleShortcut);
    return () => window.removeEventListener('keydown', handleShortcut);
  }, [handleCreate, saveNow]);

  const handleSelect = async (id: string) => {
    await selectNote(id);
    setSidebarOpen(false);
    setViewMode(window.innerWidth < 800 ? 'preview' : 'split');
  };

  const handleImport = async (file: File) => {
    if (file.size > 1_500_000) {
      setError('文件过大，请选择小于 1.5 MB 的 Markdown 文件。');
      return;
    }
    const markdown = await file.text();
    const heading = markdown.match(/^\s*#\s+(.+?)(?:\r?\n|$)/);
    const title = heading?.[1]?.trim() || file.name.replace(/\.(md|markdown|txt)$/i, '');
    const content = heading ? markdown.slice(heading[0].length).replace(/^\r?\n/, '') : markdown;
    const created = await createNote({ title, content });
    if (created) {
      setSidebarOpen(false);
      if (window.innerWidth < 800) setViewMode('edit');
    }
  };

  const handleExport = () => {
    if (!currentNote) return;
    const markdown = `# ${currentNote.title || '未命名笔记'}\n\n${currentNote.content}`;
    const url = URL.createObjectURL(new Blob([markdown], { type: 'text/markdown;charset=utf-8' }));
    const anchor = document.createElement('a');
    anchor.href = url;
    anchor.download = `${(currentNote.title || '未命名笔记').replace(/[\\/:*?"<>|]/g, '-')}.md`;
    anchor.click();
    URL.revokeObjectURL(url);
  };

  const confirmDelete = async () => {
    if (!deleteTargetId) return;
    setIsDeleting(true);
    const deleted = await deleteNote(deleteTargetId);
    setIsDeleting(false);
    if (deleted) setDeleteTargetId(null);
  };

  const handleTokenSubmit = async (token: string) => {
    setApiToken(token);
    try {
      await notesApi.list('');
      await refresh();
      return true;
    } catch {
      await refresh();
      return false;
    }
  };

  const deleteTarget = notes.find((note) => note.id === deleteTargetId) || null;
  const characterCount = currentNote?.content.replace(/\s/g, '').length || 0;

  return (
    <div className="app-shell">
      <Sidebar
        notes={notes}
        currentId={currentNote?.id}
        query={query}
        isOpen={sidebarOpen}
        isLoading={isLoading}
        onQueryChange={setQuery}
        onSelect={(id) => void handleSelect(id)}
        onCreate={() => void handleCreate()}
        onDelete={setDeleteTargetId}
        onOpenApi={() => setApiOpen(true)}
        onClose={() => setSidebarOpen(false)}
      />
      {sidebarOpen && <button className="sidebar-backdrop" type="button" onClick={() => setSidebarOpen(false)} aria-label="关闭笔记列表" />}

      <main className="workspace">
        <Toolbar
          note={currentNote}
          mode={viewMode}
          saveState={saveState}
          isRefreshing={isRefreshing}
          onModeChange={setViewMode}
          onTogglePin={() => currentNote && updateCurrentNote({ pinned: !currentNote.pinned })}
          onImport={() => fileInputRef.current?.click()}
          onExport={handleExport}
          onRefresh={() => void refresh()}
          onOpenApi={() => setApiOpen(true)}
          onOpenSidebar={() => setSidebarOpen(true)}
        />

        {error && (
          <div className="error-banner" role="alert">
            <CircleAlert size={16} />
            <span>{error}</span>
            <button type="button" onClick={() => setError('')} aria-label="关闭错误提示"><X size={15} /></button>
          </div>
        )}

        <div className={`workspace-content mode-${viewMode}`}>
          {currentNote ? (
            <>
              <Editor note={currentNote} onChange={updateCurrentNote} onSave={() => void saveNow()} />
              <Preview note={currentNote} />
            </>
          ) : isLoading ? (
            <div className="workspace-empty loading-empty">
              <LoaderCircle size={28} className="spin" />
              <p>正在打开你的笔记空间…</p>
            </div>
          ) : (
            <div className="workspace-empty">
              <div className="empty-illustration"><FileText size={34} strokeWidth={1.3} /></div>
              <span className="eyebrow">A QUIET PLACE FOR YOUR IDEAS</span>
              <h1>让下一个想法，从这里开始。</h1>
              <p>新建一篇笔记，或导入已有的 Markdown 文档。</p>
              <div className="empty-actions">
                <button className="primary-button" type="button" onClick={() => void handleCreate()}><FilePlus2 size={17} /> 新建笔记</button>
                <button className="secondary-button" type="button" onClick={() => fileInputRef.current?.click()}><Upload size={17} /> 导入 Markdown</button>
              </div>
            </div>
          )}
          {isNoteLoading && <div className="note-loading-overlay"><LoaderCircle className="spin" size={24} /></div>}
        </div>

        <footer className="workspace-statusbar">
          <span><Database size={12} /> 本地服务端</span>
          <span className="statusbar-center">Markdown · UTF-8</span>
          <span>{characterCount.toLocaleString('zh-CN')} 字</span>
        </footer>
      </main>

      <input
        ref={fileInputRef}
        type="file"
        accept=".md,.markdown,.txt,text/markdown,text/plain"
        hidden
        onChange={(event) => {
          const file = event.target.files?.[0];
          if (file) void handleImport(file);
          event.target.value = '';
        }}
      />

      {apiOpen && (
        <ApiDialog
          requiresAuth={needsAuth}
          onClose={() => setApiOpen(false)}
          onTokenSubmit={handleTokenSubmit}
        />
      )}
      {deleteTarget && (
        <ConfirmDialog
          title={deleteTarget.title}
          isDeleting={isDeleting}
          onCancel={() => setDeleteTargetId(null)}
          onConfirm={() => void confirmDelete()}
        />
      )}
    </div>
  );
}
