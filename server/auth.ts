import { timingSafeEqual } from 'node:crypto';
import type { NextFunction, Request, Response } from 'express';

export function requireApiToken(req: Request, res: Response, next: NextFunction) {
  const configuredToken = process.env.NOTES_API_TOKEN?.trim();
  if (!configuredToken) {
    next();
    return;
  }

  const authorization = req.header('authorization');
  const suppliedToken = authorization?.startsWith('Bearer ')
    ? authorization.slice(7)
    : '';
  const expected = Buffer.from(configuredToken);
  const supplied = Buffer.from(suppliedToken);
  const valid = expected.length === supplied.length && timingSafeEqual(expected, supplied);

  if (!valid) {
    res.setHeader('WWW-Authenticate', 'Bearer realm="moji-notes"');
    res.status(401).json({
      error: {
        code: 'UNAUTHORIZED',
        message: '请在 Authorization 请求头中提供有效的 Bearer Token。',
      },
    });
    return;
  }

  next();
}
