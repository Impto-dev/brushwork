// Finished maps: from the Workshop or a file. The Rust side downloads them and takes them apart.
import { invoke } from "@tauri-apps/api/core";

export type From = { link: string } | { file: string } | "found";

export interface Tool {
  name: string;
  maker: string;
  about: string;
  /** In megabytes. */
  download: number;
  disk: number;
}

export interface Seen {
  item: { number: string; title: string; size: number; picture: string | null; here: boolean } | null;
  /** Free programs that have to be downloaded first. */
  needs: Tool[];
}

export interface Brought {
  file: string | null;
  /** More than one map to choose from. */
  maps: string[];
  guarded: boolean;
}

export interface Doing {
  step: "tool" | "download" | "blocks" | "files";
  percent: number | null;
}

export const lookAtMap = (from: From, files: boolean) => invoke<Seen>("look_at_map", { from, files });
export const bringMap = (from: From, files: boolean, which: string | null) => invoke<Brought>("bring_map", { from, files, which });
export const findMissing = (materials: string[], props: string[]) => invoke<{ name: string; has: number } | null>("find_missing", { materials, props });

/** A file that has to be taken apart before it can be changed. */
export const isFinished = (path: string) => /\.(bsp|gma|bin)$/i.test(path);

/** Whether this can be a link to a Workshop page. The Rust side looks closer. */
export const isLink = (text: string) => /^\s*(\d{4,20}|(https?:\/\/)?(www\.)?steamcommunity\.com\/(sharedfiles|workshop)\/filedetails\/?\?\S*\bid=\d{4,20}\S*)\s*$/i.test(text);

const STEPS: [Doing["step"], string][] = [
  ["tool", "Getting the free programs"],
  ["download", "Downloading the map"],
  ["blocks", "Turning it back into blocks you can edit"],
  ["files", "Adding its own textures and models"],
];

/** The steps for the list, without those that are not needed. */
export function stepsFor(seen: Seen | null, files: boolean): [Doing["step"], string][] {
  const skip = new Set<string>();
  if (!seen?.needs.length) skip.add("tool");
  if (!seen?.item || seen.item.here) skip.add("download");
  if (files) skip.add("blocks");
  return STEPS.filter(([id]) => !skip.has(id));
}

/** How far each step is. The second program is only fetched after the download, so its steps go back to the first. */
export const reached = (steps: [Doing["step"], string][], now: Doing["step"], furthest: number) => Math.max(furthest, steps.findIndex(([id]) => id === now));

export const things = (n: number) => (n === 1 ? "1 thing is" : `${n} things are`);
