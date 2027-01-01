// What you like to see and how the editor starts. Kept on this computer.
export type Mode = "beginner" | "advanced";

/** The ways to let things in a map set each other off. Each mode shows the ones you want. */
export interface Parts {
  /** Sentences, such as "When this button is pressed: the door opens". */
  say: boolean;
  /** Boxes with lines between them. */
  board: boolean;
  /** Lines in the map itself. */
  lines: boolean;
  /** Trying it without the game. */
  test: boolean;
}

export interface Prefs {
  beginner: Parts;
  advanced: Parts;
  /** Which mode opens. */
  start: "last" | Mode;
  /** Look for holes after every change. */
  look: boolean;
  /** Say so when a change opens the map. */
  tell: boolean;
  /** Warn when a limit is nearly reached. */
  warn: boolean;
  /** Ask GitHub for a newer version when the editor starts. */
  news: boolean;
  /** The short panels, the full ones, or what fits the mode. */
  panels: "mode" | "short" | "full";
  /** Walking with a free mouse, or as in the game. */
  walk: "free" | "game";
}

export const PREFS: Prefs = {
  beginner: { say: true, board: false, lines: true, test: true },
  advanced: { say: false, board: true, lines: true, test: true },
  start: "last",
  look: true,
  tell: true,
  warn: true,
  news: true,
  panels: "mode",
  walk: "free",
};

/** Reads what was saved. Anything missing or broken is as it comes. */
export function readPrefs(saved: string | null): Prefs {
  let data: Partial<Record<keyof Prefs, unknown>> = {};
  try {
    data = (JSON.parse(saved ?? "") as typeof data) ?? {};
  } catch {
    // Not saved yet, or damaged.
  }
  const parts = (mode: Mode): Parts => {
    const own = (typeof data[mode] === "object" ? data[mode] : null) as Partial<Record<keyof Parts, unknown>> | null;
    const out = { ...PREFS[mode] };
    for (const key of Object.keys(out) as (keyof Parts)[]) if (typeof own?.[key] === "boolean") out[key] = own[key];
    return out;
  };
  const start = data.start === "beginner" || data.start === "advanced" ? data.start : "last";
  const flag = (key: "look" | "tell" | "warn" | "news") => (typeof data[key] === "boolean" ? data[key] : PREFS[key]);
  const panels = data.panels === "short" || data.panels === "full" ? data.panels : "mode";
  return { beginner: parts("beginner"), advanced: parts("advanced"), start, look: flag("look"), tell: flag("tell"), warn: flag("warn"), news: flag("news"), panels, walk: data.walk === "game" ? "game" : "free" };
}

export const firstMode = (prefs: Prefs, last: string | null): Mode => (prefs.start !== "last" ? prefs.start : last === "advanced" ? "advanced" : "beginner");

/** Whether there is any way left to link things. */
export const canLink = (p: Parts) => p.say || p.board || p.lines;

/** Whether the short panels are shown. */
export const isShort = (p: Prefs, easy: boolean) => (p.panels === "mode" ? easy : p.panels === "short");
