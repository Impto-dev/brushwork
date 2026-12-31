// Plays out what sets off what, without the game. It knows the things most maps use, and says so when it doesn't.
import { doesWords, doing, idOf, kindOf, Wiring, whenSentence, type Link } from "./links";
import type { EntityClass, Item, MapData, Vec3 } from "./map";

export interface Happening {
  time: number;
  /** What it happened to. */
  key: number;
  text: string;
  hint: string;
  /** `game` means only the real game can show it. */
  kind: "did" | "nothing" | "game";
}

/** Where something is now, compared to where it starts. */
export interface Pose {
  key: number;
  by: Vec3;
  /** Degrees around the point. */
  turn: { about: Vec3; axis: Vec3; angle: number } | null;
  gone: boolean;
}

/** A thing that goes from one end to the other, such as a door. */
interface Mover {
  /** 0 is shut and 1 is open. */
  at: number;
  going: -1 | 0 | 1;
  /** Seconds from one end to the other. */
  takes: number;
  by: Vec3;
  turn: { about: Vec3; axis: Vec3; angle: number } | null;
  locked: boolean;
  /** Seconds until it goes back by itself. Below 0 it stays. */
  wait: number;
  backAt: number;
}

interface Thing {
  item: Item;
  label: string;
  values: Map<string, string>;
  on: boolean;
  gone: boolean;
  number: number;
  mover: Mover | null;
  /** When it can be used again. */
  ready: number;
  /** A timer goes off then. */
  next: number;
  inside: boolean;
}

interface Waiting {
  time: number;
  turn: number;
  link: Link;
  to: number[];
  value: string;
}

/** More than this in one moment never ends. */
const MOST = 2000;

const LAMPS = /^light(_spot|_dynamic)?$/;
const DOORS = /^(func_door|func_door_rotating|prop_door_rotating|func_movelinear)$/;
const BUTTONS = /^(func_button|func_rot_button)$/;
const ZONES = /^trigger_(multiple|once)$/;

const num = (t: Thing, key: string, other: number) => {
  const text = t.values.get(key);
  const n = Number(text);
  return text === undefined || text.trim() === "" || !Number.isFinite(n) ? other : n;
};

/** Which way an angle such as "-90 0 0" points. */
function wayOf(angles: string): Vec3 {
  const [pitch = 0, yaw = 0] = angles.trim().split(/\s+/).map((n) => ((Number(n) || 0) * Math.PI) / 180);
  return [Math.cos(pitch) * Math.cos(yaw), Math.cos(pitch) * Math.sin(yaw), -Math.sin(pitch)];
}

export class Playing {
  time = 0;
  log: Happening[] = [];
  /** Links that went off, and when. */
  readonly went = new Map<string, number>();
  private things = new Map<number, Thing>();
  /** The ones that can do something by themselves as time passes. A big map has thousands that can't. */
  private live: Thing[] = [];
  private kinds: Map<string, EntityClass>;
  /** What something else can set off. */
  private linked: Set<number>;
  private queue: Waiting[] = [];
  private turn = 0;
  private used = new Map<string, number>();
  private told = new Set<string>();
  readonly wiring: Wiring;
  /** It went round and round, so it was stopped. */
  stuck = false;

  constructor(
    map: MapData,
    classes: EntityClass[],
    /** Between 0 and 1, for timers with a random time. */
    private random: () => number = Math.random,
  ) {
    this.wiring = new Wiring(map, classes);
    this.kinds = new Map(classes.map((c) => [c.name.toLowerCase(), c]));
    for (const item of this.wiring.items.values()) this.things.set(item.key, this.make(item));
    this.linked = new Set(this.wiring.links.flatMap((l) => this.wiring.reached(l).map((i) => i.key)));
    this.live = [...this.things.values()].filter((t) => t.mover || t.label === "logic_timer" || ZONES.test(t.label));
    for (const t of this.things.values()) if (t.label === "logic_auto") this.tell(t, "OnMapSpawn");
    this.settle();
  }

  private make(item: Item): Thing {
    const label = item.label.toLowerCase();
    const defaults = this.kinds.get(label)?.keys ?? [];
    const values = new Map([...defaults.map((k): [string, string] => [k.name.toLowerCase(), k.default]), ...item.values.map(([k, v]): [string, string] => [k.toLowerCase(), v])]);
    const t: Thing = { item, label, values, on: true, gone: false, number: 0, mover: null, ready: 0, next: Infinity, inside: false };
    const flags = num(t, "spawnflags", 0);
    if (LAMPS.test(label)) t.on = (flags & 1) === 0;
    else if (label === "ambient_generic") t.on = (flags & 16) === 0 && !!values.get("message");
    else if (label === "func_brush") t.on = num(t, "startdisabled", 0) === 0;
    else t.on = num(t, "startdisabled", 0) === 0;
    if (label === "math_counter") t.number = num(t, "startvalue", 0);
    if (label === "logic_branch") t.number = num(t, "initialvalue", 0) ? 1 : 0;
    if (label === "logic_timer" && t.on) t.next = this.refire(t);
    if (DOORS.test(label) || BUTTONS.test(label)) t.mover = this.mover(t, flags);
    return t;
  }

  private mover(t: Thing, flags: number): Mover {
    const { item, label } = t;
    const size = [0, 1, 2].map((n) => item.high[n] - item.low[n]);
    const speed = Math.max(1, num(t, "speed", 100));
    const base = { going: 0 as const, locked: (flags & 2048) !== 0, wait: num(t, "wait", label.includes("button") ? 1 : 4), backAt: Infinity };
    if (label === "func_movelinear" || label === "prop_door_rotating") base.wait = label === "prop_door_rotating" ? num(t, "returndelay", -1) : -1;
    const toggles = label.startsWith("func_door") && (flags & 32) !== 0;
    if (toggles) base.wait = -1;
    if (label.includes("rot")) {
      const about = item.origin ?? (item.low.map((n, i) => (n + item.high[i]) / 2) as Vec3);
      // Around X, around Y, or else upright.
      const axis: Vec3 = label === "prop_door_rotating" ? [0, 0, 1] : flags & 64 ? [1, 0, 0] : flags & 128 ? [0, 1, 0] : [0, 0, 1];
      const angle = num(t, "distance", 90) * (label !== "prop_door_rotating" && flags & 2 ? -1 : 1);
      return { ...base, at: 0, takes: Math.abs(angle) / speed, by: [0, 0, 0], turn: { about, axis, angle } };
    }
    const way = wayOf(t.values.get("movedir") ?? "0 0 0");
    const along = Math.abs(way[0] * size[0]) + Math.abs(way[1] * size[1]) + Math.abs(way[2] * size[2]);
    // A button that doesn't move works right away.
    const far = label === "func_button" && flags & 1 ? 0 : label === "func_movelinear" ? num(t, "movedistance", 100) : Math.max(0, along - num(t, "lip", 0));
    const at = label === "func_movelinear" ? num(t, "startposition", 0) : label === "func_door" && num(t, "spawnpos", 0) === 1 ? 1 : 0;
    return { ...base, at, takes: far / speed, by: way.map((n) => n * far) as Vec3, turn: null };
  }

  private refire(t: Thing) {
    const wait = num(t, "userandomtime", 0) ? num(t, "lowerrandombound", 1) + this.random() * (num(t, "upperrandombound", 2) - num(t, "lowerrandombound", 1)) : num(t, "refiretime", 1);
    return this.time + Math.max(0.05, wait);
  }

  // What you do

  /** What a click on this does. Nothing when players can't use it. */
  use(key: number): "press" | "door" | "walk" | null {
    const t = this.things.get(key);
    if (!t || t.gone) return null;
    if (BUTTONS.test(t.label)) return "press";
    if (ZONES.test(t.label)) return "walk";
    // Some doors only listen to others.
    return t.label === "prop_door_rotating" || (t.label.startsWith("func_door") && (num(t, "spawnflags", 0) & (256 | 1024)) !== 0) ? "door" : null;
  }

  click(key: number) {
    const t = this.things.get(key);
    const how = this.use(key);
    if (!t || !how) return;
    if (how === "walk") return this.walk(t);
    if (how === "press") {
      this.say(t, `You pressed ${t.item.name || "the button"}`);
      this.press(t);
    } else {
      this.say(t, `You used ${t.item.name || "the door"}`);
      this.tell(t, "OnPlayerUse");
      if (t.mover!.locked) {
        this.say(t, `${this.name(t)} is locked`, "", "nothing");
        this.tell(t, "OnLockedUse");
      } else this.go(t, t.mover!.at > 0.5 || t.mover!.going > 0 ? -1 : 1);
    }
    this.settle();
  }

  private walk(t: Thing) {
    t.inside = !t.inside;
    this.say(t, `You walked ${t.inside ? "into" : "out of"} ${t.item.name || "the zone"}`);
    if (!t.on) this.say(t, `${this.name(t)} is switched off`, "", "nothing");
    else if (!t.inside) {
      this.tell(t, "OnEndTouch");
      this.tell(t, "OnEndTouchAll");
    } else {
      this.tell(t, "OnStartTouch");
      this.tell(t, "OnStartTouchAll");
      this.touch(t);
    }
    this.settle();
  }

  /** It goes off again and again while you stand in it. */
  private touch(t: Thing) {
    // Time is never exact, so a hair too early counts.
    if (t.ready > this.time + 1e-6 || !t.on || !t.inside) return;
    this.tell(t, "OnTrigger");
    const wait = num(t, "wait", 1);
    if (t.label === "trigger_once" || wait < 0) t.on = false;
    else t.ready = this.time + Math.max(0.05, wait);
  }

  private press(t: Thing) {
    const m = t.mover!;
    if (m.locked) {
      this.say(t, `${this.name(t)} is locked`, "", "nothing");
      return this.tell(t, "OnUseLocked");
    }
    const toggles = (num(t, "spawnflags", 0) & 32) !== 0;
    if (toggles && (m.at > 0 || m.going)) return this.go(t, -1);
    if (m.at > 0 || m.going || t.ready > this.time) return this.say(t, `${this.name(t)} is not ready yet`, "It takes a moment before it can be pressed again.", "nothing");
    this.tell(t, "OnPressed");
    // Pressed for good.
    t.ready = m.wait < 0 ? Infinity : this.time + m.wait;
    this.go(t, 1, true);
  }

  // Time

  /** Lets time pass, moment by moment, so everything happens in the right order. */
  advance(by: number) {
    const end = this.time + by;
    for (let n = 0; n < 100000 && !this.stuck; n++) {
      const next = Math.min(end, this.nextMoment());
      this.pass(next - this.time);
      this.time = next;
      this.settle();
      if (next >= end) break;
    }
    this.time = end;
  }

  /** When something will happen by itself. */
  nextMoment(): number {
    let next = Math.min(Infinity, ...this.queue.map((q) => q.time));
    for (const t of this.live) {
      if (t.gone) continue;
      next = Math.min(next, t.next);
      if (t.inside && t.on && ZONES.test(t.label)) next = Math.min(next, t.ready);
      const m = t.mover;
      if (!m) continue;
      next = Math.min(next, m.backAt);
      if (m.going) next = Math.min(next, this.time + (m.going > 0 ? 1 - m.at : m.at) * m.takes);
    }
    return Math.max(this.time, next);
  }

  /** What is still to come, soonest first. */
  coming(): { time: number; text: string }[] {
    const out = this.queue.map((q) => {
      const to = this.things.get(q.to[0]);
      return { time: q.time, text: to ? `${this.name(to)} ${doing(doesWords(to.label, q.link.does))}` : q.link.does };
    });
    for (const t of this.things.values()) if (t.mover && t.mover.backAt < Infinity && !BUTTONS.test(t.label)) out.push({ time: t.mover.backAt, text: `${this.name(t)} closes` });
    return out.sort((a, b) => a.time - b.time);
  }

  /** Something is moving, so the picture changes. */
  get moving() {
    return this.live.some((t) => t.mover?.going);
  }

  private pass(by: number) {
    for (const t of this.live) {
      const m = t.mover;
      if (m?.going) m.at = m.takes ? Math.min(1, Math.max(0, m.at + (m.going * by) / m.takes)) : m.going > 0 ? 1 : 0;
    }
  }

  /** Everything that is due now, and what that sets off. */
  private settle() {
    for (let n = 0; ; n++) {
      if (n > MOST) {
        this.stuck = true;
        this.queue = [];
        this.log.push({ time: this.time, key: this.log.at(-1)?.key ?? 0, text: "This goes round and round without a pause", hint: "Two things keep setting each other off. Let one of them wait a moment. The game could hang on this.", kind: "nothing" });
        return;
      }
      const now = this.time + 1e-6;
      const due = this.queue.filter((q) => q.time <= now).sort((a, b) => a.time - b.time || a.turn - b.turn)[0];
      if (due) {
        this.queue.splice(this.queue.indexOf(due), 1);
        this.arrive(due);
        continue;
      }
      let did = false;
      for (const t of this.live) {
        if (t.gone) continue;
        const m = t.mover;
        if (m && m.going > 0 && m.at >= 1 - 1e-6) (did = true), this.opened(t, m);
        else if (m && m.going < 0 && m.at <= 1e-6) (did = true), this.shut(t, m);
        else if (m && m.backAt <= now) (did = true), this.go(t, -1);
        if (t.next <= now) {
          did = true;
          this.tell(t, "OnTimer");
          t.next = this.refire(t);
        }
        if (t.inside && t.on && ZONES.test(t.label) && t.ready <= now) (did = true), this.touch(t);
      }
      if (!did) return;
    }
  }

  private opened(t: Thing, m: Mover) {
    m.at = 1;
    m.going = 0;
    const button = BUTTONS.test(t.label);
    this.tell(t, button ? "OnIn" : "OnFullyOpen");
    if (!button) this.say(t, `${this.name(t)} is open`);
    if (m.wait >= 0) m.backAt = this.time + m.wait;
  }

  private shut(t: Thing, m: Mover) {
    m.at = 0;
    m.going = 0;
    const button = BUTTONS.test(t.label);
    this.tell(t, button ? "OnOut" : "OnFullyClosed");
    if (!button) this.say(t, `${this.name(t)} is shut`);
  }

  private go(t: Thing, way: -1 | 1, quiet = false) {
    const m = t.mover!;
    m.backAt = Infinity;
    if (way > 0 ? m.at >= 1 && !m.going : m.at <= 0 && !m.going) return;
    if (m.going === way) return;
    m.going = way;
    if (quiet || BUTTONS.test(t.label)) return;
    this.say(t, `${this.name(t)} starts to ${way > 0 ? "open" : "close"}`);
    this.tell(t, way > 0 ? "OnOpen" : "OnClose");
  }

  // Links

  private name(t: Thing) {
    return t.item.name || `The ${kindOf(t.label).name.toLowerCase()}`;
  }

  private say(t: Thing, text: string, hint = "", kind: Happening["kind"] = "did") {
    this.log.push({ time: this.time, key: t.item.key, text: text.charAt(0).toUpperCase() + text.slice(1), hint, kind });
  }

  /** Lets everything know that is linked to this. */
  private tell(t: Thing, when: string, value = "") {
    for (const link of this.wiring.from(t.item.key)) {
      if (link.when.toLowerCase() !== when.toLowerCase()) continue;
      const id = idOf(link);
      const used = this.used.get(id) ?? 0;
      if (link.times > 0 && used >= link.times) continue;
      this.used.set(id, used + 1);
      const player = /^!(activator|player|pvsplayer)$/i.test(link.to);
      const to = this.wiring.reached(link).map((i) => i.key);
      if (!to.length) {
        this.say(t, player ? `You ${doesWords("", link.does)}` : `Nothing is called ${link.to || "that"}`, player ? "Only the game can show that." : `Because ${whenSentence(t.item, link.when)}.`, player ? "game" : "nothing");
        continue;
      }
      this.queue.push({ time: this.time + link.wait, turn: this.turn++, link, to, value: link.value || value });
    }
  }

  private arrive({ link, to, value }: Waiting) {
    this.went.set(idOf(link), this.time);
    for (const key of to) {
      const t = this.things.get(key);
      if (t && !t.gone) this.act(t, link.does, value);
    }
  }

  /** Tells one thing to do something. */
  private act(t: Thing, does: string, value: string) {
    const what = does.toLowerCase();
    const say = (text: string, hint = "", kind: Happening["kind"] = "did") => this.say(t, `${this.name(t)} ${text}`, hint, kind);
    if (what === "kill" || what === "killhierarchy") {
      t.gone = true;
      return say("disappears");
    }
    const user = /^fireuser([1-4])$/.exec(what);
    if (user) return this.tell(t, `OnUser${user[1]}`);
    const m = t.mover;
    if (m && DOORS.test(t.label)) {
      if (what === "lock" || what === "unlock") {
        m.locked = what === "lock";
        return say(m.locked ? "is locked" : "is unlocked");
      }
      if (["open", "close", "toggle"].includes(what)) {
        const way = what === "open" ? 1 : what === "close" ? -1 : m.at > 0.5 || m.going > 0 ? -1 : 1;
        if (m.locked && way > 0) return say("is locked, so it stays shut", "", "nothing");
        return this.go(t, way);
      }
    }
    if (m && BUTTONS.test(t.label)) {
      if (what === "lock" || what === "unlock") {
        m.locked = what === "lock";
        return say(m.locked ? "is locked" : "is unlocked");
      }
      if (what === "press") return this.press(t);
    }
    if (LAMPS.test(t.label) && ["turnon", "turnoff", "toggle"].includes(what)) {
      t.on = what === "toggle" ? !t.on : what === "turnon";
      return say(t.on ? "turns on" : "turns off");
    }
    if (t.label === "ambient_generic" && ["playsound", "stopsound", "togglesound"].includes(what)) {
      const on = what === "togglesound" ? !t.on : what === "playsound";
      if (on && !t.values.get("message")) return say("does nothing", "It has no sound yet.", "nothing");
      t.on = on;
      return say(on ? "plays" : "stops", on ? t.values.get("message")! : "");
    }
    if (t.label === "game_text" && what === "display") return say(`shows “${t.values.get("message") ?? ""}”`);
    if (t.label === "game_text" && what === "settext") return void t.values.set("message", value);
    if (t.label === "math_counter" && this.count(t, what, value)) return;
    if (t.label === "logic_branch" && this.branch(t, what, value)) return;
    if (t.label === "logic_timer") {
      if (what === "firetimer" || what === "resettimer") {
        if (what === "firetimer") this.tell(t, "OnTimer");
        if (t.on) t.next = this.refire(t);
        return;
      }
      if (what === "refiretime") {
        t.values.set("refiretime", value);
        if (t.on) t.next = this.refire(t);
        return;
      }
    }
    if (t.label === "logic_relay" && what === "trigger") {
      if (!t.on || t.gone) return say("is switched off", "", "nothing");
      this.tell(t, "OnTrigger");
      if (num(t, "spawnflags", 0) & 1) t.gone = true;
      return;
    }
    const switches = ZONES.test(t.label) || ["logic_relay", "logic_timer", "math_counter", "func_brush"].includes(t.label);
    if (switches && ["enable", "disable", "toggle"].includes(what)) {
      t.on = what === "toggle" ? !t.on : what === "enable";
      if (t.label === "logic_timer") t.next = t.on ? this.refire(t) : Infinity;
      return say(t.label === "func_brush" ? (t.on ? "appears" : "disappears") : t.on ? "starts working" : "stops working");
    }
    // Once is enough to know.
    const id = `${t.item.key} ${what}`;
    if (this.told.has(id)) return;
    this.told.add(id);
    say(doing(doesWords(t.label, does)), "Only the game can show that.", "game");
  }

  private count(t: Thing, what: string, value: string): boolean {
    const by = Number(value) || 0;
    const now: Record<string, number> = { add: t.number + by, subtract: t.number - by, multiply: t.number * by, divide: by ? t.number / by : t.number, setvalue: by, setvaluenofire: by };
    if (!(what in now)) return false;
    if (!t.on) return this.say(t, `${this.name(t)} is switched off`, "", "nothing"), true;
    const [low, high] = [num(t, "min", 0), num(t, "max", 0)];
    const limits = low !== 0 || high !== 0;
    const before = t.number;
    t.number = limits ? Math.min(high, Math.max(low, now[what])) : now[what];
    this.say(t, `${this.name(t)} is at ${t.number}`);
    if (what === "setvaluenofire") return true;
    if (limits && now[what] >= high && before < high) this.tell(t, "OnHitMax");
    if (limits && now[what] <= low && before > low) this.tell(t, "OnHitMin");
    this.tell(t, "OutValue", String(t.number));
    return true;
  }

  private branch(t: Thing, what: string, value: string): boolean {
    if (!["test", "toggle", "toggletest", "setvalue", "setvaluetest"].includes(what)) return false;
    if (what.startsWith("toggle")) t.number = t.number ? 0 : 1;
    if (what.startsWith("setvalue")) t.number = Number(value) ? 1 : 0;
    if (!what.endsWith("test")) return true;
    this.say(t, `${this.name(t)} says ${t.number ? "yes" : "no"}`);
    this.tell(t, t.number ? "OnTrue" : "OnFalse", String(t.number));
    return true;
  }

  // For the picture

  /** Everything that is not where it starts. */
  poses(): Pose[] {
    const out: Pose[] = [];
    for (const { item, mover: m, gone, on, label } of this.things.values()) {
      const away = gone || (label === "func_brush" && !on);
      if (!away && (!m?.at || (!m.turn && m.by.every((n) => !n)))) continue;
      const at = m?.at ?? 0;
      out.push({ key: item.key, by: (m?.by ?? [0, 0, 0]).map((n) => n * at) as Vec3, turn: m?.turn ? { ...m.turn, angle: m.turn.angle * at } : null, gone: away });
    }
    return out;
  }

  /** What to write beside things: a lamp that is on, or a zone you stand in. */
  signs(): { key: number; text: string; good: boolean }[] {
    const out: { key: number; text: string; good: boolean }[] = [];
    for (const t of this.things.values()) {
      if (t.gone) continue;
      const linked = this.linked.has(t.item.key);
      if (LAMPS.test(t.label) && linked) out.push({ key: t.item.key, text: t.on ? "On" : "Off", good: t.on });
      else if (t.label === "ambient_generic" && t.on) out.push({ key: t.item.key, text: "Playing", good: true });
      else if (DOORS.test(t.label) && linked) out.push({ key: t.item.key, text: t.mover!.going > 0 ? "Opening" : t.mover!.going < 0 ? "Closing" : t.mover!.at ? "Open" : "Shut", good: t.mover!.at > 0 });
      else if (t.label === "math_counter") out.push({ key: t.item.key, text: String(t.number), good: t.number > 0 });
      else if (ZONES.test(t.label) && t.inside) out.push({ key: t.item.key, text: "You are in here", good: true });
    }
    return out;
  }

  /** Things you can click. */
  usable(): number[] {
    return [...this.things.keys()].filter((k) => this.use(k));
  }
}
