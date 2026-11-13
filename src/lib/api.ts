import type {
  ApiErrorBody,
  Note,
  NoteInput,
  NoteResponse,
  NotesResponse,
} from '../../shared/types';

const API_BASE = (import.meta.env.VITE_API_BASE_URL || '').replace(/\/$/, '');
let apiToken = localStorage.getItem('moji-api-token') || '';

export class ApiClientError extends Error {
  status: number;
  code: string;

  constructor(message: string, status: number, code = 'REQUEST_FAILED') {
    super(message);
    this.name = 'ApiClientError';
    this.status = status;
    this.code = code;
  }
}

export function setApiToken(token: string) {
  apiToken = token.trim();
  if (apiToken) {
    localStorage.setItem('moji-api-token', apiToken);
  } else {
    localStorage.removeItem('moji-api-token');
  }
}

async function request<T>(path: string, options: RequestInit = {}): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`${API_BASE}${path}`, {
      ...options,
      headers: {
        ...(options.body ? { 'Content-Type': 'application/json' } : {}),
        ...(apiToken ? { Authorization: `Bearer ${apiToken}` } : {}),
        ...options.headers,
      },
    });
  } catch {
    throw new ApiClientError('无法连接笔记服务，请确认服务端已启动。', 0, 'NETWORK_ERROR');
  }

  if (response.status === 204) return undefined as T;
  const body = await response.json().catch(() => null) as ApiErrorBody | T | null;
  if (!response.ok) {
    const errorBody = body as ApiErrorBody | null;
    throw new ApiClientError(
      errorBody?.error?.message || `请求失败（${response.status}）`,
      response.status,
      errorBody?.error?.code,
    );
  }
  return body as T;
}

export const notesApi = {
  async list(query = '') {
    const params = query ? `?query=${encodeURIComponent(query)}` : '';
    return request<NotesResponse>(`/api/notes${params}`);
  },

  async get(id: string) {
    return request<NoteResponse>(`/api/notes/${encodeURIComponent(id)}`);
  },

  async create(input: NoteInput) {
    return request<NoteResponse>('/api/notes', {
      method: 'POST',
      body: JSON.stringify(input),
    });
  },

  async update(id: string, input: NoteInput) {
    return request<NoteResponse>(`/api/notes/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(input),
    });
  },

  async remove(id: string) {
    return request<void>(`/api/notes/${encodeURIComponent(id)}`, { method: 'DELETE' });
  },
};

export function toNote(input: NoteResponse): Note {
  return input.note;
}
