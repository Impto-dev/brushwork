// Parts of a texture, such as each window in a picture of a whole wall, and which one suits a face.
import type * as THREE from "three";
import { invoke } from "@tauri-apps/api/core";
import type { Command, FaceId } from "./commands";
import { loadPicture } from "./map";
import { mainAxis } from "./viewport/geometry";

export interface Part {
  name: string;
  /** Pixels from the top left. */
  start: [number, number];
  size: [number, number];
}

export interface Sheet {
  material: string;
  /** Pixels of the whole texture. */
  size: [number, number];
  parts: Part[];
  from: "user" | "game" | "brushwork" | null;
  /** Everything, without an unused black edge. */
  whole: Part;
  /** The picture, for the page. */
  image: string;
}

export type Fit = Extract<Command, { do: "fitTexture" }>;
type Found = Pick<Sheet, "from"> & { list: Part[] };

const sheets = new Map<string, Promise<Sheet | null>>();
const ready = new Map<string, Sheet | null>();

/** The picture of a material and its parts. Nothing when the game does not have it. */
export function loadSheet(material: string): Promise<Sheet | null> {
  const known = sheets.get(material);
  if (known) return known;
  const load = (async () => {
    const [picture, found] = await Promise.all([loadPicture(material, true), invoke<Found>("texture_parts", { name: material })]);
    if (!picture) return null;
    const c = document.createElement("canvas");
    [c.width, c.height] = [picture.width, picture.height];
    const data = picture.data;
    // Glass would show the page behind it.
    for (let i = 3; i < data.length; i += 4) data[i] = 255;
    c.getContext("2d")!.putImageData(new ImageData(data, picture.width, picture.height), 0, 0);
    const [left, top, right, bottom] = picture.shown ?? [0, 0, ...picture.size];
    const whole: Part = { name: "All of it", start: [left, top], size: [right - left, bottom - top] };
    return { material, size: picture.size, parts: found.list, from: found.from, whole, image: c.toDataURL("image/jpeg", 0.85) };
  })();
  sheets.set(material, load);
  void load.then(
    (s) => ready.set(material, s),
    () => sheets.delete(material),
  );
  return load;
}

/** The sheet if it is there already. Undefined means it is on its way, and `later` is called when it arrives. */
export function sheetNow(material: string, later: () => void): Sheet | null | undefined {
  if (ready.has(material)) return ready.get(material);
  if (!sheets.has(material)) void loadSheet(material).then(later, later);
  return undefined;
}

/** Keeps the user's marks. Nothing brings the ready-made ones back. */
export async function saveParts(sheet: Sheet, list: Part[] | null): Promise<Sheet> {
  const found = await invoke<Found>("save_texture_parts", { name: sheet.material, list });
  const next = { ...sheet, parts: found.list, from: found.from };
  ready.set(sheet.material, next);
  sheets.set(sheet.material, Promise.resolve(next));
  return next;
}

/** More of the game's files can be found now. */
export function forgetSheets() {
  for (const [name, sheet] of ready)
    if (!sheet) {
      ready.delete(name);
      sheets.delete(name);
    }
}

/** How wide and tall a side is, the way a texture that lies straight goes over it. */
export function shapeOf(corners: THREE.Vector3[], normal: THREE.Vector3): [number, number] {
  const main = mainAxis(normal);
  const [across, down] = main === 2 ? (["x", "y"] as const) : main === 1 ? (["x", "z"] as const) : (["y", "z"] as const);
  const wide = (n: "x" | "y" | "z") => corners.length && Math.max(...corners.map((c) => c[n])) - Math.min(...corners.map((c) => c[n]));
  return [wide(across), wide(down)];
}

/** Pixels to show. A strip that runs across the whole texture is repeated instead of stretched. */
export function pixels({ size }: Part, sheet: Pick<Sheet, "size">, [wide, tall]: [number, number]): [number, number] {
  const [w, h] = size;
  const across = w >= sheet.size[0] - 0.5;
  const down = h >= sheet.size[1] - 0.5;
  // The whole texture shows once.
  if (across === down || !wide || !tall) return [w, h];
  const more = (long: number, short: number) => Math.max(1, Math.round(long / short));
  return across ? [w * more(wide / tall, w / h), h] : [w, h * more(tall / wide, h / w)];
}

/** The parts and the whole, best shape first. */
export function choices(sheet: Sheet, shape: [number, number]): Part[] {
  const [wide, tall] = shape;
  if (!wide || !tall) return [...sheet.parts, sheet.whole];
  const off = (p: Part) => {
    const [w, h] = pixels(p, sheet, shape);
    return Math.abs(Math.log(((w / h) * tall) / wide));
  };
  const sorted = sheet.parts.map((p) => ({ p, off: off(p) })).sort((a, b) => a.off - b.off);
  return [...sorted.map((s) => s.p), sheet.whole];
}

export function fitTo(faces: FaceId[], part: Part, sheet: Pick<Sheet, "size">, shape: [number, number], mirror: boolean): Fit {
  const [w, h] = pixels(part, sheet, shape);
  const [x, y] = part.start;
  return { do: "fitTexture", faces, size: [mirror ? -w : w, h], start: [mirror ? x + w : x, y], straight: true };
}
