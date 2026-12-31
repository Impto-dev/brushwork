// What sets off what. A map file calls these outputs: "OnPressed" "door,Open,,0,-1".
import type { Command } from "./commands";
import type { IconName } from "./Icon";
import type { EntityClass, Item, MapData } from "./map";

export interface Link {
  /** The thing that starts it, and which of its outputs this is. */
  from: number;
  at: number;
  /** Such as OnPressed. */
  when: string;
  /** A name, a name with * at the end, or a word such as !self. */
  to: string;
  /** Such as Open. */
  does: string;
  value: string;
  /** Seconds. */
  wait: number;
  /** How often it works. -1 is every time. */
  times: number;
  /** What keeps the parts apart in the file. Newer maps use a character you can't see. */
  split: string;
}

const HIDDEN = "\x1b";

/** Says which link this is, until the links of that thing change. */
export const idOf = (l: Pick<Link, "from" | "at">) => `${l.from} ${l.at}`;

export function readLinks(item: Item): Link[] {
  return item.outputs.map(([when, text], at) => {
    const split = text.includes(HIDDEN) ? HIDDEN : ",";
    const [to = "", does = "", value = "", wait = "", times = ""] = text.split(split).map((p) => p.trim());
    return { from: item.key, at, when, to, does, value, wait: Math.max(0, Number(wait) || 0), times: Number(times) || -1, split };
  });
}

export const writeLink = (l: Link): [string, string] => {
  const clean = (t: string) => t.replaceAll(l.split, " ").replace(/["\r\n]/g, "'").trim();
  return [l.when, [clean(l.to), clean(l.does), clean(l.value), String(l.wait), String(l.times)].join(l.split)];
};

/** Everything that can be set off or set something off, and who has which name. */
export class Wiring {
  readonly links: Link[] = [];
  readonly items = new Map<number, Item>();
  private names = new Map<string, Item[]>();
  private kinds = new Map<string, Item[]>();
  /** Copies of other maps go into this one when it is built, with names we can't know. */
  readonly copies: boolean;

  constructor(
    readonly map: MapData,
    private classes: EntityClass[],
  ) {
    for (const i of map.items) {
      if (i.kind !== "entity") continue;
      this.items.set(i.key, i);
      const name = i.name.toLowerCase();
      if (name) this.names.set(name, [...(this.names.get(name) ?? []), i]);
      const kind = i.label.toLowerCase();
      this.kinds.set(kind, [...(this.kinds.get(kind) ?? []), i]);
      this.links.push(...readLinks(i));
    }
    this.copies = [...this.items.values()].some((i) => i.label === "func_instance");
  }

  class(item: Item) {
    return this.classes.find((c) => c.name.toLowerCase() === item.label.toLowerCase());
  }

  /** Every thing with this name. The game also takes a kind of thing, when no name fits. */
  named(name: string): Item[] {
    const n = name.toLowerCase();
    if (!n.endsWith("*")) return this.names.get(n) ?? this.kinds.get(n) ?? [];
    return [...this.names].filter(([k]) => k.startsWith(n.slice(0, -1))).flatMap(([, i]) => i);
  }

  /** Who a link reaches. Words such as !activator are only known in the game. */
  reached(l: Link): Item[] {
    const own = /^!(self|caller)$/i.test(l.to) && this.items.get(l.from);
    return own ? [own] : l.to.startsWith("!") ? [] : this.named(l.to);
  }

  from(key: number) {
    return this.links.filter((l) => l.from === key);
  }

  into(key: number) {
    return this.links.filter((l) => this.reached(l).some((i) => i.key === key));
  }

  /** A name that is still free, such as door_2. */
  freeName(item: Item, taken: string[] = []): string {
    const base = kindOf(item.label).name.toLowerCase().replaceAll(" ", "_");
    for (let n = 1; ; n++) {
      const name = `${base}_${n}`;
      if (!this.names.has(name) && !taken.includes(name)) return name;
    }
  }

  /** New maps use a comma. One that already has the other sign keeps using it. */
  get split() {
    return this.links[0]?.split ?? ",";
  }
}

// Plain words

interface Kind {
  name: string;
  icon: IconName;
  /** Starts things, moves, gives light, makes sound, or thinks. */
  group: "start" | "move" | "light" | "sound" | "think" | "other";
}

const KINDS: [RegExp, Kind][] = [
  [/^(func_door|func_door_rotating|prop_door_rotating)$/, { name: "Door", icon: "door", group: "move" }],
  [/^(func_button|func_rot_button|momentary_rot_button|gmod_button)$/, { name: "Button", icon: "button", group: "start" }],
  [/^(light|light_spot|light_dynamic|env_projectedtexture)$/, { name: "Lamp", icon: "light", group: "light" }],
  [/^trigger_/, { name: "Zone", icon: "zone", group: "start" }],
  [/^ambient_generic$/, { name: "Sound", icon: "sound", group: "sound" }],
  [/^game_text$/, { name: "Text", icon: "text", group: "sound" }],
  [/^logic_timer$/, { name: "Timer", icon: "clock", group: "start" }],
  [/^logic_auto$/, { name: "Map start", icon: "play", group: "start" }],
  [/^logic_relay$/, { name: "Relay", icon: "nodes", group: "think" }],
  [/^logic_branch$/, { name: "Yes or no", icon: "nodes", group: "think" }],
  [/^math_counter$/, { name: "Counter", icon: "nodes", group: "think" }],
  [/^(logic|math|filter|multi|point|team|game)_/, { name: "", icon: "nodes", group: "think" }],
  [/^(func_movelinear|func_tracktrain|func_tanktrain|func_rotating|func_platrot|momentary_door)$/, { name: "", icon: "move", group: "move" }],
  [/^func_brush$/, { name: "Block", icon: "box", group: "move" }],
  [/^func_breakable/, { name: "Breakable", icon: "box", group: "move" }],
  [/^prop_/, { name: "Prop", icon: "prop", group: "other" }],
  [/^info_player_/, { name: "Player start", icon: "player", group: "other" }],
];

/** "env_steam" becomes "Env steam". */
const spaced = (t: string) => t.charAt(0).toUpperCase() + t.slice(1).toLowerCase().replaceAll("_", " ");

export function kindOf(label: string): Kind {
  const found = KINDS.find(([r]) => r.test(label.toLowerCase()))?.[1];
  return found?.name ? found : { icon: "entity", group: "other", ...found, name: spaced(label) || "Thing" };
}

/** What to call one thing: its name, or else what it is. */
export const called = (item: Item) => item.name || kindOf(item.label).name;

/** With a * the whole sentence, without it what the thing does. */
const WHEN: Record<string, string> = {
  onpressed: "is pressed",
  onplayeruse: "is used",
  onuselocked: "is used while locked",
  onlockeduse: "is used while locked",
  onin: "is all the way in",
  onout: "is back out",
  onopen: "starts to open",
  onclose: "starts to close",
  onfullyopen: "is fully open",
  onfullyclosed: "is fully shut",
  onstarttouch: "*someone walks in",
  onstarttouchall: "*the first one walks in",
  onendtouch: "*someone walks out",
  onendtouchall: "*everyone is out",
  ontrigger: "goes off",
  ontimer: "*time is up",
  onmapspawn: "*the map starts",
  onnewgame: "*the map starts",
  onhitmax: "reaches its highest number",
  onhitmin: "reaches its lowest number",
  outvalue: "changes its number",
  ontrue: "says yes",
  onfalse: "says no",
  onbreak: "breaks",
  ondamaged: "is hit",
  onhealthchanged: "gets hurt",
  ondeath: "dies",
  onlighton: "goes on",
  onlightoff: "goes off",
  onplayerpickup: "is picked up",
  onphysgunpickup: "is picked up",
  onphysgundrop: "is let go",
};

const DOES: Record<string, string> = {
  open: "open",
  close: "close",
  toggle: "switch on or off",
  lock: "lock",
  unlock: "unlock",
  turnon: "turn on",
  turnoff: "turn off",
  lighton: "turn on",
  lightoff: "turn off",
  playsound: "play",
  stopsound: "stop",
  togglesound: "play or stop",
  display: "show",
  trigger: "go off",
  enable: "start working",
  disable: "stop working",
  press: "act as if pressed",
  pressin: "go in",
  pressout: "come out",
  break: "break",
  explode: "explode",
  ignite: "catch fire",
  kill: "disappear for good",
  killhierarchy: "disappear with its parts",
  add: "count up by",
  subtract: "count down by",
  setvalue: "get the number",
  settext: "get the text",
  start: "start",
  stop: "stop",
  firetimer: "go off now",
  resettimer: "start again",
  test: "check",
};

/** Doors open or close, and blocks come and go. */
const TOGGLES: Partial<Record<string, Record<string, string>>> = {
  func_door: { toggle: "open or close" },
  func_door_rotating: { toggle: "open or close" },
  prop_door_rotating: { toggle: "open or close" },
  func_brush: { enable: "appear", disable: "disappear", toggle: "appear or disappear" },
};

/** "OnSomethingBig" becomes "something big". */
const split = (t: string) => t.replace(/^On(?=[A-Z])/, "").replace(/([a-z0-9])([A-Z])/g, "$1 $2").toLowerCase();

export const whenWords = (when: string) => WHEN[when.toLowerCase()]?.replace("*", "") ?? split(when);

/** "the button is pressed" or "someone walks in". */
export function whenSentence(item: Item, when: string): string {
  const words = WHEN[when.toLowerCase()];
  if (words?.startsWith("*")) return words.slice(1);
  return `${item.name || `the ${kindOf(item.label).name.toLowerCase()}`} ${words ?? split(when)}`;
}

export const doesWords = (label: string, does: string) => TOGGLES[label.toLowerCase()]?.[does.toLowerCase()] ?? DOES[does.toLowerCase()] ?? split(does);

/** "open" becomes "opens". */
export function doing(words: string): string {
  const [first, ...rest] = words.split(" ");
  const verb = /(o|s|x|ch|sh)$/.test(first) ? `${first}es` : `${first}s`;
  return [verb, ...rest].join(" ").replace(/ or (\w+)$/, (_, w: string) => ` or ${/^(on|off)$/.test(w) ? w : doing(w)}`);
}

export const seconds = (n: number) => (n === 1 ? "1 second" : `${n} seconds`);

// What people pick most comes first.
const FIRST_IN = ["open", "close", "turnon", "turnoff", "lighton", "lightoff", "toggle", "playsound", "stopsound", "display", "trigger", "enable", "disable", "lock", "unlock", "add", "subtract", "setvalue", "settext", "press", "break", "start", "stop"];
const FIRST_OUT = ["onpressed", "onstarttouch", "onendtouch", "ontrigger", "ontimer", "onmapspawn", "onfullyopen", "onfullyclosed", "onopen", "onclose", "onhitmax", "onhitmin", "ontrue", "onfalse", "onbreak", "onplayeruse"];

export interface Choice {
  name: string;
  words: string;
  about: string;
  /** It needs something to go with it, such as a number. */
  value: boolean;
}

/** What a kind of thing can do or tell, the usual ones first. `usual` is how many those are. */
function choices(list: { name: string; kind: string; about: string }[], first: string[], words: (n: string) => string): { all: Choice[]; usual: number } {
  const rank = (n: string) => first.indexOf(n.toLowerCase());
  const all = list.map((s) => ({ name: s.name, words: words(s.name), about: s.about, value: s.kind !== "void" && s.kind !== "" }));
  const usual = all.filter((c) => rank(c.name) >= 0).sort((a, b) => rank(a.name) - rank(b.name));
  const rest = all.filter((c) => rank(c.name) < 0).sort((a, b) => a.name.localeCompare(b.name));
  return { all: [...usual, ...rest], usual: usual.length };
}

export const canDo = (w: Wiring, item: Item) => choices(w.class(item)?.inputs ?? [], FIRST_IN, (n) => doesWords(item.label, n));
export const canTell = (w: Wiring, item: Item) => choices(w.class(item)?.outputs ?? [], FIRST_OUT, whenWords);

/** What usually starts it. Nothing when it never starts anything. */
export const mainWhen = (w: Wiring, item: Item): string | null => {
  const { all, usual } = canTell(w, item);
  return usual ? all[0].name : (all.find((c) => !/^OnUser/i.test(c.name))?.name ?? null);
};

// Problems

export interface Problem {
  link: Link;
  text: string;
  hint: string;
  /** What would put it right. */
  fix: Partial<Link> | null;
}

/** Works on everything, also when the game's list leaves it out. */
const ALWAYS = /^(kill|killhierarchy|use|addoutput|fireuser[1-4]|setparent|setparentattachment|setparentattachmentmaintainoffset|clearparent|runpassedcode|runcode|dispatchresponse|dispatcheffect)$/i;

/** How many letters to change to get from one word to the other. */
function apart(a: string, b: string): number {
  let row = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const next = [i];
    for (let j = 1; j <= b.length; j++) next[j] = Math.min(next[j - 1] + 1, row[j] + 1, row[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
    row = next;
  }
  return row[b.length];
}

function closest(word: string, list: string[]): string | null {
  const best = list.map((n) => ({ n, d: apart(word.toLowerCase(), n.toLowerCase()) })).sort((a, b) => a.d - b.d)[0];
  return best && best.d <= Math.max(1, Math.floor(word.length / 3)) ? best.n : null;
}

export function problems(w: Wiring): Problem[] {
  const names = [...new Set([...w.items.values()].map((i) => i.name).filter(Boolean))];
  return w.links.flatMap((link): Problem[] => {
    const from = w.items.get(link.from)!;
    const tells = w.class(from)?.outputs ?? [];
    if (tells.length && !/^OnUser[1-4]$/i.test(link.when) && !tells.some((s) => s.name.toLowerCase() === link.when.toLowerCase())) {
      const near = closest(link.when, tells.map((s) => s.name));
      return [{ link, text: `${called(from)} never says ${link.when}`, hint: near ? `Did you mean ${near}?` : "So this link never starts.", fix: near ? { when: near } : null }];
    }
    if (!link.to) return [{ link, text: `A link of ${called(from)} goes nowhere`, hint: "Pick what it should reach.", fix: null }];
    if (link.to.startsWith("!")) return [];
    const to = w.reached(link);
    if (!to.length) {
      if (w.copies) return [];
      const near = closest(link.to, names);
      return [{ link, text: `Nothing is called ${link.to}`, hint: near ? `Did you mean ${near}?` : `${called(from)} wants to reach it.`, fix: near ? { to: near } : null }];
    }
    const known = to.map((i) => w.class(i)?.inputs ?? []);
    if (ALWAYS.test(link.does) || known.some((k) => !k.length || k.some((s) => s.name.toLowerCase() === link.does.toLowerCase()))) return [];
    const near = closest(link.does, known[0].map((s) => s.name));
    return [{ link, text: `${called(to[0])} can't ${link.does ? doesWords(to[0].label, link.does) : "do nothing"}`, hint: near ? `Did you mean ${near}?` : "Pick something it can do.", fix: near ? { does: near } : null }];
  });
}

// Changes

type Links = Extract<Command, { do: "link" }>["list"][number];

const outputs = (links: Link[]) => links.map(writeLink);

/** Gives something a name when it has none, so a link can reach it. */
export function nameFor(w: Wiring, from: number, to: Item): { to: string; list: Links[] } {
  if (to.key === from) return { to: "!self", list: [] };
  if (to.name) return { to: to.name, list: [] };
  const name = w.freeName(to);
  return { to: name, list: [{ key: to.key, name }] };
}

export interface NewLink {
  from: number;
  when: string;
  to: Item;
  does: string;
  value?: string;
  wait?: number;
}

export function addLink(w: Wiring, n: NewLink): Command {
  const { to, list } = nameFor(w, n.from, n.to);
  const link: Link = { from: n.from, at: 0, when: n.when, to, does: n.does, value: n.value ?? "", wait: n.wait ?? 0, times: -1, split: w.split };
  return { do: "link", list: [...list, { key: n.from, outputs: outputs([...w.from(n.from), link]) }] };
}

export function changeLink(w: Wiring, link: Link, some: Partial<Link>): Command {
  const now = { ...link, ...some };
  if (now.from === link.from) return { do: "link", list: [{ key: link.from, outputs: outputs(w.from(link.from).map((l) => (l.at === link.at ? now : l))) }] };
  // Something else starts it now.
  return {
    do: "link",
    list: [
      { key: link.from, outputs: outputs(w.from(link.from).filter((l) => l.at !== link.at)) },
      { key: now.from, outputs: outputs([...w.from(now.from), now]) },
    ],
  };
}

/** How often these links of one thing work. */
export function howOften(w: Wiring, links: Link[], times: number): Command {
  const at = new Set(links.map((l) => l.at));
  return { do: "link", list: [{ key: links[0].from, outputs: outputs(w.from(links[0].from).map((l) => (at.has(l.at) ? { ...l, times } : l))) }] };
}

/** Lets a link reach something else, and gives that a name if it needs one. */
export function aimLink(w: Wiring, link: Link, to: Item): Command {
  const named = nameFor(w, link.from, to);
  const can = canDo(w, to).all;
  const does = can.some((c) => c.name.toLowerCase() === link.does.toLowerCase()) ? link.does : (can[0]?.name ?? link.does);
  const change = changeLink(w, link, { to: named.to, does }) as Extract<Command, { do: "link" }>;
  return { do: "link", list: [...named.list, ...change.list] };
}

export function dropLinks(w: Wiring, gone: Link[]): Command {
  const keys = [...new Set(gone.map((l) => l.from))];
  return { do: "link", list: keys.map((key) => ({ key, outputs: outputs(w.from(key).filter((l) => !gone.some((g) => g.from === key && g.at === l.at))) })) };
}

/** A new name. Links that meant it by its old name follow along. */
export function rename(w: Wiring, item: Item, name: string): Command {
  const old = item.name.toLowerCase();
  const only = !!old && w.named(old).length === 1;
  const users = only && name ? [...new Set(w.links.filter((l) => l.to.toLowerCase() === old).map((l) => l.from))] : [];
  const list: Links[] = users.map((key) => ({ key, outputs: outputs(w.from(key).map((l) => (l.to.toLowerCase() === old ? { ...l, to: name } : l))) }));
  const own = list.find((l) => l.key === item.key);
  if (own) own.name = name;
  else list.push({ key: item.key, name });
  return { do: "link", list };
}

// Making things that work from plain blocks

export interface Make {
  id: "button" | "door" | "zone";
  name: string;
  about: string;
  icon: IconName;
  class: string;
  values: [string, string][];
  material?: string;
}

export const MAKES: Make[] = [
  // Pressed with the use key, and it stays where it is.
  { id: "button", name: "Button", about: "Players press it with E", icon: "button", class: "func_button", values: [["spawnflags", "1025"], ["wait", "1"], ["sounds", "14"], ["speed", "5"]] },
  // It stays open until something closes it.
  { id: "door", name: "Door", about: "Slides up when something opens it", icon: "door", class: "func_door", values: [["movedir", "-90 0 0"], ["speed", "100"], ["wait", "-1"], ["lip", "1"], ["spawnflags", "0"]] },
  { id: "zone", name: "Zone", about: "Can't be seen. Notices players who walk in", icon: "zone", class: "trigger_multiple", values: [["spawnflags", "1"], ["wait", "1"]], material: "tools/toolstrigger" },
];

/** Sounds that are part of the game itself. */
export const SOUNDS: [string, string][] = [
  ["ambient/alarms/klaxon1.wav", "Alarm"],
  ["ambient/alarms/warningbell1.wav", "Bell"],
  ["ambient/alarms/apc_alarm_pass1.wav", "Siren going past"],
  ["buttons/button1.wav", "Click"],
  ["buttons/button9.wav", "Beep"],
  ["buttons/lever7.wav", "Lever"],
  ["doors/doorstop1.wav", "Heavy door"],
  ["ambient/machines/thumper_startup1.wav", "Machine starting"],
  ["ambient/levels/citadel/weapon_disintegrate2.wav", "Zap"],
  ["ambient/explosions/explode_1.wav", "Explosion"],
];

/** Adds something that is not in the map yet, and links it, as one step. */
export function addNew(w: Wiring, from: Item, when: string, what: "sound" | "text"): Command {
  const middle = ([0, 1, 2] as const).map((n) => (from.low[n] + from.high[n]) / 2) as Item["low"];
  const label = what === "sound" ? "ambient_generic" : "game_text";
  const name = w.freeName({ ...from, label });
  const values: [string, string][] =
    what === "sound"
      ? [["message", SOUNDS[0][0]], ["health", "10"], ["radius", "1250"], ["pitch", "100"], ["spawnflags", "48"]]
      : [["message", "Hello!"], ["x", "-1"], ["y", "0.4"], ["color", "255 255 255"], ["fadein", "0.2"], ["fadeout", "0.5"], ["holdtime", "3"], ["channel", "1"], ["spawnflags", "1"]];
  const link: Link = { from: from.key, at: 0, when, to: name, does: what === "sound" ? "PlaySound" : "Display", value: "", wait: 0, times: -1, split: w.split };
  return {
    do: "all",
    list: [
      { do: "addEntity", class: label, origin: [middle[0], middle[1], from.high[2] + 24], values: [["targetname", name], ...values] },
      { do: "link", list: [{ key: from.key, outputs: outputs([...w.from(from.key), link]) }] },
    ],
  };
}
