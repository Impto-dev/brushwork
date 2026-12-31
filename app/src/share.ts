// What the window knows about putting a map on the Steam Workshop.
import { invoke } from "@tauri-apps/api/core";
import type { Problem } from "./Build";

export interface Group {
  id: string;
  /** `game` is another game, whose files may not be given away. */
  whose: "own" | "folder" | "workshop" | "server" | "game";
  name: string;
  number: string | null;
  what: string;
  files: string[];
  size: number;
  keys: number[];
}

export interface Missing {
  name: string;
  keys: number[];
}

/** A map that is on the Workshop already. */
export interface Known {
  number: string;
  title: string;
  tags: string[];
  with: string[];
  /** Groups that stayed out. */
  left: string[];
  /** Seconds since 1970. Nothing when its page is there but still empty. */
  when: number | null;
  files: Record<string, number>;
}

export interface Sharing {
  name: string;
  known: Known | null;
  uses: { groups: Group[]; missing: Missing[] };
  /** When it was built. Nothing when it has to be built again. */
  built: number | null;
  size: number;
}

export interface Sent {
  number: string | null;
  error: string | null;
  /** The person has to accept Steam's rules first. */
  agree: boolean;
}

export interface Packed {
  file: string;
  size: number;
  refused: string[];
}

export interface Ask {
  title: string;
  tags: string[];
  with: string[];
}

export const TAGS = ["Fun", "Roleplay", "Scenic", "Movie", "Realism", "Cartoon", "Water", "Comic", "Build"];
export const MOST_TAGS = 2;
/** What the Workshop takes as a picture, and what the game's menu shows. */
export const ICON = 512;
export const THUMB = 256;

export const shareState = () => invoke<Sharing>("share_state");
export const shareBuild = () => invoke<{ map: string | null; problems: Problem[] }>("share_build");
export const shareSave = (ask: Ask, thumb: string) => invoke<Packed | null>("share_save", { ask, thumb });
export const shareUpload = (ask: Ask, icon: string | null, thumb: string, number: string | null, news: string) => invoke<Sent>("share_upload", { ask, icon, thumb, number, news });
/** A page on Steam. Without a number: the rules people have to accept. */
export const sharePage = (number: string | null) => invoke<void>("share_open", { number });

/** What goes along until you choose. Other people's addons stay out: players can add those themselves. */
export const usual = (groups: Group[]) => groups.filter((g) => g.whose === "own" || g.whose === "folder").map((g) => g.id);

/** What you chose last time. Kinds of files that are new since then are as usual. */
export function chosen(groups: Group[], known: Known | null): string[] {
  const own = usual(groups);
  return groups.map((g) => g.id).filter((id) => known?.with.includes(id) || (own.includes(id) && !known?.left.includes(id)));
}

export function megabytes(bytes: number): string {
  const mb = bytes / 1024 / 1024;
  return mb >= 10 ? `${Math.round(mb)} MB` : mb >= 0.1 ? `${mb.toFixed(1)} MB` : `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/** gm_abandoned_house becomes Abandoned House. */
export function titleFor(name: string): string {
  const words = name.replace(/^(gm|rp|ttt|ph|sb|zs|mu|jb|bhop|surf|dr|deathrun)_/, "").split(/[_-]+/).filter(Boolean);
  return words.map((w) => w[0].toUpperCase() + w.slice(1)).join(" ");
}

/** The addons players have to get as well. */
export const alsoNeeded = (groups: Group[], along: string[]) => groups.filter((g) => g.whose === "workshop" && !along.includes(g.id));

/** Such as "2 new files, 1 changed". The map itself always changes, so it doesn't count. */
export function news(groups: Group[], along: string[], known: Known): string {
  const now = groups.filter((g) => along.includes(g.id) && g.whose !== "game").flatMap((g) => g.files.filter((f) => !f.endsWith(".sw.vtx")));
  const old = new Set(Object.keys(known.files).filter((f) => !f.startsWith("maps/")));
  const added = now.filter((f) => !old.has(f)).length;
  const gone = [...old].filter((f) => !now.includes(f)).length;
  const files = (n: number) => (n === 1 ? "file" : "files");
  if (added) return `${added} new ${files(added)}${gone ? `, ${gone} gone` : ""}`;
  return gone ? `${gone} ${files(gone)} gone` : "The same files";
}

/** Steam throws a text away when it holds other letters. */
export const plain = (text: string) => /^[\x20-\x7e\n]*$/.test(text);

/** Cuts the middle out of a picture and gives it back as Steam wants it. */
export async function square(file: File): Promise<{ icon: string; thumb: string }> {
  const picture = await createImageBitmap(file);
  const side = Math.min(picture.width, picture.height);
  const draw = (size: number, type: string) => {
    const c = document.createElement("canvas");
    c.width = c.height = size;
    const at = c.getContext("2d")!;
    at.fillRect(0, 0, size, size);
    at.imageSmoothingQuality = "high";
    at.drawImage(picture, (picture.width - side) / 2, (picture.height - side) / 2, side, side, 0, 0, size, size);
    return c.toDataURL(type, 0.92);
  };
  return { icon: draw(ICON, "image/jpeg"), thumb: draw(THUMB, "image/png") };
}
