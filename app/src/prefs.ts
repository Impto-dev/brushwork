// What each person wants to see. Kept on this computer.

export interface Prefs {
  /** Look for holes after every change. */
  look: boolean;
  /** Say so when a change opens the map. */
  tell: boolean;
  /** Warn when a limit is nearly reached. */
  warn: boolean;
  /** The short panels, the full ones, or what fits the mode. */
  panels: "mode" | "short" | "full";
}

export const PREFS: Prefs = { look: true, tell: true, warn: true, panels: "mode" };

export function readPrefs(text: string | null): Prefs {
  try {
    const kept = JSON.parse(text ?? "{}") as Partial<Prefs> | null;
    const flag = (k: "look" | "tell" | "warn") => (typeof kept?.[k] === "boolean" ? kept[k] : PREFS[k]);
    const panels = kept?.panels;
    return { look: flag("look"), tell: flag("tell"), warn: flag("warn"), panels: panels === "short" || panels === "full" ? panels : "mode" };
  } catch {
    return PREFS;
  }
}

/** Whether the short panels are shown. */
export const isShort = (p: Prefs, easy: boolean) => (p.panels === "mode" ? easy : p.panels === "short");
