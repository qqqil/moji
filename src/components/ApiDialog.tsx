import { useEffect, useState } from 'react';
import {
  Check,
  Clipboard,
  ExternalLink,
  KeyRound,
  LoaderCircle,
  TerminalSquare,
  X,
} from 'lucide-react';
import { setApiToken } from '../lib/api';

interface ApiDialogProps {
  requiresAuth: boolean;
  onClose: () => void;
  onTokenSubmit: (token: string) => Promise<boolean>;
}

export function ApiDialog({ requiresAuth, onClose, onTokenSubmit }: ApiDialogProps) {
  const [token, setToken] = useState(() => localStorage.getItem('moji-api-token') || '');
  const [copied, setCopied] = useState('');
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [message, setMessage] = useState('');
  const endpoint = `${window.location.origin}/api`;
  const curlExample = `curl -X POST ${endpoint}/notes \\
  -H "Authorization: Bearer $NOTES_API_TOKEN" \\
  -H "Content-Type: application/json" \\
  -d '{"title":"Agent 的笔记","content":"由 Agent 通过 REST API 创建。"}'`;

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !isSubmitting) onClose();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isSubmitting, onClose]);

  const copy = async (value: string, key: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(key);
      setTimeout(() => setCopied(''), 1600);
    } catch {
      setMessage('浏览器未允许复制，请手动选择文本。');
    }
  };

  const submitToken = async () => {
    setIsSubmitting(true);
    setMessage('');
    setApiToken(token);
    const valid = await onTokenSubmit(token);
    setIsSubmitting(false);
    if (valid) {
      onClose();
    } else {
      setMessage('无法验证访问令牌，请检查 Token 或服务连接。');
    }
  };

  return (
    <div className="modal-backdrop" onMouseDown={(event) => {
      if (event.target === event.currentTarget && !isSubmitting) onClose();
    }}>
      <section className="modal api-dialog" role="dialog" aria-modal="true" aria-labelledby="api-dialog-title">
        <div className="modal-header">
          <div className="modal-title-icon"><TerminalSquare size={22} /></div>
          <div>
            <span className="eyebrow">CONNECT YOUR AGENT</span>
            <h2 id="api-dialog-title">让 Agent 读写你的笔记</h2>
          </div>
          <button className="icon-button modal-close" type="button" onClick={onClose} aria-label="关闭 API 帮助" disabled={isSubmitting}>
            <X size={19} />
          </button>
        </div>

        <div className="api-dialog-body">
          {requiresAuth && <div className="auth-notice"><KeyRound size={16} /> 服务端已启用鉴权，请输入 API Token 后继续。</div>}
          <p className="modal-intro">通过标准 REST API 创建、搜索、更新和删除 Markdown 笔记。网页与 Agent 共享同一数据库。</p>

          <div className="api-section">
            <label>API 基础地址</label>
            <div className="copy-field">
              <code>{endpoint}</code>
              <button type="button" onClick={() => void copy(endpoint, 'endpoint')} aria-label="复制 API 基础地址">
                {copied === 'endpoint' ? <Check size={16} /> : <Clipboard size={16} />}
              </button>
            </div>
          </div>

          <div className="api-section">
            <div className="api-section-heading">
              <label>快速创建一篇笔记</label>
              <button type="button" className="text-copy-button" onClick={() => void copy(curlExample, 'curl')}>
                {copied === 'curl' ? <Check size={14} /> : <Clipboard size={14} />}
                {copied === 'curl' ? '已复制' : '复制'}
              </button>
            </div>
            <pre className="code-example"><code>{curlExample}</code></pre>
          </div>

          <div className="endpoint-list" aria-label="可用接口">
            <div><span className="method get">GET</span><code>/notes?query=关键词</code><span>列表 / 搜索</span></div>
            <div><span className="method post">POST</span><code>/notes</code><span>新建</span></div>
            <div><span className="method get">GET</span><code>/notes/:id</code><span>读取</span></div>
            <div><span className="method patch">PATCH</span><code>/notes/:id</code><span>更新</span></div>
            <div><span className="method delete">DELETE</span><code>/notes/:id</code><span>删除</span></div>
          </div>

          <div className="token-section">
            <div>
              <label htmlFor="api-token">访问令牌</label>
              <p>对应服务端的 <code>NOTES_API_TOKEN</code>，留空可清除。</p>
            </div>
            <div className="token-input-row">
              <input
                id="api-token"
                type="password"
                value={token}
                onChange={(event) => setToken(event.target.value)}
                placeholder="输入 API Token"
                autoComplete="off"
                onKeyDown={(event) => {
                  if (event.key === 'Enter') void submitToken();
                }}
              />
              <button type="button" className="primary-button" onClick={() => void submitToken()} disabled={isSubmitting}>
                {isSubmitting ? <LoaderCircle className="spin" size={16} /> : <KeyRound size={16} />}
                保存并验证
              </button>
            </div>
          </div>
          {message && <p className="dialog-message" role="alert">{message}</p>}
        </div>

        <div className="modal-footer">
          <span>完整的机器可读接口描述</span>
          <a href={`${endpoint}/openapi.json`} target="_blank" rel="noreferrer">
            查看 OpenAPI <ExternalLink size={14} />
          </a>
        </div>
      </section>
    </div>
  );
}
