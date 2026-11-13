import {
  Braces,
  Check,
  CircleAlert,
  Cloud,
  Columns2,
  Download,
  Eye,
  FolderClosed,
  LoaderCircle,
  Menu,
  PencilLine,
  Pin,
  RefreshCw,
  Upload,
} from 'lucide-react';
import type { Note } from '../../shared/types';
import type { SaveState } from '../hooks/useNotes';

export type ViewMode = 'edit' | 'split' | 'preview';

interface ToolbarProps {
  note: Note | null;
  mode: ViewMode;
  saveState: SaveState;
  isRefreshing: boolean;
  onModeChange: (mode: ViewMode) => void;
  onTogglePin: () => void;
  onImport: () => void;
  onExport: () => void;
  onRefresh: () => void;
  onOpenApi: () => void;
  onOpenSidebar: () => void;
}

const saveLabels: Record<SaveState, string> = {
  saved: '所有更改已保存',
  unsaved: '等待自动保存',
  saving: '正在保存…',
  error: '保存失败',
};

export function Toolbar({
  note,
  mode,
  saveState,
  isRefreshing,
  onModeChange,
  onTogglePin,
  onImport,
  onExport,
  onRefresh,
  onOpenApi,
  onOpenSidebar,
}: ToolbarProps) {
  return (
    <header className="workspace-toolbar">
      <div className="toolbar-location">
        <button className="icon-button mobile-menu" type="button" onClick={onOpenSidebar} aria-label="打开笔记列表">
          <Menu size={20} />
        </button>
        <FolderClosed size={16} />
        <span>我的笔记</span>
        <span className="breadcrumb-separator">/</span>
        <strong>{note?.title || '未命名笔记'}</strong>
      </div>

      <div className="view-switch" aria-label="编辑器视图">
        <button type="button" className={mode === 'edit' ? 'is-active' : ''} onClick={() => onModeChange('edit')} title="仅编辑">
          <PencilLine size={15} /><span>编辑</span>
        </button>
        <button type="button" className={mode === 'split' ? 'is-active' : ''} onClick={() => onModeChange('split')} title="分屏">
          <Columns2 size={15} /><span>分屏</span>
        </button>
        <button type="button" className={mode === 'preview' ? 'is-active' : ''} onClick={() => onModeChange('preview')} title="仅预览">
          <Eye size={15} /><span>预览</span>
        </button>
      </div>

      <div className="toolbar-actions">
        <span className={`save-status is-${saveState}`}>
          {saveState === 'saved' && <Check size={14} />}
          {saveState === 'unsaved' && <Cloud size={14} />}
          {saveState === 'saving' && <LoaderCircle size={14} className="spin" />}
          {saveState === 'error' && <CircleAlert size={14} />}
          <span>{saveLabels[saveState]}</span>
        </span>
        <button className="agent-button" type="button" onClick={onOpenApi}><Braces size={15} /><span>Agent API</span></button>
        <span className="toolbar-divider" />
        <button className={`icon-button ${note?.pinned ? 'is-pinned' : ''}`} type="button" onClick={onTogglePin} disabled={!note} title={note?.pinned ? '取消置顶' : '置顶笔记'} aria-label={note?.pinned ? '取消置顶' : '置顶笔记'}>
          <Pin size={17} fill={note?.pinned ? 'currentColor' : 'none'} />
        </button>
        <button className="icon-button" type="button" onClick={onRefresh} disabled={isRefreshing} title="刷新笔记" aria-label="刷新笔记">
          <RefreshCw size={17} className={isRefreshing ? 'spin' : ''} />
        </button>
        <button className="icon-button" type="button" onClick={onImport} title="导入 Markdown" aria-label="导入 Markdown">
          <Upload size={17} />
        </button>
        <button className="icon-button" type="button" onClick={onExport} disabled={!note} title="导出 Markdown" aria-label="导出 Markdown">
          <Download size={17} />
        </button>
      </div>
    </header>
  );
}
