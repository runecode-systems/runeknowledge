import { invoke } from "@tauri-apps/api/core";
import { decode } from "./sketch-svg";
import type { Stroke } from "./sketch-ink";
import type { SketchTarget } from "./sketch-reference";

let pending: Promise<void> | undefined;

export function readInk({ session, path, revision }: SketchTarget, asset: string, current: () => boolean):
  Promise<readonly Stroke[] | undefined> {
  // Native reads share the notebook operation guard, so an inline display
  // must not start a burst of simultaneous read commands.
  const run = async () => {
    if (!current()) return;
    const { svg } = await invoke<{ svg: string }>("read_sketch", { session, path, revision, asset });
    if (current()) return decode(svg);
  };
  const result = pending ? pending.then(run) : run();
  const settled = result.then(() => {}, () => {});
  pending = settled;
  void settled.then(() => { if (pending === settled) pending = undefined; });
  return result;
}
