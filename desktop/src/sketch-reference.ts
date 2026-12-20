import type { EditorSelection } from "./markdown-edit";

export interface SketchTarget {
  session: string;
  path: string;
  revision: string;
}

export type SketchNotice = { path: string } & ({ reference: string } | { message: string });

const assetName = "rkn-sketch-[0-9a-f]{32}\\.svg";
const assetPattern = new RegExp(`^${assetName}$`, "u");

export function isSketchAsset(value: unknown): value is string {
  return typeof value === "string" && value.length === 47 && assetPattern.test(value);
}

export function sketchReference(asset: string) {
  return `![Sketch](${asset})`;
}

export function sketchAt(text: string, { start, end }: EditorSelection) {
  // Match the exact canonical link accepted by the Rust read command.
  const pattern = new RegExp(`!\\[Sketch\\]\\((${assetName})\\)`, "gu");
  for (const match of text.matchAll(pattern)) {
    const from = match.index;
    if (from > start) break;
    const to = from + match[0].length;
    if (start === end ? start < from || start >= to : start !== from || end !== to) continue;
    let prefix = from;
    while (prefix > 0 && text[prefix - 1] === "\\") prefix--;
    if ((from - prefix) % 2 === 0) return { from, to, asset: match[1]! };
  }
}
