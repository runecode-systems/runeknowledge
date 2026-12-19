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

export function draftCheckpoint(initialNote: Note) {
  let note = initialNote;
  let recovery = note.recovery?.status === "ready" ? note.recovery : undefined;
  const state = shallowReactive({
    acknowledged: recovery?.draft?.source,
    pending: false,
    failed: note.recovery?.status === "unavailable",
  });
  let token = recovery?.token;
  let wanted: string | undefined;
  let worker: Promise<void> | undefined;
  let attempted = false;

  async function flush() {
    try {
      if (!recovery || token === undefined) return;
      while (wanted !== undefined && wanted !== state.acknowledged && !state.failed) {
        attempted = true;
        const source = wanted;
        token = await acknowledge(updateDraft(note, recovery.revision, token, source));
        state.acknowledged = source;
      }
    } catch {
      state.failed = true;
    } finally {
      worker = undefined;
      state.pending = false;
    }
  }

  return {
    state,
    get touched() { return attempted || wanted !== undefined || state.acknowledged !== undefined; },
    checkpoint(source: string | null) {
      if (!recovery || state.failed || source === null) return;
      wanted = source;
      if (worker || wanted === state.acknowledged) return;
      state.pending = true;
      // Coalesce edits in the same turn (including late IME input).
      worker = Promise.resolve().then(flush);
    },
    async settle() { await worker; },
    rebind(latest: Note) {
      if (latest.recovery?.status !== "ready") return;
      note = latest;
      recovery = latest.recovery;
    },
    async remove(latest: Note) {
      await worker;
      if (!attempted && state.acknowledged === undefined) return latest;
      if (latest.recovery?.status !== "ready" || token === undefined) throw new Error("Draft identity unavailable");
      const revision = latest.recovery.revision;
      const absent = await acknowledge(updateDraft(latest, revision, token, null));
      return { ...latest, recovery: { status: "ready" as const, revision, token: absent, draft: null } };
    },
  };
}

export async function discardOfferedDraft(note: Note): Promise<Note> {
  const recovery = note.recovery;
  if (recovery?.status !== "ready" || !recovery.draft) return note;
  const token = await acknowledge(updateDraft(note, recovery.revision, recovery.token, null));
  return { ...note, recovery: { ...recovery, token, draft: null } };
}
