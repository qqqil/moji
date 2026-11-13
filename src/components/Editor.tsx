import { useRef } from 'react';
import type { KeyboardEvent } from 'react';
import {
  Bold,
  Code,
  Heading2,
  Italic,
  Link,
  List,
  ListTodo,
  Quote,
  SquareCode,
  Strikethrough,
} from 'lucide-react';
import type { Note, NoteInput } from '../../shared/types';

interface EditorProps {
  note: Note;
  onChange: (input: NoteInput) => void;
  onSave: () => void;
}

type FormatAction = 'bold' | 'italic' | 'strike' | 'heading' | 'quote' | 'bullet' | 'task' | 'link' | 'code' | 'codeBlock' | 'indent';

const formatButtons = [
  { action: 'heading', label: '二级标题', icon: Heading2 },
  { action: 'bold', label: '粗体（Ctrl/⌘ B）', icon: Bold },
  { action: 'italic', label: '斜体（Ctrl/⌘ I）', icon: Italic },
  { action: 'strike', label: '删除线', icon: Strikethrough },
  { action: 'quote', label: '引用', icon: Quote },
  { action: 'bullet', label: '无序列表', icon: List },
  { action: 'task', label: '任务列表', icon: ListTodo },
  { action: 'link', label: '链接', icon: Link },
  { action: 'code', label: '行内代码', icon: Code },
  { action: 'codeBlock', label: '代码块', icon: SquareCode },
] as const;

const linePrefixes: Partial<Record<FormatAction, string>> = {
  heading: '## ',
  quote: '> ',
  bullet: '- ',
  task: '- [ ] ',
  indent: '  ',
};

export function Editor({ note, onChange, onSave }: EditorProps) {
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  const applyFormat = (action: FormatAction) => {
    const textarea = textareaRef.current;
    if (!textarea) return;
    const start = textarea.selectionStart;
    const end = textarea.selectionEnd;
    const content = note.content;
    let nextContent = '';
    let selectionStart = start;
    let selectionEnd = end;

    const linePrefix = linePrefixes[action];
    if (linePrefix !== undefined) {
      const blockStart = content.lastIndexOf('\n', Math.max(0, start - 1)) + 1;
      const nextLine = content.indexOf('\n', end);
      const blockEnd = nextLine === -1 ? content.length : nextLine;
      const block = content.slice(blockStart, blockEnd);
      const formatted = block.split('\n').map((line) => `${linePrefix}${line}`).join('\n');
      nextContent = content.slice(0, blockStart) + formatted + content.slice(blockEnd);
      selectionStart = blockStart;
      selectionEnd = blockStart + formatted.length;
    } else {
      const formats: Record<string, { before: string; after: string; placeholder: string }> = {
        bold: { before: '**', after: '**', placeholder: '粗体文字' },
        italic: { before: '*', after: '*', placeholder: '斜体文字' },
        strike: { before: '~~', after: '~~', placeholder: '删除文字' },
        link: { before: '[', after: '](https://example.com)', placeholder: '链接文字' },
        code: { before: '`', after: '`', placeholder: '代码' },
        codeBlock: { before: '```\n', after: '\n```', placeholder: '输入代码…' },
      };
      const format = formats[action];
      if (!format) return;
      const selected = content.slice(start, end) || format.placeholder;
      nextContent = content.slice(0, start) + format.before + selected + format.after + content.slice(end);
      selectionStart = start + format.before.length;
      selectionEnd = selectionStart + selected.length;
    }

    onChange({ content: nextContent });
    requestAnimationFrame(() => {
      textarea.focus();
      textarea.setSelectionRange(selectionStart, selectionEnd);
    });
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    const modifier = event.ctrlKey || event.metaKey;
    if (modifier && event.key.toLowerCase() === 'b') {
      event.preventDefault();
      applyFormat('bold');
    } else if (modifier && event.key.toLowerCase() === 'i') {
      event.preventDefault();
      applyFormat('italic');
    } else if (modifier && event.key.toLowerCase() === 's') {
      event.preventDefault();
      event.stopPropagation();
      onSave();
    } else if (event.key === 'Tab') {
      event.preventDefault();
      applyFormat('indent');
    }
  };

  return (
    <section className="editor-pane" aria-label="Markdown 编辑器">
      <div className="pane-caption">
        <span>MARKDOWN</span>
        <span>{note.content.split('\n').length} 行</span>
      </div>
      <div className="title-editor">
        <input
          value={note.title}
          onChange={(event) => onChange({ title: event.target.value })}
          placeholder="未命名笔记"
          maxLength={200}
          aria-label="笔记标题"
        />
      </div>
      <div className="format-toolbar" role="toolbar" aria-label="Markdown 格式化工具">
        {formatButtons.map(({ action, label, icon: Icon }, index) => (
          <span className={`format-button-wrap ${[4, 7].includes(index) ? 'with-divider' : ''}`} key={action}>
            <button type="button" onClick={() => applyFormat(action)} title={label} aria-label={label}>
              <Icon size={16} strokeWidth={1.8} />
            </button>
          </span>
        ))}
      </div>
      <textarea
        ref={textareaRef}
        className="markdown-input"
        value={note.content}
        onChange={(event) => onChange({ content: event.target.value })}
        onKeyDown={handleKeyDown}
        placeholder="从一个想法开始，用 Markdown 书写…"
        aria-label="笔记 Markdown 正文"
        spellCheck={false}
      />
      <div className="editor-footnote">
        <span className="markdown-dot" />
        支持 GitHub Flavored Markdown
      </div>
    </section>
  );
}
