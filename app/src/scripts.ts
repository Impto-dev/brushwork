// Small Lua tools: what they are, their settings, and showing their code.
import { invoke } from "@tauri-apps/api/core";

export type Place = "point" | "line" | "area" | "selection";
export type Values = Record<string, number | boolean | string>;

export type Setting = { name: string } & (
  | { kind: "number"; default: number; low: number; high: number; step: number }
  | { kind: "check"; default: boolean }
  | { kind: "choice"; default: string; choices: string[] }
  | { kind: "texture" | "model"; default: string }
);

export interface ScriptTool {
  name: string;
  about: string;
  icon: string;
  place: Place;
  tip: string;
  settings: Setting[];
}

export interface Problem {
  line: number | null;
  text: string;
}

export interface Script {
  id: string;
  /** Made by the user, so it can be changed. */
  own: boolean;
  tool: ScriptTool | null;
  problem: Problem | null;
}

/** What a run of a script did, or would do. */
export interface Report {
  name: string;
  brushes: number;
  entities: number;
  changed: number;
  /** What it printed. */
  log: string[];
  ms: number;
}

export const listScripts = () => invoke<Script[]>("list_scripts");
export const readScript = (id: string) => invoke<string>("read_script", { id });
/** Gives back the name it was saved under. A ready-made script becomes a copy of your own. */
export const saveScript = (id: string, code: string) => invoke<string>("save_script", { id, code });
export const newScript = () => invoke<string>("new_script");

const count = (n: number, one: string) => `${n.toLocaleString("en")} ${one}${n === 1 ? "" : "s"}`;

export function say(r: Report): string {
  const made = [r.brushes && count(r.brushes, "block"), r.entities && count(r.entities, "entity").replace("entitys", "entities")].filter(Boolean).join(" and ");
  const parts = [made && `makes ${made}`, r.changed && `changes ${count(r.changed, "thing")}`].filter(Boolean).join(" and ");
  if (!parts) return "This changes nothing.";
  return `${parts[0].toUpperCase()}${parts.slice(1)}. One undo removes it all.`;
}

/** The line a message is about, if it names one. */
export const lineOf = (text: string) => Number(/^Line (\d+):/.exec(text)?.[1] ?? 0);

/** Changed values that this script still has, on top of its own. */
export function valuesFor(tool: ScriptTool, changed: Values): Values {
  const known = tool.settings.filter((s) => typeof changed[s.name] === typeof s.default);
  return Object.fromEntries(known.map((s) => [s.name, changed[s.name]]));
}

export type Word = [text: string, kind: "" | "word" | "text" | "number" | "note" | "ours"];

const WORDS = /^(and|break|continue|do|else|elseif|end|false|for|function|if|in|local|nil|not|or|repeat|return|then|true|until|while)$/;
const OURS = /^(tool|setting|map|vec|up|way|print|build)$/;
const PARTS = /(--\[\[[\s\S]*?(?:\]\]|$)|--[^\n]*)|("(?:\\[\s\S]|[^"\\\n])*"?|'(?:\\[\s\S]|[^'\\\n])*'?|\[\[[\s\S]*?(?:\]\]|$))|(0[xX][\da-fA-F]+|\d+\.?\d*(?:[eE][+-]?\d+)?)|([A-Za-z_]\w*)|(\s+|.)/g;

/** Splits code into words with a colour each. Together they are the code again. */
export function words(code: string): Word[] {
  const out: Word[] = [];
  for (const [all, note, text, number, name] of code.matchAll(PARTS)) {
    const kind = note ? "note" : text ? "text" : number ? "number" : name && WORDS.test(name) ? "word" : name && OURS.test(name) ? "ours" : "";
    const last = out.at(-1);
    if (last && last[1] === kind) last[0] += all;
    else out.push([all, kind]);
  }
  return out;
}

/** What Tab, Shift+Tab and Enter do to the code. Gives the new text for the selected lines, or what to type. */
export function indent(code: string, start: number, end: number, key: "in" | "out" | "enter"): { from: number; to: number; text: string; select: [number, number] } {
  const first = code.lastIndexOf("\n", start - 1) + 1;
  if (key === "enter") {
    const line = code.slice(first, start);
    const space = /^ */.exec(line)![0];
    const deeper = /(\b(do|then|else|repeat)|\{|\bfunction\b.*\))\s*$/.test(line.replace(/--.*$/, "")) ? "  " : "";
    const text = `\n${space}${deeper}`;
    return { from: start, to: end, text, select: [start + text.length, start + text.length] };
  }
  if (key === "in" && start === end) return { from: start, to: end, text: "  ", select: [start + 2, start + 2] };
  const stop = code.indexOf("\n", Math.max(start, end - 1));
  const to = stop < 0 ? code.length : stop;
  const lines = code.slice(first, to).split("\n");
  const text = lines.map((l) => (key === "in" ? (l ? `  ${l}` : l) : l.replace(/^ {1,2}/, ""))).join("\n");
  const moved = text.length - (to - first);
  const begin = Math.max(first, start + (text.split("\n")[0].length - lines[0].length));
  return { from: first, to, text, select: [begin, Math.max(begin, end + moved)] };
}

/** Everything a script can use, for the list beside the code. */
export const COMMANDS: { title: string; rows: [string, string][] }[] = [
  {
    title: "About the tool",
    rows: [
      ['tool { name = "Tower", about = "…", place = "point", tip = "…" }', "place is point, line, area or selection. It decides what build gets."],
      ['setting.number("Height", 128, 16, 512, 8)', "A slider: start, lowest, highest, step."],
      ['setting.check("With a roof", true)', "A tick box."],
      ['setting.choice("Shape", { "round", "square" })', "A list to pick from."],
      ['setting.texture("Texture", "brick/brickfloor001a")', "Picked from the shelf."],
      ['setting.model("Prop", "models/…mdl")', "Picked from the shelf."],
    ],
  },
  {
    title: "Where it builds",
    rows: [
      ["function build(at, s)", "point: the spot you clicked."],
      ["function build(from, to, s)", "line: both ends."],
      ["function build(low, high, s)", "area: two corners."],
      ["function build(things, s)", "selection: a list of what is selected."],
      ['s.Height, s["With a roof"]', "The settings."],
    ],
  },
  {
    title: "Places and numbers",
    rows: [
      ["vec(x, y, z)", "A place or a direction. Add them, or multiply by a number. Has .x .y .z"],
      ["up", "The same as vec(0, 0, 1)."],
      ["way(degrees)", "A direction on the floor. way(90) * 64 is 64 units along Y."],
      ["map.ground(at)", "The floor below a place, or nil."],
      ["math.random(1, 6)", "The same numbers each run. math.randomseed(n) gives others."],
    ],
  },
  {
    title: "Make things",
    rows: [
      ["map.block { from = a, to = b, texture = s.Texture }", "A square block between two corners."],
      ["map.shape { points = { a, b, c }, by = up * 64 }", "Any flat shape, pulled along by. Without by, a block around all points."],
      ["map.wedge { at = at, from = 0, to = 30, radius = 128, inner = 32, tall = 8 }", "A slice of a circle. from and to are degrees."],
      ["map.pillar { at = at, radius = 16, tall = 128, sides = 12 }", "A round pillar."],
      ["map.room { from = a, to = b, wall = 16 }", "A closed room."],
      ['map.stairs { from = a, to = b, up = "x" }', 'Climbs towards "x", "-x", "y" or "-y". map.ramp is the same.'],
      ["map.prop { model = s.Prop, at = at, turn = 90, pushed = true }", "A prop that stands on the spot."],
      ['map.entity { class = "light", at = at, values = { _light = "255 255 255 300" } }', "Anything else."],
    ],
  },
  {
    title: "Change things",
    rows: [
      ["map.detail()", "Turns every block made so far into one func_detail."],
      ['map.tie("func_door", things)', "Makes blocks into an entity. map.untie(things) turns them back."],
      ["map.move(things, vec(0, 0, 64))", "Moves them."],
      ["map.turn(things, 90, at)", "Turns them around a place."],
      ["map.copy(things, vec(128, 0, 0))", "Gives back the copies."],
      ["map.paint(things, texture)", "Puts a texture on every side."],
      ["map.swap(old, new, things)", "Swaps a texture. Gives back how many changed."],
      ['map.set(things, { targetname = "door1" })', "Changes settings of entities."],
      ["map.remove(things)", "Deletes them."],
    ],
  },
  {
    title: "Find things",
    rows: [
      ["map.made()", "Everything this run made."],
      ["map.selected()", "What is selected."],
      ["map.all()", "Everything in the map."],
      ['map.find("light")', "By class or by name."],
      ["thing.low, .high, .size, .middle, .at", "Where it is. Also .class, .name, .texture, .model"],
      ['thing:get("speed")', "One of its values."],
      ['print("hello")', "Shows a line in the result."],
    ],
  },
];
