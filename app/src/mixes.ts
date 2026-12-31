// Props to paint with, kept for next time.
import { BRUSH, SIZES, type Box, type Brush, type Painted } from "./viewport/props";

const isBox = (b: unknown): b is Box => !!b && [(b as Box).low, (b as Box).high].every((p) => Array.isArray(p) && p.length === 3 && p.every((n) => Number.isFinite(n)));

function readMix(list: unknown): Painted[] {
  if (!Array.isArray(list)) return [];
  return (list as Partial<Painted>[]).flatMap((m) =>
    typeof m?.model === "string" && typeof m.class === "string" && isBox(m.box) ? [{ model: m.model, class: m.class, box: m.box, share: Number.isFinite(m.share) ? Math.min(100, Math.max(0, m.share!)) : 50 }] : [],
  );
}

const parse = (saved: string | null): unknown => {
  try {
    return JSON.parse(saved ?? "null");
  } catch {
    return null;
  }
};

export function readBrush(saved: string | null): Brush {
  const b = parse(saved) as Partial<Brush> | null;
  const number = (n: unknown, or: number, low: number, high: number) => (typeof n === "number" && Number.isFinite(n) ? Math.min(high, Math.max(low, n)) : or);
  const tick = (t: unknown, or: boolean) => (typeof t === "boolean" ? t : or);
  return {
    mix: readMix(b?.mix),
    size: number(b?.size, BRUSH.size, ...SIZES),
    gap: number(b?.gap, BRUSH.gap, 0, 256),
    turn: tick(b?.turn, BRUSH.turn),
    lean: tick(b?.lean, BRUSH.lean),
    same: tick(b?.same, BRUSH.same),
  };
}

/** Mixes by name. */
export type Mixes = Record<string, Painted[]>;

export function readMixes(saved: string | null): Mixes {
  const all = parse(saved);
  if (!all || typeof all !== "object" || Array.isArray(all)) return {};
  return Object.fromEntries(Object.entries(all).flatMap(([name, list]) => (readMix(list).length ? [[name, readMix(list)]] : [])));
}

/** Shares as whole percentages of the total. */
export function percents(mix: Painted[]): number[] {
  const total = mix.reduce((n, m) => n + m.share, 0);
  return mix.map((m) => (total > 0 ? Math.round((m.share / total) * 100) : 0));
}

const PIECE = /_(gib|chunk|break)/;

/** The next prop in the same folder, for scrolling through them. */
export function nextProp(models: string[], path: string, by: number): string | null {
  const name = path.replace(/^models\//, "").replace(/\.mdl$/, "");
  const folder = name.slice(0, name.lastIndexOf("/") + 1);
  // Pieces of a broken prop are left out, unless that is what you have.
  const near = models.filter((m) => m.startsWith(folder) && !m.slice(folder.length).includes("/") && (m === name || PIECE.test(name) || !PIECE.test(m)));
  if (near.length < 2) return null;
  const at = near.indexOf(name);
  return `models/${near[(at + by + near.length) % near.length]}.mdl`;
}
