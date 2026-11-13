import DOMPurify from 'dompurify';
import { marked } from 'marked';

marked.setOptions({
  gfm: true,
  breaks: true,
});

DOMPurify.addHook('afterSanitizeAttributes', (node) => {
  if (node.tagName === 'A') {
    node.setAttribute('target', '_blank');
    node.setAttribute('rel', 'noopener noreferrer nofollow');
  }
});

export function renderMarkdown(content: string): string {
  const html = marked.parse(content, { async: false });
  return DOMPurify.sanitize(html, {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ['style', 'form'],
  });
}

export function plainTextExcerpt(content: string, maxLength = 88): string {
  const text = content
    .replace(/```[\s\S]*?```/g, ' 代码片段 ')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, ' 图片 ')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/^[#>\-*+\s\d.]+/gm, '')
    .replace(/[*_~`|]/g, '')
    .replace(/\s+/g, ' ')
    .trim();
  if (!text) return '暂无内容，开始书写吧…';
  return text.length > maxLength ? `${text.slice(0, maxLength)}…` : text;
}
