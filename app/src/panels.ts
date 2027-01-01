export interface PanelSizes {
  /** Width of the right column. */
  right: number;
  /** Height of the asset shelf. */
  shelf: number;
  /** Height of the node board, which takes the place of the shelf. */
  board: number;
  /** Height of the outliner inside the right column. */
  outliner: number;
  /** The same while it shows the visgroups, which need more room. */
  groups: number;
  /** Width of the right column while a script is open. */
  code: number;
}

export const DEFAULT_SIZES: PanelSizes = { right: 320, shelf: 240, board: 380, outliner: 300, groups: 440, code: 560 };

/** The default before the list of games was added. Every window saved it, so it was not chosen. */
const OLD_SHELF = 148;

const LIMITS: Record<keyof PanelSizes, [number, number]> = {
  right: [220, 560],
  shelf: [72, 420],
  board: [160, 760],
  outliner: [90, 640],
  groups: [160, 760],
  code: [380, 900],
};

export function clampSize(key: keyof PanelSizes, value: number): number {
  const [min, max] = LIMITS[key];
  return Math.round(Math.min(max, Math.max(min, value)));
}

/** Reads saved sizes. Anything missing or broken falls back to the default. */
export function readSizes(saved: string | null): PanelSizes {
  let data: Partial<Record<keyof PanelSizes, unknown>> = {};
  try {
    data = (JSON.parse(saved ?? "") as typeof data) ?? {};
  } catch {
    // Not saved yet, or damaged.
  }
  const out = { ...DEFAULT_SIZES };
  for (const key of Object.keys(out) as (keyof PanelSizes)[]) {
    const v = data[key];
    if (typeof v === "number" && Number.isFinite(v)) out[key] = clampSize(key, v);
  }
  if (out.shelf === OLD_SHELF) out.shelf = DEFAULT_SIZES.shelf;
  return out;
}
