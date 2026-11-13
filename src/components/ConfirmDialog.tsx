import { useEffect } from 'react';
import { LoaderCircle, Trash2, X } from 'lucide-react';

interface ConfirmDialogProps {
  title: string;
  isDeleting: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}

export function ConfirmDialog({ title, isDeleting, onCancel, onConfirm }: ConfirmDialogProps) {
  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !isDeleting) onCancel();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isDeleting, onCancel]);

  return (
    <div className="modal-backdrop" onMouseDown={(event) => {
      if (event.target === event.currentTarget && !isDeleting) onCancel();
    }}>
      <section className="modal confirm-dialog" role="alertdialog" aria-modal="true" aria-labelledby="confirm-title">
        <button className="icon-button modal-close" type="button" onClick={onCancel} disabled={isDeleting} aria-label="取消删除">
          <X size={18} />
        </button>
        <div className="danger-icon"><Trash2 size={22} /></div>
        <h2 id="confirm-title">删除这篇笔记？</h2>
        <p>《{title || '未命名笔记'}》将被永久删除，此操作无法撤销。</p>
        <div className="confirm-actions">
          <button type="button" className="secondary-button" onClick={onCancel} disabled={isDeleting}>保留笔记</button>
          <button type="button" className="danger-button" onClick={onConfirm} disabled={isDeleting}>
            {isDeleting && <LoaderCircle className="spin" size={16} />}
            {isDeleting ? '正在删除…' : '确认删除'}
          </button>
        </div>
      </section>
    </div>
  );
}
