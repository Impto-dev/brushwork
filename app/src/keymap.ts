// Which key does what. Two ready-made sets, and one of your own.
export type ActionId =
  | ("move" | "rotate" | "scale" | "copy" | "place" | "delete")
  | ("select" | "block" | "pull" | "cut" | "entity" | "faces" | "part")
  | ("rest" | "restUp" | "restWall" | "fall" | "brush" | "terrain" | "import" | "link" | "links")
  | ("detail" | "untie" | "hollow")
  | ("frame" | "fit" | "views" | "walk" | "inside" | "look" | "snap" | "finer" | "coarser")
  | ("hide" | "hideRest" | "showAll")
  | ("undo" | "redo" | "play" | "try");

export const ACTIONS: [ActionId, string][] = [
  ["move", "Move"],
  ["rotate", "Turn"],
  ["scale", "Resize"],
  ["copy", "Copy and move"],
  ["place", "Point to point"],
  ["delete", "Delete"],
  ["select", "Select tool"],
  ["block", "Block tool"],
  ["pull", "Pull face"],
  ["cut", "Cut tool"],
  ["entity", "Entity tool"],
  ["faces", "Switch objects and faces"],
  ["part", "Fit part of a texture"],
  ["rest", "Down to the floor"],
  ["restUp", "Up to the ceiling"],
  ["restWall", "Against the nearest wall"],
  ["fall", "Let props fall"],
  ["brush", "Prop brush"],
  ["terrain", "Terrain"],
  ["import", "Bring in your own model"],
  ["link", "Make it work"],
  ["links", "Show or hide links"],
  ["detail", "Make detail"],
  ["untie", "Back to brushes"],
  ["hollow", "Make room from block"],
  ["frame", "Go to selected"],
  ["fit", "See the whole map"],
  ["views", "Switch one and four views"],
  ["walk", "Walk around"],
  ["inside", "See inside rooms"],
  ["look", "Switch plain and lit"],
  ["snap", "Snap on or off"],
  ["finer", "Smaller grid"],
  ["coarser", "Bigger grid"],
  ["hide", "Hide"],
  ["hideRest", "Hide everything else"],
  ["showAll", "Show everything"],
  ["undo", "Undo"],
  ["redo", "Redo"],
  ["play", "Play in GMod"],
  ["try", "Try it out, without the game"],
];

/** A key as text, such as "Ctrl+Shift+KeyD". */
export type Keys = Record<ActionId, string[]>;
export type PresetName = "blender" | "hammer" | "own";

const BOTH = {
  finer: ["BracketLeft"],
  coarser: ["BracketRight"],
  undo: ["Ctrl+KeyZ"],
  redo: ["Ctrl+KeyY", "Ctrl+Shift+KeyZ"],
  play: ["F9"],
  views: ["Space"],
  walk: ["Shift+Backquote"],
  inside: ["KeyI"],
  look: ["KeyZ"],
  place: ["KeyV"],
  part: ["KeyT"],
  rest: ["End"],
  restUp: ["Shift+End"],
  restWall: ["Alt+End"],
  fall: ["Ctrl+End"],
  brush: ["Shift+KeyP"],
  terrain: ["Shift+KeyT"],
  import: ["Shift+KeyI"],
  link: ["Shift+KeyL"],
  links: ["KeyL"],
  try: ["F8"],
  hide: ["KeyH"],
  hideRest: ["Shift+KeyH"],
  showAll: ["Alt+KeyH"],
};

export const PRESETS: Record<Exclude<PresetName, "own">, Keys> = {
  blender: {
    ...BOTH,
    move: ["KeyG"],
    rotate: ["KeyR"],
    scale: ["KeyS"],
    copy: ["Shift+KeyD"],
    delete: ["KeyX", "Delete"],
    select: ["KeyW"],
    block: ["KeyB"],
    pull: ["KeyE"],
    cut: ["KeyK"],
    entity: ["Shift+KeyA"],
    faces: ["Tab"],
    detail: ["Ctrl+KeyT"],
    untie: ["Ctrl+Shift+KeyT"],
    hollow: ["Ctrl+KeyH"],
    frame: ["KeyF", "NumpadDecimal"],
    fit: ["Home"],
    snap: ["Shift+Tab"],
  },
  hammer: {
    ...BOTH,
    move: ["KeyM"],
    rotate: ["KeyR"],
    scale: ["KeyS"],
    copy: ["Ctrl+KeyD"],
    delete: ["Delete"],
    select: ["Shift+KeyS"],
    block: ["Shift+KeyB"],
    pull: ["KeyE"],
    cut: ["Shift+KeyX"],
    entity: ["Shift+KeyE"],
    faces: ["Shift+KeyA"],
    detail: ["Ctrl+KeyT"],
    untie: ["Ctrl+Shift+KeyW"],
    hollow: ["Ctrl+KeyH"],
    frame: ["Ctrl+KeyE"],
    fit: ["Home"],
    snap: ["Shift+KeyW"],
  },
};

/** Keys that always do the same thing. */
const FIXED = ["Escape", "Enter", "NumpadEnter", "Ctrl+KeyS", "Ctrl+Shift+KeyS", "Ctrl+KeyO", "Ctrl+KeyN"];

export interface KeyEventLike {
  code: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

/** Nothing while only Ctrl, Shift or Alt is down. */
export function chord(e: KeyEventLike): string | null {
  if (!e.code || /^(Control|Shift|Alt|Meta)/.test(e.code)) return null;
  return `${e.ctrlKey ? "Ctrl+" : ""}${e.altKey ? "Alt+" : ""}${e.shiftKey ? "Shift+" : ""}${e.code}`;
}

export function find(keys: Keys, e: KeyEventLike): ActionId | null {
  const pressed = chord(e);
  return pressed === null ? null : (ACTIONS.find(([id]) => keys[id].includes(pressed))?.[0] ?? null);
}

const NAMES: Record<string, string> = { BracketLeft: "[", BracketRight: "]", NumpadDecimal: "Num .", Minus: "-", Equal: "=", Comma: ",", Period: ".", Slash: "/", Semicolon: ";", Quote: "'", Backslash: "\\", Backquote: "`" };

/** What is printed on the key. */
export const show = (pressed: string) => {
  const parts = pressed.split("+");
  const code = parts.pop()!;
  return [...parts, NAMES[code] ?? code.replace(/^(Key|Digit)/, "").replace(/^Numpad/, "Num ").replace(/^Arrow/, "")].join("+");
};

export const label = (keys: Keys, id: ActionId) => (keys[id][0] ? show(keys[id][0]) : "");

/** Gives an action a new key. If something else had it, that loses it and is named. */
export function assign(keys: Keys, id: ActionId, pressed: string): { keys: Keys; took: string | null } | { error: string } {
  if (FIXED.includes(pressed)) return { error: `${show(pressed)} always does the same thing, so pick another key.` };
  let took: string | null = null;
  const out = { ...keys };
  for (const [other, name] of ACTIONS) {
    if (other === id || !keys[other].includes(pressed)) continue;
    out[other] = keys[other].filter((k) => k !== pressed);
    if (!out[other].length) took = name;
  }
  out[id] = [pressed];
  return { keys: out, took };
}

export interface KeySettings {
  preset: PresetName;
  own: Keys;
}

export function readKeys(saved: string | null): KeySettings {
  const own = { ...PRESETS.blender };
  let preset: PresetName = "blender";
  try {
    const data = JSON.parse(saved ?? "") as Partial<{ preset: unknown; own: Record<string, unknown> }> | null;
    if (data?.preset === "hammer" || data?.preset === "own") preset = data.preset;
    for (const [id] of ACTIONS) {
      const list = data?.own?.[id];
      if (Array.isArray(list)) own[id] = list.filter((k): k is string => typeof k === "string");
    }
  } catch {
    // Not saved yet, or damaged.
  }
  return { preset, own };
}

export const active = (s: KeySettings): Keys => (s.preset === "own" ? s.own : PRESETS[s.preset]);
