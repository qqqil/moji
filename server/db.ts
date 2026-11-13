import 'dotenv/config';
import { randomUUID } from 'node:crypto';
import { mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import Database from 'better-sqlite3';
import type { Note, NoteInput } from '../shared/types.js';

interface NoteRow {
  id: string;
  title: string;
  content: string;
  pinned: number;
  created_at: string;
  updated_at: string;
}

const databasePath = resolve(process.env.DATABASE_PATH || './data/notes.db');
mkdirSync(dirname(databasePath), { recursive: true });

const database = new Database(databasePath);
database.pragma('journal_mode = WAL');
database.pragma('foreign_keys = ON');
database.exec(`
  CREATE TABLE IF NOT EXISTS notes (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    content TEXT NOT NULL DEFAULT '',
    pinned INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
  );
  CREATE INDEX IF NOT EXISTS idx_notes_order
    ON notes (pinned DESC, updated_at DESC);
`);

function toNote(row: NoteRow | undefined): Note | null {
  if (!row) return null;
  return {
    id: row.id,
    title: row.title,
    content: row.content,
    pinned: row.pinned === 1,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
  };
}

const welcomeContent = `欢迎来到 **墨记**，一个为专注书写而设计的 Markdown 笔记空间。

## 从下一行开始记录

左侧管理你的笔记，中间书写，右侧实时预览。所有修改都会自动保存到服务端。

- 支持 **粗体**、*斜体* 与 ~~删除线~~
- 支持 [链接](https://commonmark.org) 和图片
- 支持任务列表、表格与代码块

> 把复杂的想法写下来，它们就会变得清晰。

### 今日待办

- [x] 创建第一篇笔记
- [ ] 试试工具栏的 Markdown 格式
- [ ] 通过 REST API 让 Agent 写一篇笔记

| 快捷键 | 功能 |
| --- | --- |
| Ctrl / ⌘ + B | 粗体 |
| Ctrl / ⌘ + I | 斜体 |
| Ctrl / ⌘ + S | 立即保存 |

\`\`\`js
const idea = "记录，让思考发生";
console.log(idea);
\`\`\`

---

点击左下角的 **Agent API**，即可查看自动化接口。`;

export function seedWelcomeNote() {
  const row = database.prepare('SELECT COUNT(*) AS count FROM notes').get() as { count: number };
  if (row.count > 0) return;

  const now = new Date().toISOString();
  database.prepare(`
    INSERT INTO notes (id, title, content, pinned, created_at, updated_at)
    VALUES (?, ?, ?, 1, ?, ?)
  `).run(randomUUID(), '欢迎使用墨记', welcomeContent, now, now);
}

export function listNotes(query = ''): Note[] {
  const search = `%${query.trim()}%`;
  const rows = database.prepare(`
    SELECT * FROM notes
    WHERE title LIKE ? OR content LIKE ?
    ORDER BY pinned DESC, updated_at DESC
  `).all(search, search) as NoteRow[];
  return rows.map((row) => toNote(row)!);
}

export function getNote(id: string): Note | null {
  const row = database.prepare('SELECT * FROM notes WHERE id = ?').get(id) as NoteRow | undefined;
  return toNote(row);
}

export function createNote(input: NoteInput): Note {
  const now = new Date().toISOString();
  const id = randomUUID();
  database.prepare(`
    INSERT INTO notes (id, title, content, pinned, created_at, updated_at)
    VALUES (?, ?, ?, ?, ?, ?)
  `).run(
    id,
    input.title?.trim() || '未命名笔记',
    input.content || '',
    input.pinned ? 1 : 0,
    now,
    now,
  );
  return getNote(id)!;
}

export function updateNote(id: string, input: NoteInput): Note | null {
  if (!getNote(id)) return null;

  const title = input.title === undefined ? null : input.title.trim() || '未命名笔记';
  const content = input.content === undefined ? null : input.content;
  const pinned = input.pinned === undefined ? null : input.pinned ? 1 : 0;
  database.prepare(`
    UPDATE notes
    SET title = COALESCE(?, title),
        content = COALESCE(?, content),
        pinned = COALESCE(?, pinned),
        updated_at = ?
    WHERE id = ?
  `).run(title, content, pinned, new Date().toISOString(), id);
  return getNote(id);
}

export function deleteNote(id: string): boolean {
  return database.prepare('DELETE FROM notes WHERE id = ?').run(id).changes > 0;
}

export function closeDatabase() {
  database.close();
}
