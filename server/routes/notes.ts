import { Router } from 'express';
import type { Request, Response } from 'express';
import {
  createNote,
  deleteNote,
  getNote,
  listNotes,
  updateNote,
} from '../db.js';
import type { NoteInput } from '../../shared/types.js';

export const notesRouter = Router();

function sendError(res: Response, status: number, code: string, message: string) {
  res.status(status).json({ error: { code, message } });
}

function validateInput(body: unknown, partial: boolean): NoteInput | string {
  if (!body || typeof body !== 'object' || Array.isArray(body)) {
    return '请求体必须是 JSON 对象。';
  }

  const input = body as Record<string, unknown>;
  if (!partial && Object.keys(input).length === 0) return {};
  if (partial && !['title', 'content', 'pinned'].some((key) => key in input)) {
    return '至少提供 title、content 或 pinned 中的一个字段。';
  }
  if ('title' in input && typeof input.title !== 'string') {
    return 'title 必须是字符串。';
  }
  if (typeof input.title === 'string' && input.title.length > 200) {
    return 'title 不能超过 200 个字符。';
  }
  if ('content' in input && typeof input.content !== 'string') {
    return 'content 必须是字符串。';
  }
  if (typeof input.content === 'string' && input.content.length > 1_000_000) {
    return 'content 不能超过 1,000,000 个字符。';
  }
  if ('pinned' in input && typeof input.pinned !== 'boolean') {
    return 'pinned 必须是布尔值。';
  }

  return {
    ...(typeof input.title === 'string' ? { title: input.title } : {}),
    ...(typeof input.content === 'string' ? { content: input.content } : {}),
    ...(typeof input.pinned === 'boolean' ? { pinned: input.pinned } : {}),
  };
}

notesRouter.get('/', (req: Request, res: Response) => {
  const query = typeof req.query.query === 'string' ? req.query.query : '';
  if (query.length > 200) {
    sendError(res, 400, 'INVALID_QUERY', '搜索关键词不能超过 200 个字符。');
    return;
  }
  const notes = listNotes(query);
  res.json({ notes, total: notes.length });
});

notesRouter.post('/', (req: Request, res: Response) => {
  const input = validateInput(req.body, false);
  if (typeof input === 'string') {
    sendError(res, 400, 'INVALID_INPUT', input);
    return;
  }
  res.status(201).json({ note: createNote(input) });
});

notesRouter.get('/:id', (req: Request, res: Response) => {
  const id = Array.isArray(req.params.id) ? req.params.id[0] : req.params.id;
  const note = getNote(id);
  if (!note) {
    sendError(res, 404, 'NOTE_NOT_FOUND', '未找到这篇笔记。');
    return;
  }
  res.json({ note });
});

notesRouter.patch('/:id', (req: Request, res: Response) => {
  const input = validateInput(req.body, true);
  if (typeof input === 'string') {
    sendError(res, 400, 'INVALID_INPUT', input);
    return;
  }
  const id = Array.isArray(req.params.id) ? req.params.id[0] : req.params.id;
  const note = updateNote(id, input);
  if (!note) {
    sendError(res, 404, 'NOTE_NOT_FOUND', '未找到这篇笔记。');
    return;
  }
  res.json({ note });
});

notesRouter.delete('/:id', (req: Request, res: Response) => {
  const id = Array.isArray(req.params.id) ? req.params.id[0] : req.params.id;
  if (!deleteNote(id)) {
    sendError(res, 404, 'NOTE_NOT_FOUND', '未找到这篇笔记。');
    return;
  }
  res.status(204).end();
});
