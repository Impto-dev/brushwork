// Small Lua tools: what they are, their settings, and showing their code.
import { invoke } from "@tauri-apps/api/core";
import commands from "../../crates/script/commands.json";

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
  /** Who made it, if it says so. */
  by: string;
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
  /** Made by somebody else, so it may do less. */
  other: boolean;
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
/** Gives back the name it was saved under. A ready-made or borrowed script becomes a copy of your own. */
export const saveScript = (id: string, code: string) => invoke<string>("save_script", { id, code });
export const newScript = () => invoke<string>("new_script");

/** A script from somebody else that is not on the shelf yet. */
export interface SeenScript {
  name: string;
  code: string;
  tool: ScriptTool | null;
  problem: Problem | null;
}

export const askScript = () => invoke<string | null>("ask_script");
export const lookAtScript = (from: { file: string } | { text: string }) => invoke<SeenScript>("look_at_script", from);
/** Gives back its name on the shelf. */
export const bringScript = (s: SeenScript) => invoke<string>("bring_script", { name: s.name, code: s.code });
export const dropScript = (id: string) => invoke("drop_script", { id });
/** The code to give away, with the maker's name in it. Nothing for `by` leaves it as it is. */
export const scriptToShare = (id: string, by: string | null) => invoke<string>("script_to_share", { id, by });
/** Gives back the name of the file, or nothing when it was called off. */
export const shareScript = (id: string, by: string | null) => invoke<string | null>("share_script", { id, by });

export const isScriptFile = (path: string) => /\.lua$/i.test(path);
/** Whether pasted text can be a script. The Rust side looks closer. */
export const isScript = (text: string) => /^\s*(```(lua)?\s*)?(--|tool\b|local\b|function\b)/.test(text) && /\bbuild\b/.test(text) && /\bfunction\b/.test(text);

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

/** Everything a script can use, for the list beside the code. An AI helper reads the same list. */
export const COMMANDS = commands as { title: string; rows: [string, string][] }[];
