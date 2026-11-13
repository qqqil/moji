import { useCallback, useEffect, useRef, useState } from 'react';
import type { Note, NoteInput } from '../../shared/types';
import { ApiClientError, notesApi } from '../lib/api';

export type SaveState = 'saved' | 'unsaved' | 'saving' | 'error';

function sortNotes(notes: Note[]) {
  return [...notes].sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
    return b.updatedAt.localeCompare(a.updatedAt);
  });
}

export function useNotes() {
  const [notes, setNotes] = useState<Note[]>([]);
  const [currentNote, setCurrentNote] = useState<Note | null>(null);
  const [query, setQuery] = useState('');
  const [isLoading, setIsLoading] = useState(true);
  const [isNoteLoading, setIsNoteLoading] = useState(false);
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [saveState, setSaveState] = useState<SaveState>('saved');
  const [error, setError] = useState('');
  const [needsAuth, setNeedsAuth] = useState(false);

  const currentNoteRef = useRef<Note | null>(null);
  const queryRef = useRef('');
  const dirtyRevisionRef = useRef(0);
  const savedRevisionRef = useRef(0);
  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const savePromiseRef = useRef<Promise<boolean> | null>(null);
  const selectionRequestRef = useRef(0);

  const commitCurrentNote = useCallback((note: Note | null) => {
    currentNoteRef.current = note;
    setCurrentNote(note);
  }, []);

  const handleError = useCallback((reason: unknown) => {
    const message = reason instanceof Error ? reason.message : '操作失败，请稍后重试。';
    setError(message);
    if (reason instanceof ApiClientError && reason.status === 401) {
      setNeedsAuth(true);
    }
  }, []);

  const resetRevisions = useCallback(() => {
    dirtyRevisionRef.current = 0;
    savedRevisionRef.current = 0;
    setSaveState('saved');
  }, []);

  const updateListNote = useCallback((note: Note) => {
    setNotes((previous) => sortNotes(
      previous.map((item) => item.id === note.id ? note : item),
    ));
  }, []);

  const persistCurrentNote = useCallback(async (): Promise<boolean> => {
    if (savePromiseRef.current) return savePromiseRef.current;
    const note = currentNoteRef.current;
    const revision = dirtyRevisionRef.current;
    if (!note || savedRevisionRef.current === revision) return true;

    if (saveTimerRef.current) {
      clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    setSaveState('saving');
    const snapshot = { ...note };

    const promise = (async () => {
      try {
        const response = await notesApi.update(snapshot.id, {
          title: snapshot.title,
          content: snapshot.content,
          pinned: snapshot.pinned,
        });
        savedRevisionRef.current = revision;
        const stillCurrent = currentNoteRef.current?.id === snapshot.id;
        const hasNewerChanges = dirtyRevisionRef.current !== revision;

        if (stillCurrent && !hasNewerChanges) {
          commitCurrentNote(response.note);
          updateListNote(response.note);
          setSaveState('saved');
        } else {
          if (stillCurrent) setSaveState('unsaved');
          setNotes((previous) => previous.map((item) => (
            item.id === snapshot.id
              ? { ...item, updatedAt: response.note.updatedAt }
              : item
          )));
        }
        setError('');
        if (hasNewerChanges) {
          saveTimerRef.current = setTimeout(() => void persistCurrentNote(), 300);
        }
        return true;
      } catch (reason) {
        setSaveState('error');
        handleError(reason);
        return false;
      }
    })();

    savePromiseRef.current = promise;
    try {
      return await promise;
    } finally {
      savePromiseRef.current = null;
    }
  }, [commitCurrentNote, handleError, updateListNote]);

  const flushCurrentNote = useCallback(async () => {
    if (saveTimerRef.current) {
      clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    while (savedRevisionRef.current !== dirtyRevisionRef.current) {
      const saved = await persistCurrentNote();
      if (!saved) return false;
    }
    return true;
  }, [persistCurrentNote]);

  const loadList = useCallback(async (search: string) => {
    try {
      const response = await notesApi.list(search);
      const localCurrent = currentNoteRef.current;
      const hasUnsavedChanges = savedRevisionRef.current !== dirtyRevisionRef.current;
      const loadedNotes = response.notes.map((note) => (
        hasUnsavedChanges && note.id === localCurrent?.id ? localCurrent : note
      ));
      setNotes(sortNotes(loadedNotes));
      if (!localCurrent && !search && response.notes[0]) {
        commitCurrentNote(response.notes[0]);
        resetRevisions();
      }
      setNeedsAuth(false);
      setError('');
      return response.notes;
    } catch (reason) {
      handleError(reason);
      return null;
    }
  }, [commitCurrentNote, handleError, resetRevisions]);

  useEffect(() => {
    let active = true;
    const timer = setTimeout(() => {
      if (active) void loadList(query).finally(() => setIsLoading(false));
    }, query ? 220 : 0);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [loadList, query]);

  const selectNote = useCallback(async (id: string) => {
    if (currentNoteRef.current?.id === id) return;
    const requestId = ++selectionRequestRef.current;
    if (!(await flushCurrentNote())) return;
    setIsNoteLoading(true);
    try {
      const response = await notesApi.get(id);
      if (requestId !== selectionRequestRef.current) return;
      commitCurrentNote(response.note);
      updateListNote(response.note);
      resetRevisions();
      setError('');
    } catch (reason) {
      handleError(reason);
    } finally {
      if (requestId === selectionRequestRef.current) setIsNoteLoading(false);
    }
  }, [commitCurrentNote, flushCurrentNote, handleError, resetRevisions, updateListNote]);

  const updateCurrentNote = useCallback((input: NoteInput) => {
    const note = currentNoteRef.current;
    if (!note) return;
    const updated = {
      ...note,
      ...input,
      updatedAt: new Date().toISOString(),
    };
    dirtyRevisionRef.current += 1;
    commitCurrentNote(updated);
    updateListNote(updated);
    setSaveState('unsaved');
    if (saveTimerRef.current) clearTimeout(saveTimerRef.current);
    saveTimerRef.current = setTimeout(() => void persistCurrentNote(), 700);
  }, [commitCurrentNote, persistCurrentNote, updateListNote]);

  const createNote = useCallback(async (input: NoteInput = {}) => {
    if (!(await flushCurrentNote())) return null;
    try {
      const response = await notesApi.create(input);
      setNotes((previous) => sortNotes([response.note, ...previous]));
      commitCurrentNote(response.note);
      resetRevisions();
      setError('');
      return response.note;
    } catch (reason) {
      handleError(reason);
      return null;
    }
  }, [commitCurrentNote, flushCurrentNote, handleError, resetRevisions]);

  const deleteNote = useCallback(async (id: string) => {
    try {
      await notesApi.remove(id);
      const remaining = sortNotes(notes.filter((note) => note.id !== id));
      setNotes(remaining);
      if (currentNoteRef.current?.id === id) {
        if (saveTimerRef.current) clearTimeout(saveTimerRef.current);
        commitCurrentNote(remaining[0] || null);
        resetRevisions();
      }
      setError('');
      return true;
    } catch (reason) {
      handleError(reason);
      return false;
    }
  }, [commitCurrentNote, handleError, notes, resetRevisions]);

  const refresh = useCallback(async () => {
    if (isRefreshing) return;
    setIsRefreshing(true);
    try {
      if (!(await flushCurrentNote())) return;
      const id = currentNoteRef.current?.id;
      const [loadedNotes, currentResponse] = await Promise.all([
        notesApi.list(queryRef.current),
        id ? notesApi.get(id).catch((reason: unknown) => {
          if (reason instanceof ApiClientError && reason.status === 404) return null;
          throw reason;
        }) : Promise.resolve(null),
      ]);
      setNotes(sortNotes(loadedNotes.notes));
      if (id) {
        commitCurrentNote(currentResponse?.note || loadedNotes.notes[0] || null);
      } else if (loadedNotes.notes[0]) {
        commitCurrentNote(loadedNotes.notes[0]);
      }
      resetRevisions();
      setNeedsAuth(false);
      setError('');
    } catch (reason) {
      handleError(reason);
    } finally {
      setIsRefreshing(false);
    }
  }, [commitCurrentNote, flushCurrentNote, handleError, isRefreshing, resetRevisions]);

  useEffect(() => {
    queryRef.current = query;
  }, [query]);

  useEffect(() => {
    const onFocus = () => void refresh();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [refresh]);

  return {
    notes,
    currentNote,
    query,
    setQuery,
    isLoading,
    isNoteLoading,
    isRefreshing,
    saveState,
    error,
    needsAuth,
    setError,
    selectNote,
    updateCurrentNote,
    createNote,
    deleteNote,
    saveNow: flushCurrentNote,
    refresh,
  };
}
