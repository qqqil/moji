import 'dotenv/config';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import express from 'express';
import type { NextFunction, Request, Response } from 'express';
import { requireApiToken } from './auth.js';
import { closeDatabase, seedWelcomeNote } from './db.js';
import { openApiDocument } from './openapi.js';
import { notesRouter } from './routes/notes.js';

const app = express();
const port = Number(process.env.PORT || 3001);
const host = process.env.HOST || '0.0.0.0';

app.disable('x-powered-by');
app.use(express.json({ limit: '2mb' }));

app.get('/api/health', (_req, res) => {
  res.json({ status: 'ok', service: 'moji-notes', time: new Date().toISOString() });
});
app.get('/api/openapi.json', (_req, res) => {
  res.json(openApiDocument);
});
app.use('/api/notes', requireApiToken, notesRouter);
app.use('/api', (_req, res) => {
  res.status(404).json({
    error: { code: 'API_NOT_FOUND', message: '接口不存在，请查看 /api/openapi.json。' },
  });
});

if (process.env.NODE_ENV === 'production') {
  const staticPath = resolve('dist');
  if (!existsSync(staticPath)) {
    throw new Error('未找到前端构建产物，请先运行 npm run build。');
  }
  app.use(express.static(staticPath));
  app.get(/.*/, (_req, res) => {
    res.sendFile(resolve(staticPath, 'index.html'));
  });
}

app.use((error: Error & { type?: string }, _req: Request, res: Response, _next: NextFunction) => {
  if (error.type === 'entity.too.large') {
    res.status(413).json({
      error: { code: 'PAYLOAD_TOO_LARGE', message: '请求体不能超过 2 MB。' },
    });
    return;
  }
  if (error instanceof SyntaxError) {
    res.status(400).json({
      error: { code: 'INVALID_JSON', message: '请求体不是有效的 JSON。' },
    });
    return;
  }
  console.error(error);
  res.status(500).json({
    error: { code: 'INTERNAL_ERROR', message: '服务端发生错误，请稍后重试。' },
  });
});

seedWelcomeNote();
const server = app.listen(port, host, () => {
  console.log(`墨记 API 已启动：http://${host}:${port}`);
  console.log(`OpenAPI：http://localhost:${port}/api/openapi.json`);
  if (!process.env.NOTES_API_TOKEN) {
    console.log('当前未启用 API Token，请勿将开发服务直接暴露到公网。');
  }
});

function shutdown() {
  server.close(() => {
    closeDatabase();
    process.exit(0);
  });
}

process.on('SIGINT', shutdown);
process.on('SIGTERM', shutdown);
