import { useMemo } from 'react';
import type { Note } from '../../shared/types';
import { renderMarkdown } from '../lib/markdown';

interface PreviewProps {
  note: Note;
}

export function Preview({ note }: PreviewProps) {
  const html = useMemo(() => renderMarkdown(note.content), [note.content]);

  return (
    <section className="preview-pane" aria-label="Markdown 实时预览">
      <div className="pane-caption">
        <span>PREVIEW</span>
        <span className="live-preview"><i /> 实时预览</span>
      </div>
      <div className="preview-scroll">
        <article className="markdown-preview">
          <h1 className="preview-note-title">{note.title || '未命名笔记'}</h1>
          {note.content.trim() ? (
            <div dangerouslySetInnerHTML={{ __html: html }} />
          ) : (
            <div className="preview-empty">
              <span className="preview-empty-mark">MD</span>
              <p>你的文字会在这里呈现。</p>
              <small>在编辑器中输入 Markdown，预览将实时更新。</small>
            </div>
          )}
        </article>
      </div>
    </section>
  );
}
