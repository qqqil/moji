export interface Note {
  id: string;
  title: string;
  content: string;
  pinned: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface NoteInput {
  title?: string;
  content?: string;
  pinned?: boolean;
}

export interface NotesResponse {
  notes: Note[];
  total: number;
}

export interface NoteResponse {
  note: Note;
}

export interface ApiErrorBody {
  error: {
    code: string;
    message: string;
  };
}
