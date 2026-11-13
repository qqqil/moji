import {
  BookOpenText,
  FileText,
  Pin,
  Plus,
  Search,
  TerminalSquare,
  Trash2,
  X,
} from 'lucide-react';
import type { Note } from '../../shared/types';
import { plainTextExcerpt } from '../lib/markdown';

interface SidebarProps {
  notes: Note[];
  currentId?: string;
  query: string;
  isOpen: boolean;
  isLoading: boolean;
  onQueryChange: (query: string) => void;
  onSelect: (id: string) => void;
  onCreate: () => void;
  onDelete: (id: string) => void;
  onOpenApi: () => void;
  onClose: () => void;
}

function formatUpdatedAt(value: string) {
  const date = new Date(value);
  const difference = Date.now() - date.getTime();
  if (difference < 60_000) return '刚刚';
  if (difference < 3_600_000) return `${Math.floor(difference / 60_000)} 分钟前`;
  if (difference < 86_400_000 && new Date().getDate() === date.getDate()) {
    return new Intl.DateTimeFormat('zh-CN', { hour: '2-digit', minute: '2-digit' }).format(date);
  }
  return new Intl.DateTimeFormat('zh-CN', { month: 'short', day: 'numeric' }).format(date);
}

export function Sidebar({
  notes,
  currentId,
  query,
  isOpen,
  isLoading,
  onQueryChange,
  onSelect,
  onCreate,
  onDelete,
  onOpenApi,
  onClose,
}: SidebarProps) {
  return (
    <aside className={`sidebar ${isOpen ? 'is-open' : ''}`}>
      <div className="brand">
        <div className="brand-mark"><BookOpenText size={22} strokeWidth={1.8} /></div>
        <div className="brand-name">
          <strong>墨记</strong>
          <span>MOJI NOTES</span>
        </div>
        <button className="icon-button sidebar-close" type="button" onClick={onClose} aria-label="关闭笔记列表">
          <X size={19} />
        </button>
      </div>

      <div className="sidebar-primary">
        <button className="new-note-button" type="button" onClick={onCreate}>
          <Plus size={18} />
          <span>新建笔记</span>
          <kbd>⌘ N</kbd>
        </button>
        <label className="search-field">
          <Search size={16} />
          <input
            type="search"
            value={query}
            onChange={(event) => onQueryChange(event.target.value)}
            placeholder="搜索笔记…"
            aria-label="搜索笔记"
          />
          {query && (
            <button type="button" onClick={() => onQueryChange('')} aria-label="清空搜索">
              <X size={14} />
            </button>
          )}
        </label>
      </div>

      <div className="note-list-heading">
        <span>{query ? '搜索结果' : '全部笔记'}</span>
        <span className="note-count">{notes.length}</span>
      </div>

      <nav className="note-list" aria-label="笔记列表">
        {notes.map((note) => (
          <div className={`note-item ${note.id === currentId ? 'is-active' : ''}`} key={note.id}>
            <button className="note-select" type="button" onClick={() => onSelect(note.id)}>
              <span className="note-item-title">
                {note.pinned && <Pin size={12} fill="currentColor" />}
                <span>{note.title || '未命名笔记'}</span>
              </span>
              <span className="note-excerpt">{plainTextExcerpt(note.content)}</span>
              <span className="note-date">{formatUpdatedAt(note.updatedAt)}</span>
            </button>
            <button
              className="note-delete"
              type="button"
              onClick={() => onDelete(note.id)}
              aria-label={`删除《${note.title || '未命名笔记'}》`}
              title="删除笔记"
            >
              <Trash2 size={14} />
            </button>
          </div>
        ))}

        {!isLoading && notes.length === 0 && (
          <div className="note-list-empty">
            <FileText size={28} strokeWidth={1.4} />
            <strong>{query ? '没有找到相关笔记' : '还没有笔记'}</strong>
            <span>{query ? '换个关键词试试看' : '从一个想法开始吧'}</span>
          </div>
        )}
        {isLoading && (
          <div className="note-list-skeleton" aria-label="正在加载笔记">
            {[0, 1, 2].map((item) => <div key={item}><span /><span /><span /></div>)}
          </div>
        )}
      </nav>

      <div className="sidebar-footer">
        <button className="api-entry" type="button" onClick={onOpenApi}>
          <span className="api-entry-icon"><TerminalSquare size={18} /></span>
          <span><strong>Agent API</strong><small>让 AI 帮你管理笔记</small></span>
          <span className="api-badge">REST</span>
        </button>
        <div className="storage-status"><span /> SQLite 本地持久化</div>
      </div>
    </aside>
  );
}
