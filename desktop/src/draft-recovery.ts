import { shallowReactive } from "vue";
import { updateDraft, type Note } from "./notebook";

// Keep canonical Save available if a worker or IPC reply is lost. A timed-out
// mutation is never retried with a refreshed token or treated as discarded.
async function acknowledge(request: Promise<string>) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    const token = await Promise.race([request, new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject(new Error("Draft acknowledgement timed out")), 2_000);
    })]);
    if (typeof token !== "string") throw new Error("Missing draft acknowledgement");
    return token;
  } finally {
    clearTimeout(timer);
  }
}

async function mutateDraft(note: Note, revision: string, token: string, source: string | null,
  isCurrent: () => boolean) {
  const dispatch = () => {
    if (!isCurrent()) throw new Error("Draft ownership ended");
    return acknowledge(updateDraft(note, revision, token, source));
  };
  for (const delay of [25, 75, 150]) {
    try {
      return await dispatch();
    } catch (error) {
      // Native Busy means the store lock was refused before any mutation.
      if (error !== "draft_busy" || !isCurrent()) throw error;
      await new Promise<void>(resolve => setTimeout(resolve, delay));
    }
  }
  return dispatch();
}

export function draftCheckpoint(note: Note) {
  const recovery = note.recovery?.status === "ready" ? note.recovery : undefined;
  const original = recovery?.draft?.original ?? note.content;
  const state = shallowReactive({
    acknowledged: recovery?.draft?.source,
    pending: false,
    failure: undefined as "busy" | "unconfirmed" | undefined,
    writeRevision: recovery?.revision,
    closeRevision: recovery?.draft ? recovery.revision : undefined,
  });
  let token = recovery?.token;
  let wanted: string | undefined;
  let worker: Promise<void> | undefined;
  let attempted = false;
  let retired = false;
  const isCurrent = () => !retired;

  async function flush(revision: string) {
    try {
      if (retired || token === undefined) return;
      while (wanted !== undefined && wanted !== state.acknowledged) {
        attempted = true;
        const source = wanted;
        const acknowledged = await mutateDraft(note, revision, token, source, isCurrent);
        // Native may finish a dispatched write after its renderer owner is gone.
        if (retired) return;
        token = acknowledged;
        state.acknowledged = source;
        state.closeRevision = revision;
      }
    } catch (error) {
      if (!retired) state.failure = error === "draft_busy" ? "busy" : "unconfirmed";
    } finally {
      worker = undefined;
      state.pending = false;
    }
  }

  return {
    state,
    retire() {
      if (retired) return;
      retired = true;
      wanted = undefined;
      state.writeRevision = undefined;
      state.closeRevision = undefined;
    },
    get touched() { return attempted || wanted !== undefined || state.acknowledged !== undefined; },
    canRetry(source: string | null, revision: string) {
      return !retired && !state.pending && state.failure === "busy" && state.writeRevision === revision
        && token !== undefined && source !== null && source === wanted;
    },
    checkpoint(source: string | null) {
      const revision = state.writeRevision;
      if (retired || revision === undefined || state.failure === "unconfirmed" || source === null) return;
      state.failure = undefined;
      wanted = source;
      if (worker || wanted === state.acknowledged) return;
      state.pending = true;
      // Coalesce edits in the same turn (including late IME input).
      worker = Promise.resolve().then(() => flush(revision));
    },
    async settle() { await worker; },
    closeCheckpoint(source: string | null) {
      const revision = state.closeRevision;
      if (retired || source === null || state.pending || state.failure || source !== state.acknowledged
        || revision === undefined || token === undefined) return;
      return { session: note.session, path: note.path, revision, token, source };
    },
    revalidate(latest?: Note) {
      if (retired) return;
      state.writeRevision = undefined;
      state.closeRevision = undefined;
      const verified = latest?.recovery;
      if (state.failure === "unconfirmed" || latest?.session !== note.session
        || latest.path !== note.path || verified?.status !== "ready" || token === undefined) return;
      const saved = verified.draft;
      if (verified.token !== token || saved?.source !== state.acknowledged || (saved && saved.original !== original)) {
        state.failure = "unconfirmed";
        return;
      }
      // Native Busy is returned before any mutation.
      if (state.failure === "busy") state.failure = undefined;
      // An exact persisted copy can authorize close even when its base changed.
      // Only native same-base verification can renew authorization to write.
      if (saved) state.closeRevision = verified.revision;
      if (latest.sameBase && latest.content === original && (!saved || saved.matchesBase)) {
        state.writeRevision = verified.revision;
      }
    },
    async remove(latest: Note) {
      await worker;
      if (retired) throw new Error("Draft ownership ended");
      if (!attempted && state.acknowledged === undefined) return latest;
      if (latest.recovery?.status !== "ready" || token === undefined) throw new Error("Draft identity unavailable");
      const revision = latest.recovery.revision;
      try {
        const absent = await mutateDraft(latest, revision, token, null, isCurrent);
        if (retired) throw new Error("Draft ownership ended");
        return { ...latest, recovery: { ...latest.recovery, revision, token: absent, draft: null } };
      } catch (error) {
        if (!retired && error !== "draft_busy") state.failure = "unconfirmed";
        throw error;
      }
    },
  };
}

export async function discardOfferedDraft(note: Note, isCurrent: () => boolean): Promise<Note> {
  const recovery = note.recovery;
  if (recovery?.status !== "ready" || !recovery.draft) return note;
  const token = await mutateDraft(note, recovery.revision, recovery.token, null, isCurrent);
  return { ...note, recovery: { ...recovery, token, draft: null } };
}
