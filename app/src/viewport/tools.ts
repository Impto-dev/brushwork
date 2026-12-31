// What the left mouse button and the tool keys do. Every tool works the same way: it turns the
// mouse position into a command, shows what that command would do, and carries it out when you let go.
import * as THREE from "three";
import type { Command, FaceId } from "../commands";
import type { Vec3 } from "../map";
import type { Place, Values } from "../scripts";
import { hang, joinRooms, openingAt, WALL } from "./building";
import { about, alongLine, AXIS, mainAxis, onPlane, rectangle, rows, snapOn, snapTo, tidy, vec } from "./geometry";
import type { Pane } from "./layout";
import type { Hit, World } from "./world";
import { distanceToLine } from "./world";

export type ToolName =
  | ("select" | "move" | "rotate" | "scale" | "block" | "extrude" | "cut" | "entity")
  // Parts of a building, for beginners.
  | ("room" | "wall" | "door" | "window" | "stairs" | "ramp" | "paint" | "light" | "player")
  // One of the scripts. Which one is in the settings.
  | "script";

/** Things a key starts right where the mouse is. */
export type Act = "move" | "copy" | "rotate" | "scale" | "pull";

/** Tools that show what a click would do while you point. */
const AIMED: ToolName[] = ["door", "window", "paint", "light", "player", "entity"];
/** A soft lamp that fills a room. */
export const LAMP: [string, string][] = [
  ["_light", "255 217 160 300"],
  ["_fifty_percent_distance", "160"],
  ["_zero_percent_distance", "640"],
];
const ROOM_HEIGHT = 160;
const CLIMB = 64;

export interface ToolSettings {
  tool: ToolName;
  grid: number;
  snap: boolean;
  /** Clicks pick single sides instead of whole things. */
  faces: boolean;
  textureLock: boolean;
  material: string;
  /** `lift` is how far a prop reaches below its own origin. */
  entity: { class: string; values: [string, string][]; lift?: number };
  /** `version` goes up when its code changed. */
  script: { id: string; place: Place; values: Values; version: number } | null;
}

export interface Selection {
  keys: number[];
  faces: FaceId[];
}

export const NOTHING: Selection = { keys: [], faces: [] };

export interface At {
  pane: Pane;
  x: number;
  y: number;
}

/** What the tools need from the views. */
export interface Views {
  readonly world: World | null;
  ray(at: At): THREE.Ray;
  /** Where a point is on screen, or nothing when it is behind you. */
  project(pane: Pane, p: THREE.Vector3): [number, number] | null;
  /** Axis numbers a flat view shows: right, up and into the screen. */
  axes(pane: Pane): { right: number; up: number; depth: number } | null;
  /** Map units for one pixel, at a point. */
  scaleAt(pane: Pane, p: THREE.Vector3): number;
  /** Which way you look, in degrees around the up axis. */
  facing(): number;
  redraw(): void;
  preview(command: Command | null): void;
  commit(command: Command): void;
  /** A script has a spot now, or lost it. */
  onPin(pinned: boolean): void;
  onSelect(selection: Selection): void;
}

type Color = "x" | "y" | "z" | "main" | "face" | "leak";
export type Mark =
  | { kind: "line"; points: THREE.Vector3[]; color: Color; closed?: boolean; fill?: boolean; wide?: boolean }
  | { kind: "dot"; point: THREE.Vector3; color: Color; square?: boolean }
  | { kind: "text"; text: string; at: At; problem?: string }
  | { kind: "frame"; from: At; to: At };

/** What a click does right now. */
interface Aim {
  command: Command | null;
  label: string;
  problem?: string;
  marks: Mark[];
}

interface Action {
  name: string;
  /** Goes on without a held button. A click finishes it. */
  modal: boolean;
  axis: number | null;
  /** Digits typed for an exact amount. */
  typed: string;
  label: string;
  /** Shown in red under the label. */
  problem?: string;
  marks: Mark[];
  command(at: At, shift: boolean): Command | null;
  /** Called when it is finished. It can start a next step instead. */
  done?(at: At): Action | null;
}

const COLORS = ["x", "y", "z"] as const;
const REACH = 9;

export class Tools {
  settings: ToolSettings = { tool: "select", grid: 16, snap: true, faces: false, textureLock: true, material: "", entity: { class: "", values: [] }, script: null };
  selection: Selection = NOTHING;
  private action: Action | null = null;
  private press: { at: At; shift: boolean; moved: boolean } | null = null;
  private last: At | null = null;
  private lastCommand: Command | null = null;
  private hover: Hit | null = null;
  private aimed: Aim | null = null;
  /** Where a script will build. It waits there while you change its settings. */
  private pin: Vec3[] | null = null;
  /** How low and high new blocks from a flat view are. Follows what you last drew or selected. */
  private depth = [new THREE.Vector2(0, 64), new THREE.Vector2(0, 64), new THREE.Vector2(0, 64)];

  constructor(private views: Views) {}

  get busy() {
    return this.action !== null;
  }

  private get grid() {
    return this.settings.snap ? this.settings.grid : 0;
  }

  /** New settings from the buttons. Changing tool stops what you were doing. */
  set(settings: ToolSettings) {
    const other = settings.tool !== this.settings.tool || settings.script?.id !== this.settings.script?.id || settings.script?.place !== this.settings.script?.place;
    if (other) {
      this.cancel();
      this.unpin();
    }
    this.dropAim();
    this.settings = settings;
    this.hover = null;
    // These need no spot, so they show what they would do right away.
    if (other && settings.tool === "script" && settings.script?.place === "selection") this.hold([]);
    else if (this.pin && !this.action) this.hold(this.pin);
    this.views.redraw();
  }

  // Scripts

  private scriptAt(at: Vec3[]): Command {
    const { script, material } = this.settings;
    return { do: "script", script: script!.id, at, keys: this.selection.keys, values: script!.values, material };
  }

  private hold(at: Vec3[]) {
    if (!this.pin) this.views.onPin(true);
    this.pin = at;
    this.views.preview(this.scriptAt(at));
  }

  /** Lets go of the spot. Says whether there was one. */
  unpin(): boolean {
    if (!this.pin) return false;
    this.pin = null;
    this.views.onPin(false);
    this.views.preview(null);
    this.views.redraw();
    return true;
  }

  /** After something ended without a change. A script that works on what is selected goes on. */
  private settle() {
    if (this.pin && this.settings.script?.place === "selection") this.hold(this.pin);
    else if (!this.unpin()) this.views.preview(null);
  }

  /** Puts what the script shows in the map. */
  place() {
    if (!this.pin || this.action) return;
    const command = this.scriptAt(this.pin);
    this.pin = null;
    this.views.onPin(false);
    this.views.commit(command);
  }

  /** Whether this tool shows what a click would do while you point. */
  private get aims() {
    const { tool, script } = this.settings;
    return AIMED.includes(tool) || (tool === "script" && script?.place === "point");
  }

  /** Clicks pick things, as they do without a tool. */
  private get picks() {
    const { tool, script } = this.settings;
    return ["select", "move", "rotate", "scale"].includes(tool) || (tool === "script" && script?.place === "selection");
  }

  select(selection: Selection) {
    this.selection = selection;
    const box = this.views.world?.bounds(selection.keys);
    if (box && !box.isEmpty())
      for (let i = 0; i < 3; i++) {
        const [low, high] = [box.min.getComponent(i), box.max.getComponent(i)];
        if (high - low >= 1) this.depth[i].set(low, high);
      }
    // The map or the selection is different now, so what the script does may be too.
    if (this.pin && !this.action) this.hold(this.pin);
  }

  // Mouse

  down(at: At, shift: boolean) {
    this.last = at;
    if (this.action?.modal) return this.finish(at, shift);
    const action = this.start(at, shift);
    if (action) return this.begin(action, at, shift);
    this.press = { at, shift, moved: false };
  }

  move(at: At, shift: boolean) {
    this.last = at;
    if (this.action) return this.run(at, shift);
    const p = this.press;
    if (p) {
      if (p.moved || Math.hypot(at.x - p.at.x, at.y - p.at.y) < 4) return;
      p.moved = true;
      const drag = this.startDrag(p.at, p.shift);
      if (drag) {
        this.press = null;
        this.begin(drag, at, shift);
      }
      return;
    }
    if (this.pin) return;
    if (this.aims) {
      const old = this.aimed?.command ?? null;
      this.aimed = this.aim(at, shift);
      const now = this.aimed?.command ?? null;
      if (JSON.stringify(now) !== JSON.stringify(old)) this.views.preview(now);
      return this.views.redraw();
    }
    const before = this.hover;
    const wants = ["block", "extrude", "cut"].includes(this.settings.tool) || this.settings.faces;
    this.hover = wants && at.pane.id === "3d" ? (this.views.world?.pick(this.views.ray(at)) ?? null) : null;
    if (before || this.hover) this.views.redraw();
  }

  up(at: At, shift: boolean) {
    if (this.action && !this.action.modal) this.finish(at, shift);
    const p = this.press;
    this.press = null;
    // Placing something is always a click, even when the mouse slips.
    if (p && (!p.moved || this.aims)) this.click(at, shift);
  }

  leave() {
    if (!this.press) this.dropAim();
    if (this.hover) this.views.redraw();
    this.hover = null;
  }

  private dropAim() {
    if (this.aimed?.command) this.views.preview(null);
    if (this.aimed) this.views.redraw();
    this.aimed = null;
  }

  /** Stops without changing anything. Says whether there was something to stop. */
  cancel(): boolean {
    this.press = null;
    if (!this.action) return false;
    this.action = null;
    this.lastCommand = null;
    this.settle();
    this.views.redraw();
    return true;
  }

  // Keys

  /** Keys while something is going on: an axis, an exact number, done or stop. Says whether the key was used. */
  key(e: { code: string; key: string; shiftKey: boolean; ctrlKey: boolean }): boolean {
    const a = this.action;
    if (!a) {
      if (!this.pin || e.ctrlKey) return false;
      if (e.code === "Escape") return this.settings.script?.place !== "selection" && this.unpin();
      if (e.code !== "Enter" && e.code !== "NumpadEnter") return false;
      this.place();
      return true;
    }
    if (e.ctrlKey) return true;
    const axis = ["KeyX", "KeyY", "KeyZ"].indexOf(e.code);
    if (e.code === "Escape") return this.cancel();
    if (e.code === "Enter" || e.code === "NumpadEnter") this.finish(this.last!, false);
    else if (axis >= 0) a.axis = a.axis === axis ? null : axis;
    else if (e.code === "Backspace") a.typed = a.typed.slice(0, -1);
    else if (/^[0-9.]$/.test(e.key)) a.typed += e.key;
    else if (e.key === "-") a.typed = a.typed.startsWith("-") ? a.typed.slice(1) : `-${a.typed}`;
    if (this.action === a && this.last) this.run(this.last, e.shiftKey);
    return true;
  }

  /** Starts something where the mouse is. Says whether it could. */
  act(name: Act): boolean {
    const { keys } = this.selection;
    const at = this.last;
    if (!at || this.action) return false;
    this.dropAim();
    if (name === "pull") {
      const hit = at.pane.id === "3d" ? this.views.world?.pick(this.views.ray(at)) : null;
      if (hit && hit.side >= 0) this.begin({ ...this.pull(hit, at), modal: true }, at, false);
      return at.pane.id === "3d";
    }
    if (!keys.length) return false;
    const action =
      name === "rotate" ? this.turn(at, this.views.axes(at.pane)?.depth ?? 2) : name === "scale" ? this.grow(at) : this.slide(at, null, keys, name === "copy");
    this.begin({ ...action, modal: true }, at, false);
    return true;
  }

  // Running an action

  private begin(action: Action, at: At, shift: boolean) {
    this.action = action;
    this.lastCommand = null;
    this.hover = null;
    this.run(at, shift);
  }

  private run(at: At, shift: boolean) {
    const a = this.action!;
    a.marks = [];
    a.problem = undefined;
    this.lastCommand = a.command(at, shift);
    this.views.preview(this.lastCommand);
    this.views.redraw();
  }

  private finish(at: At, shift: boolean) {
    this.run(at, shift);
    const a = this.action!;
    const next = a.done?.(at);
    if (next) return this.begin(next, at, shift);
    const command = this.lastCommand;
    this.action = null;
    this.lastCommand = null;
    if (command?.do === "script") this.hold(command.at);
    else if (command) this.views.commit(command);
    else this.settle();
    this.views.redraw();
  }

  /** The typed amount, or the one from the mouse. */
  private amount(a: Action, mouse: number): number {
    const n = Number(a.typed);
    return a.typed && a.typed !== "-" && Number.isFinite(n) ? n : mouse;
  }

  // Choosing what to do

  private start(at: At, shift: boolean): Action | null {
    const { tool } = this.settings;
    if (["move", "rotate", "scale"].includes(tool)) {
      const handle = this.handleAt(at);
      if (!handle) return null;
      if (tool === "move") return this.slide(at, handle.axis, this.selection.keys, shift);
      if (tool === "rotate") return this.turn(at, handle.axis);
      return this.stretch(handle.axis, handle.end);
    }
    if (tool === "block") return this.drawBase(at);
    if (tool === "room") return this.drawRoom(at);
    if (tool === "wall") return this.drawWall(at);
    if (tool === "stairs" || tool === "ramp") return this.drawClimb(at, tool);
    if (tool === "cut") return this.drawCut(at);
    if (tool === "script" && (this.settings.script?.place === "line" || this.settings.script?.place === "area")) return this.drawSpan(at, this.settings.script.place);
    if (tool === "extrude") {
      const hit = at.pane.id === "3d" ? this.views.world?.pick(this.views.ray(at)) : null;
      return hit && hit.side >= 0 ? this.pull(hit, at) : null;
    }
    return null;
  }

  /** Dragging without a handle: move things in a flat view, or draw a frame to select. */
  private startDrag(at: At, shift: boolean): Action | null {
    const axes = this.views.axes(at.pane);
    if (!axes || !this.picks) return null;
    const item = this.itemAt(at);
    const world = this.views.world!;
    if (item !== null && this.selection.keys.includes(world.owner(item))) return this.slide(at, null, this.selection.keys, shift);
    const from = this.views.ray(at).origin;
    let found: number[] = [];
    return this.make("Select", (now, a) => {
      const to = this.views.ray(now).origin;
      const { right: i, up: j } = axes;
      const ends = (n: number): [number, number] => [Math.min(from.getComponent(n), to.getComponent(n)), Math.max(from.getComponent(n), to.getComponent(n))];
      const [[l, r], [b, t]] = [ends(i), ends(j)];
      found = world.inside(i, j, [l, b], [r, t]);
      a.label = `${found.length} inside`;
      a.marks.push({ kind: "frame", from: at, to: now });
      return null;
    }, () => {
      const keys = shift ? [...new Set([...this.selection.keys, ...found])] : found;
      this.views.onSelect({ keys, faces: [] });
      return null;
    });
  }

  private itemAt(at: At): number | null {
    const world = this.views.world;
    if (!world) return null;
    const ray = this.views.ray(at);
    const axes = this.views.axes(at.pane);
    if (!axes) return world.pick(ray)?.item ?? null;
    const reach = 6 * this.views.scaleAt(at.pane, ray.origin);
    return world.pickFlat(axes.right, axes.up, ray.origin.getComponent(axes.right), ray.origin.getComponent(axes.up), reach);
  }

  private click(at: At, shift: boolean) {
    const world = this.views.world;
    if (!world) return;
    if (this.aims) {
      const command = this.aim(at, shift)?.command;
      if (command?.do === "script") {
        this.aimed = null;
        return this.hold(command.at);
      }
      this.dropAim();
      return command ? this.views.commit(command) : undefined;
    }
    if (!this.picks && this.settings.tool !== "extrude") return;
    const { keys, faces } = this.selection;
    if (this.settings.faces && at.pane.id === "3d") {
      const hit = world.pick(this.views.ray(at));
      if (!hit || hit.side < 0) return shift ? undefined : this.views.onSelect(NOTHING);
      const face = { key: world.map.items[hit.item].key, side: hit.side };
      const same = (f: FaceId) => f.key === face.key && f.side === face.side;
      if (!shift) return this.views.onSelect({ keys: [], faces: [face] });
      return this.views.onSelect({ keys: [], faces: faces.some(same) ? faces.filter((f) => !same(f)) : [...faces, face] });
    }
    const item = this.itemAt(at);
    if (item === null) return shift ? undefined : this.views.onSelect(NOTHING);
    const key = world.owner(item);
    if (!shift) return this.views.onSelect({ keys: [key], faces: [] });
    this.views.onSelect({ keys: keys.includes(key) ? keys.filter((k) => k !== key) : [...keys, key], faces: [] });
  }

  /** What a click here would do, for the tools that place one thing at a time. */
  private aim(at: At, shift: boolean): Aim | null {
    const { tool, material } = this.settings;
    const world = this.views.world;
    if (!world) return null;
    if (tool === "light" || tool === "player") {
      const spot = this.standing(at);
      if (!spot) return { command: null, label: "Do this in the 3D or top view", marks: [] };
      for (const i of [0, 1]) spot.setComponent(i, snapTo(spot.getComponent(i), this.grid));
      if (tool === "player") {
        const values: [string, string][] = [["angles", `0 ${(snapTo(this.views.facing(), 45) + 360) % 360} 0`]];
        return { command: { do: "addEntity", class: "info_player_start", origin: vec(spot), values }, label: "Player start", marks: [] };
      }
      const lamp = hang(world, spot.clone().setZ(spot.z + 1));
      const marks: Mark[] = [{ kind: "line", points: [spot, lamp], color: "main" }];
      return { command: { do: "addEntity", class: "light", origin: vec(lamp), values: LAMP }, label: "Light", marks };
    }
    if (tool === "script") {
      const spot = this.standing(at);
      if (!spot) return { command: null, label: "Do this in the 3D or top view", marks: [] };
      for (const i of [0, 1]) spot.setComponent(i, snapTo(spot.getComponent(i), this.grid));
      return { command: this.scriptAt([vec(spot)]), label: "", marks: [{ kind: "dot", point: spot, color: "main" }] };
    }
    if (tool === "entity") return this.aimEntity(at);
    if (at.pane.id !== "3d") return { command: null, label: "Do this in the 3D view", marks: [] };
    const hit = world.pick(this.views.ray(at));
    if (!hit) return null;
    if (tool === "paint") {
      if (hit.side < 0) return null;
      const { key } = world.map.items[hit.item];
      const face = { key, side: hit.side };
      const marks: Mark[] = [{ kind: "line", points: world.outline(face), color: "face", closed: true }];
      const label = this.materialOf(hit) === material && !shift ? "Already has this texture" : shift ? "Whole block" : "";
      return { command: { do: "paint", faces: shift ? [] : [face], keys: shift ? [key] : [], material }, label, marks };
    }
    if (tool !== "door" && tool !== "window") return null;
    const name = tool === "door" ? "Doorway" : "Window";
    const place = openingAt(world, hit, tool, this.grid);
    const marks: Mark[] = place.corners.length ? [{ kind: "line", points: place.corners, color: "main", closed: true, wide: true, fill: true }] : [];
    if (place.problem || !place.hit) return { command: null, label: name, problem: place.problem, marks };
    const face = { key: world.map.items[place.hit.item].key, side: place.hit.side };
    return {
      command: { do: "opening", face, corners: place.corners.map(vec) },
      label: name,
      problem: place.outside ? "There is no room behind this wall. The map would leak." : undefined,
      marks,
    };
  }

  private aimEntity(at: At): Aim | null {
    const { entity } = this.settings;
    const spot = this.surface(at);
    if (!spot || !entity.class) return null;
    const point = this.snapSpot(spot);
    // Props and players stand on the surface. Other things float just off it, where you can see them.
    const floor = spot.normal.z > 0.7;
    const prop = entity.values.some(([k]) => k === "model");
    if (floor && prop) point.z += entity.lift ?? 0;
    else if (!prop && !(floor && entity.class.startsWith("info_player"))) point.addScaledVector(spot.normal, 16);
    const command: Command = { do: "addEntity", class: entity.class, origin: vec(point), values: entity.values };
    return { command, label: "", marks: [{ kind: "dot", point: this.snapSpot(spot), color: "main" }] };
  }

  // Finding places

  /** What is under the mouse: a side of a brush, or the ground. In flat views, a sheet facing you. */
  private surface(at: At): { point: THREE.Vector3; normal: THREE.Vector3; hit: Hit | null } | null {
    const ray = this.views.ray(at);
    const axes = this.views.axes(at.pane);
    if (axes) {
      const point = ray.origin.clone().setComponent(axes.depth, this.depth[axes.depth].x);
      return { point, normal: AXIS[axes.depth].clone(), hit: null };
    }
    const hit = this.views.world?.pick(ray) ?? null;
    if (hit) return { point: hit.point, normal: hit.normal, hit };
    const point = onPlane(ray, new THREE.Vector3(), AXIS[2]);
    return point && { point, normal: AXIS[2].clone(), hit: null };
  }

  /** The floor under the mouse. Pointing at a wall gives the floor below it. */
  private standing(at: At): THREE.Vector3 | null {
    const axes = this.views.axes(at.pane);
    if (axes && axes.depth !== 2) return null;
    const spot = this.surface(at);
    if (!spot || (!axes && spot.normal.z > 0.7)) return spot && spot.point;
    const from = axes ? spot.point.clone().setZ((this.depth[2].x + this.depth[2].y) / 2) : spot.point.clone().add(spot.normal);
    return this.views.world?.cast(from, AXIS[2].clone().negate())?.point ?? spot.point;
  }

  private snapSpot(s: { point: THREE.Vector3; normal: THREE.Vector3 }) {
    return snapOn(s.point, s.point, s.normal, this.grid);
  }

  // The tools

  private make(name: string, command: (at: At, a: Action, shift: boolean) => Command | null, done?: Action["done"]): Action {
    const a: Action = {
      name,
      modal: false,
      axis: null,
      typed: "",
      label: "",
      marks: [],
      command(at, shift) {
        return command(at, this, shift);
      },
      done,
    };
    return a;
  }

  private box(keys: number[]) {
    return this.views.world!.bounds(keys);
  }

  private pivot(keys: number[]) {
    const c = this.box(keys).getCenter(new THREE.Vector3());
    // A turn around a grid point keeps square things on the grid.
    return new THREE.Vector3(...c.toArray().map((n) => snapTo(n, this.grid)));
  }

  private hasBrushes(key: number) {
    const { items } = this.views.world!.map;
    const at = items.findIndex((i) => i.key === key);
    return items.some((i) => i.parent === at);
  }

  /** Move, or make a copy and move that. */
  private slide(start: At, axis: number | null, keys: number[], copy = false): Action {
    const box = this.box(keys);
    const middle = box.getCenter(new THREE.Vector3());
    // Brushes keep their corner on the grid. A single prop or light keeps its own position on it.
    const only = keys.length === 1 ? this.views.world!.item(keys[0]) : null;
    const corner = only?.kind === "entity" && only.origin && !only.sides && !this.hasBrushes(only.key) ? new THREE.Vector3(...only.origin) : box.min;
    const axes = this.views.axes(start.pane);
    const ray = this.views.ray(start);
    // Without a chosen axis, slide along the ground, or along a wall when you look at it straight on.
    const sheet = axes ? axes.depth : Math.abs(ray.direction.z) > 0.25 ? 2 : Math.abs(ray.direction.x) > Math.abs(ray.direction.y) ? 0 : 1;
    const from = onPlane(ray, middle, AXIS[sheet]);
    const a = this.make(copy ? "Copy" : "Move", (at, a) => {
      const now = this.views.ray(at);
      const by = new THREE.Vector3();
      if (a.axis !== null) {
        const [t0, t1] = [alongLine(ray, middle, AXIS[a.axis]), alongLine(now, middle, AXIS[a.axis])];
        if (t0 !== null && t1 !== null) by.setComponent(a.axis, t1 - t0);
      } else {
        const to = onPlane(now, middle, AXIS[sheet]);
        if (to && from) by.copy(to).sub(from).setComponent(sheet, 0);
      }
      for (let i = 0; i < 3; i++) {
        const low = corner.getComponent(i);
        const moves = a.axis === null ? i !== sheet : i === a.axis;
        by.setComponent(i, moves ? snapTo(low + by.getComponent(i), this.grid) - low : 0);
      }
      const typedAxis = a.axis ?? (sheet === 0 ? 1 : 0);
      if (a.typed) by.set(0, 0, 0).setComponent(typedAxis, this.amount(a, 0));
      a.label = vec(by).map((n, i) => (n ? `${"XYZ"[i]} ${Math.round(n * 100) / 100}` : "")).filter(Boolean).join("  ") || "0";
      if (a.axis !== null) a.marks.push(axisLine(middle, a.axis));
      if (copy) return { do: "duplicate", keys, by: vec(by) };
      return by.lengthSq() ? { do: "transform", keys, matrix: rows(new THREE.Matrix4().makeTranslation(by)), textureLock: this.settings.textureLock } : null;
    });
    a.axis = axis;
    return a;
  }

  private turn(start: At, axis: number): Action {
    const { keys } = this.selection;
    const pivot = this.pivot(keys);
    const angle = (at: At, axis: number) => {
      const p = onPlane(this.views.ray(at), pivot, AXIS[axis]);
      if (p && Math.abs(this.views.ray(at).direction.getComponent(axis)) > 0.15) {
        const [i, j] = [(axis + 1) % 3, (axis + 2) % 3];
        return Math.atan2(p.getComponent(j) - pivot.getComponent(j), p.getComponent(i) - pivot.getComponent(i));
      }
      // Seen from the side, go by how far the mouse moves.
      return at.x * 0.01;
    };
    const a = this.make("Turn", (at, a) => {
      const axis = a.axis ?? 2;
      let degrees = THREE.MathUtils.radToDeg(angle(at, axis) - angle(start, axis));
      degrees = ((((degrees + 180) % 360) + 360) % 360) - 180;
      degrees = this.amount(a, this.settings.snap ? snapTo(degrees, 15) : tidy(degrees));
      a.label = `${tidy(degrees)}°`;
      a.marks.push(ring(pivot, axis, this.views.scaleAt(at.pane, pivot) * 80), axisLine(pivot, axis));
      if (!degrees) return null;
      const m = about(pivot, new THREE.Matrix4().makeRotationAxis(AXIS[axis], THREE.MathUtils.degToRad(degrees)));
      return { do: "transform", keys, matrix: rows(m), textureLock: this.settings.textureLock };
    });
    a.axis = axis;
    return a;
  }

  /** Resize from the middle. */
  private grow(start: At): Action {
    const { keys } = this.selection;
    const middle = this.box(keys).getCenter(new THREE.Vector3());
    const away = (at: At) => {
      const [x, y] = this.views.project(at.pane, middle) ?? [at.pane.x + at.pane.w / 2, at.pane.y + at.pane.h / 2];
      return Math.max(4, Math.hypot(at.x - x, at.y - y));
    };
    return this.make("Resize", (at, a) => {
      const mouse = away(at) / away(start);
      const by = this.amount(a, this.settings.snap ? Math.max(0.25, snapTo(mouse, 0.25)) : tidy(mouse));
      a.label = `× ${tidy(by)}`;
      if (a.axis !== null) a.marks.push(axisLine(middle, a.axis));
      if (by === 1 || by <= 0) return null;
      const size = new THREE.Vector3(1, 1, 1);
      if (a.axis === null) size.setScalar(by);
      else size.setComponent(a.axis, by);
      const m = about(middle, new THREE.Matrix4().makeScale(size.x, size.y, size.z));
      return { do: "transform", keys, matrix: rows(m), textureLock: this.settings.textureLock };
    });
  }

  /** Drag one end of the box. The other end stays where it is. */
  private stretch(axis: number, end: 1 | -1): Action {
    const { keys } = this.selection;
    const box = this.box(keys);
    const [low, high] = [box.min.getComponent(axis), box.max.getComponent(axis)];
    const [fixed, moving] = end > 0 ? [low, high] : [high, low];
    const middle = box.getCenter(new THREE.Vector3());
    const a = this.make("Resize", (at, a) => {
      const line = middle.clone().setComponent(axis, 0);
      const t = alongLine(this.views.ray(at), line, AXIS[axis]);
      const least = this.grid || 1;
      let to = t === null ? moving : snapTo(t, this.grid);
      to = end > 0 ? Math.max(low + least, to) : Math.min(high - least, to);
      if (a.typed) to = fixed + end * Math.max(0.1, Math.abs(this.amount(a, 0)));
      a.label = `${"XYZ"[axis]} size ${tidy(Math.abs(to - fixed))}`;
      a.marks.push(axisLine(middle, axis));
      const by = (to - fixed) / (moving - fixed);
      if (!Number.isFinite(by) || Math.abs(by - 1) < 1e-9) return null;
      const size = new THREE.Vector3(1, 1, 1).setComponent(axis, by);
      const m = about(middle.clone().setComponent(axis, fixed), new THREE.Matrix4().makeScale(size.x, size.y, size.z));
      return { do: "transform", keys, matrix: rows(m), textureLock: this.settings.textureLock };
    });
    a.axis = axis;
    return a;
  }

  /** Pull or push one side. With Shift it becomes a new brush. */
  private pull(hit: Hit, start: At): Action {
    const world = this.views.world!;
    const face = { key: world.map.items[hit.item].key, side: hit.side };
    const outline = world.outline(face);
    const from = alongLine(this.views.ray(start), hit.point, hit.normal) ?? 0;
    const main = mainAxis(hit.normal);
    const straight = Math.abs(hit.normal.getComponent(main)) > 0.9999;
    return this.make("Pull", (at, a, shift) => {
      const t = alongLine(this.views.ray(at), hit.point, hit.normal);
      let by = t === null ? 0 : t - from;
      if (straight) {
        // Land on the grid, not a grid step away from a crooked start.
        const [place, way] = [hit.point.getComponent(main), Math.sign(hit.normal.getComponent(main))];
        by = (snapTo(place + by * way, this.grid) - place) * way;
      } else by = snapTo(by, this.grid);
      by = tidy(this.amount(a, by));
      a.label = `${shift ? "New block" : by < 0 ? "Push" : "Pull"} ${Math.abs(by)}`;
      const top = outline.map((p) => p.clone().addScaledVector(hit.normal, by));
      a.marks.push({ kind: "line", points: top, color: "main", closed: true, wide: true });
      a.marks.push({ kind: "line", points: [hit.point, hit.point.clone().addScaledVector(hit.normal, by)], color: "main", wide: true });
      if (!by) return null;
      return shift && by > 0 ? { do: "extrude", face, by } : { do: "pushFace", face, by };
    });
  }

  /** First step of a block: a rectangle on the ground, on a side, or in a flat view. */
  private drawBase(start: At): Action | null {
    const spot = this.surface(start);
    if (!spot) return null;
    const from = this.snapSpot(spot);
    const axes = this.views.axes(start.pane);
    const { hit, normal } = spot;
    let corners: THREE.Vector3[] = [];
    let to = from;
    const flat = (): Command | null => {
      const depth = this.depth[axes!.depth];
      const low = from.clone().setComponent(axes!.depth, depth.x);
      const high = to.clone().setComponent(axes!.depth, depth.y);
      return this.hasSize(corners) ? { do: "addBlock", low: vec(low), high: vec(high), material: this.settings.material } : null;
    };
    return this.make(
      "Draw",
      (at, a) => {
        const p = onPlane(this.views.ray(at), from, normal);
        if (p) to = snapOn(p, from, normal, this.grid);
        corners = rectangle(from, to, normal);
        const size = to.clone().sub(from).toArray().map((n) => tidy(Math.abs(n)));
        const main = axes?.depth ?? mainAxis(normal);
        a.label = size.filter((_, i) => i !== main).join(" × ");
        a.marks.push({ kind: "line", points: corners, color: "main", closed: true, fill: true, wide: true });
        return axes ? flat() : null;
      },
      (at) => (!axes && this.hasSize(corners) ? this.raise(at, hit, corners, to, normal) : null),
    );
  }

  /** Rooms stand next to the one you last used, whatever the mouse is over. */
  private get ground() {
    const boxes = this.views.world?.boxes() ?? [];
    const chosen = this.selection.keys.length ? this.box(this.selection.keys) : null;
    if (chosen && !chosen.isEmpty() && chosen.max.z - chosen.min.z >= 64 && boxes.some((b) => b.low[2] === chosen.min.z)) return chosen.min.z;
    return boxes.reduce((n, b) => Math.min(n, b.low[2]), boxes.length ? Infinity : 0);
  }

  private notHere(text: string) {
    return this.make(text, (_at, a) => {
      a.label = text;
      return null;
    });
  }

  /** The point of the ground under the mouse, on the grid. */
  private onGround(at: At, z: number): THREE.Vector3 | null {
    const p = onPlane(this.views.ray(at), new THREE.Vector3(0, 0, z), AXIS[2]);
    return p && new THREE.Vector3(snapTo(p.x, this.grid), snapTo(p.y, this.grid), z);
  }

  /** A whole room at once: drag its floor, then pick how high it is. */
  private drawRoom(start: At): Action | null {
    const axes = this.views.axes(start.pane);
    if (axes && axes.depth !== 2) return this.notHere("Do this in the 3D or top view");
    const { material } = this.settings;
    const z = this.ground;
    const from = this.onGround(start, z);
    if (!from) return null;
    const boxes = this.views.world?.boxes() ?? [];
    let to = from;
    const room = (a: Action, tall: number): Command | null => {
      const r = joinRooms(boxes, [Math.min(from.x, to.x), Math.min(from.y, to.y), z], [Math.max(from.x, to.x), Math.max(from.y, to.y), z + tall]);
      const [x, y] = [r.high[0] - r.low[0], r.high[1] - r.low[1]];
      const [corner, other] = [new THREE.Vector3(...r.low), new THREE.Vector3(r.high[0], r.high[1], z)];
      a.marks.push({ kind: "line", points: rectangle(corner, other, AXIS[2]), color: "main", closed: true, wide: true });
      a.label = `${tidy(x)} × ${tidy(y)}, ${tidy(tall)} tall`;
      if (Math.min(x, y) < 64 || tall < 64) {
        a.problem = "Make it bigger";
        return null;
      }
      if (r.overlaps) a.problem = "This is on top of something else";
      return { do: "room", low: r.low, high: r.high, wall: WALL, material };
    };
    return this.make(
      "Room",
      (at, a) => {
        to = this.onGround(at, z) ?? to;
        return room(a, ROOM_HEIGHT);
      },
      (at) => (axes || !this.lastCommand ? null : this.height(at, to, ROOM_HEIGHT, (a, tall) => room(a, tall))),
    );
  }

  /** A second step where the mouse sets how high something is. */
  private height(start: At, on: THREE.Vector3, tall: number, command: (a: Action, tall: number) => Command | null): Action {
    const from = alongLine(this.views.ray(start), on, AXIS[2]) ?? 0;
    const a = this.make("Height", (at, a) => {
      const t = alongLine(this.views.ray(at), on, AXIS[2]);
      const mouse = snapTo(tall + (t === null ? 0 : t - from), this.grid);
      const done = command(a, tidy(this.amount(a, Math.max(this.grid || 1, mouse))));
      if (done) a.label += ". Click when it is right";
      return done;
    });
    a.modal = true;
    return a;
  }

  /** A straight wall from the floor to the ceiling. */
  private drawWall(start: At): Action | null {
    const world = this.views.world;
    const spot = this.standing(start);
    if (!world || !spot) return spot ? null : this.notHere("Do this in the 3D or top view");
    const { z } = spot;
    const from = this.onGround(start, z) ?? spot;
    return this.make("Wall", (at, a) => {
      const to = this.onGround(at, z) ?? from;
      const i = Math.abs(to.x - from.x) >= Math.abs(to.y - from.y) ? 0 : 1;
      let [near, far] = [Math.min(from.getComponent(i), to.getComponent(i)), Math.max(from.getComponent(i), to.getComponent(i))];
      const side = from.getComponent(1 - i);
      const inWall = (along: number, up: number) => new THREE.Vector3().setComponent(i, along).setComponent(1 - i, side + WALL / 2).setZ(z + up);
      if (far - near >= 1) {
        // Close the last bit when it nearly reaches another wall.
        const reach = (along: number, way: number) => {
          const d = (world.cast(inWall(along - way, 8), AXIS[i].clone().multiplyScalar(way))?.distance ?? Infinity) - 1;
          return d <= 24 ? along + way * d : along;
        };
        [near, far] = [reach(near, -1), reach(far, 1)];
      }
      const tall = world.cast(inWall((near + far) / 2, 1), AXIS[2])?.distance;
      const low = inWall(near, 0).setComponent(1 - i, side);
      const high = inWall(far, tall === undefined ? 128 : tidy(tall + 1)).setComponent(1 - i, side + WALL);
      a.label = `${tidy(far - near)} long`;
      a.marks.push({ kind: "line", points: rectangle(low, high.clone().setZ(z), AXIS[2]), color: "main", closed: true, wide: true });
      return far - near < 8 ? null : { do: "addBlock", low: vec(low), high: vec(high), material: this.settings.material };
    });
  }

  /** Stairs or a ramp. You drag from the bottom to the top, then pick how high it goes. */
  private drawClimb(start: At, kind: "stairs" | "ramp"): Action | null {
    const spot = this.standing(start);
    if (!spot) return this.notHere("Do this in the 3D or top view");
    const { z } = spot;
    const from = this.onGround(start, z) ?? spot;
    let to = from;
    const climb = (a: Action, tall: number): Command | null => {
      const way = to.clone().sub(from);
      const axis = Math.abs(way.x) >= Math.abs(way.y) ? 0 : 1;
      const corners = rectangle(from, to, AXIS[2]);
      a.marks.push({ kind: "line", points: corners, color: "main", closed: true, wide: true });
      a.label = `${tidy(tall)} tall${kind === "stairs" ? `, ${Math.max(1, Math.round(tall / 8))} steps` : ""}`;
      if (!this.hasSize(corners) || tall <= 0) return null;
      const up = { axis, back: way.getComponent(axis) < 0 };
      return { do: kind, low: vec(from.clone().min(to)), high: vec(from.clone().max(to).setZ(z + tall)), up, material: this.settings.material };
    };
    return this.make(
      kind,
      (at, a) => {
        to = this.onGround(at, z) ?? to;
        const command = climb(a, CLIMB);
        const middle = from.clone().add(to).multiplyScalar(0.5);
        a.marks.push({ kind: "line", points: [from, to], color: "main" }, { kind: "dot", point: command ? to : middle, color: "main" });
        return command;
      },
      (at) => (this.views.axes(at.pane) || !this.lastCommand ? null : this.height(at, to, CLIMB, climb)),
    );
  }

  /** A line or a rectangle on the floor, for a script. */
  private drawSpan(start: At, place: "line" | "area"): Action | null {
    const spot = this.standing(start);
    if (!spot) return this.notHere("Do this in the 3D or top view");
    const { z } = spot;
    const from = this.onGround(start, z) ?? spot;
    return this.make("Script", (at, a) => {
      const to = this.onGround(at, z) ?? from;
      const [x, y] = [Math.abs(to.x - from.x), Math.abs(to.y - from.y)];
      const points = place === "line" ? [from, to] : rectangle(from, to, AXIS[2]);
      a.label = place === "line" ? `${tidy(Math.hypot(x, y))} long` : `${tidy(x)} × ${tidy(y)}`;
      a.marks.push({ kind: "line", points, color: "main", closed: place === "area", wide: true });
      const enough = place === "line" ? Math.hypot(x, y) >= 1 : Math.min(x, y) >= 1;
      return enough ? this.scriptAt([vec(from), vec(to)]) : null;
    });
  }

  private hasSize(corners: THREE.Vector3[]) {
    return corners.length === 4 && corners[0].distanceTo(corners[1]) > 0.01 && corners[0].distanceTo(corners[3]) > 0.01;
  }

  /** Second step: how tall, or how deep. */
  private raise(start: At, hit: Hit | null, corners: THREE.Vector3[], on: THREE.Vector3, normal: THREE.Vector3): Action {
    const { material } = this.settings;
    const world = this.views.world!;
    const from = alongLine(this.views.ray(start), on, normal) ?? 0;
    const face = hit && hit.side >= 0 ? { key: world.map.items[hit.item].key, side: hit.side } : null;
    const own = face && this.materialOf(hit!);
    const a = this.make("Raise", (at, a) => {
      const t = alongLine(this.views.ray(at), on, normal);
      const by = tidy(this.amount(a, snapTo(t === null ? 0 : t - from, this.grid)));
      a.label = face && by < 0 ? `Hole ${-by} deep` : `${Math.abs(by)} tall`;
      const top = corners.map((p) => p.clone().addScaledVector(normal, by));
      a.marks.push({ kind: "line", points: corners, color: "main", closed: true }, { kind: "line", points: top, color: "main", closed: true, wide: true });
      corners.forEach((c, i) => a.marks.push({ kind: "line", points: [c, top[i]], color: "main" }));
      if (!by) return null;
      // Holes look like the wall they are in.
      if (face) return { do: "drawOnFace", face, corners: corners.map(vec), by, material: by < 0 ? own! : material };
      return { do: "addBlock", low: vec(corners[0]), high: vec(top[2]), material };
    });
    a.modal = true;
    return a;
  }

  private materialOf(hit: Hit): string {
    const { faces, batches, materials } = this.views.world!.map;
    for (let f = 0; f < faces.length; f += 4)
      if (faces[f] === hit.item && faces[f + 3] === hit.side) return materials[batches.find((b) => faces[f + 1] < b.start + b.count)!.material];
    return this.settings.material;
  }

  /** Draw a line across something to cut it in two. */
  private drawCut(start: At): Action | null {
    const world = this.views.world;
    if (!world) return null;
    const axes = this.views.axes(start.pane);
    const spot = this.surface(start);
    const item = this.itemAt(start);
    let keys = this.selection.keys.length ? this.selection.keys : item === null ? [] : [world.owner(item)];
    const search = !keys.length;
    if (!spot || (!axes && !spot.hit)) return null;
    const from = this.snapSpot(spot);
    return this.make("Cut", (at, a) => {
      const p = onPlane(this.views.ray(at), from, spot.normal);
      const to = p ? snapOn(p, from, spot.normal, this.grid) : from;
      a.marks.push({ kind: "line", points: [from, to], color: "main", wide: true }, { kind: "dot", point: from, color: "main" }, { kind: "dot", point: to, color: "main" });
      const way = to.clone().sub(from);
      // A line usually starts outside a block, so look for the first one it crosses.
      if (search) {
        const steps = Math.min(60, Math.ceil(Math.hypot(at.x - start.x, at.y - start.y) / 5));
        keys = [];
        for (let i = 0; i <= steps && !keys.length; i++) {
          const t = steps ? i / steps : 0;
          const found = this.itemAt({ pane: start.pane, x: start.x + (at.x - start.x) * t, y: start.y + (at.y - start.y) * t });
          if (found !== null) keys = [world.owner(found)];
        }
      }
      a.label = keys.length ? "Cut" : "Draw across a block";
      if (!keys.length) return null;
      return way.length() < 0.01 ? null : { do: "cut", keys, point: vec(from), normal: vec(way.cross(spot.normal).normalize()) };
    });
  }

  // Handles

  private get gizmo() {
    const { tool, faces } = this.settings;
    const { keys } = this.selection;
    if (faces || !keys.length || !this.views.world || !["move", "rotate", "scale"].includes(tool)) return null;
    const box = this.box(keys);
    return box.isEmpty() ? null : { box, middle: box.getCenter(new THREE.Vector3()), tool };
  }

  /** The handles in one view. A handle that points straight at you is left out. */
  private handles(pane: Pane): { axis: number; end: 1 | -1; points: THREE.Vector3[]; tip: THREE.Vector3 | null }[] {
    const g = this.gizmo;
    if (!g) return [];
    const depth = this.views.axes(pane)?.depth;
    const size = this.views.scaleAt(pane, g.middle) * 80;
    const all = [0, 1, 2];
    if (g.tool === "rotate") {
      const pivot = this.pivot(this.selection.keys);
      return all.filter((i) => depth === undefined || i === depth).map((axis) => ({ axis, end: 1, points: (ring(pivot, axis, size) as { points: THREE.Vector3[] }).points, tip: null }));
    }
    const shown = all.filter((i) => i !== depth);
    if (g.tool === "move")
      return shown.map((axis) => {
        const tip = g.middle.clone().addScaledVector(AXIS[axis], size);
        return { axis, end: 1, points: [g.middle, tip], tip };
      });
    const thick = shown.filter((i) => g.box.max.getComponent(i) - g.box.min.getComponent(i) > 0.01);
    return thick.flatMap((axis) =>
      ([1, -1] as const).map((end) => {
        const tip = g.middle.clone().setComponent(axis, (end > 0 ? g.box.max : g.box.min).getComponent(axis) + end * size * 0.12);
        return { axis, end, points: [tip, tip], tip };
      }),
    );
  }

  private handleAt(at: At) {
    let best = null;
    let near = REACH;
    for (const h of this.handles(at.pane)) {
      const points = h.points.map((p) => this.views.project(at.pane, p));
      for (let i = 1; i < points.length; i++) {
        const [a, b] = [points[i - 1], points[i]];
        if (!a || !b) continue;
        const d = distanceToLine(at.x, at.y, ...a, ...b);
        if (d < near) {
          near = d;
          best = h;
        }
      }
    }
    return best;
  }

  /** Everything to draw on top of one view. */
  marks(pane: Pane): Mark[] {
    const a = this.action;
    if (a) {
      const here = this.last && this.last.pane.id === pane.id;
      return [...a.marks, ...(here ? [{ kind: "text", text: a.typed ? `${a.label}  (typed)` : a.label, at: this.last!, problem: a.problem } as const] : [])];
    }
    const out: Mark[] = this.handles(pane).flatMap((h): Mark[] => {
      const color = COLORS[h.axis];
      const line: Mark = { kind: "line", points: h.points, color, wide: true };
      return h.tip ? [line, { kind: "dot", point: h.tip, color, square: this.settings.tool === "scale" }] : [line];
    });
    const { hover, settings, aimed, pin } = this;
    if (pin?.length) {
      const points = pin.map((p) => new THREE.Vector3(...p));
      if (points.length > 1) out.push({ kind: "line", points: settings.script?.place === "area" ? rectangle(points[0], points[1], AXIS[2]) : points, color: "main", closed: settings.script?.place === "area" });
      else out.push({ kind: "dot", point: points[0], color: "main" });
    }
    if (aimed) {
      out.push(...aimed.marks);
      if (this.last?.pane.id === pane.id && (aimed.label || aimed.problem)) out.push({ kind: "text", text: aimed.label, at: this.last, problem: aimed.problem });
    }
    if (hover && pane.id === "3d") {
      const { tool } = settings;
      const item = this.views.world!.map.items[hover.item];
      if (hover.side >= 0 && item && (tool === "extrude" || settings.faces || tool === "block"))
        out.push({ kind: "line", points: this.views.world!.outline({ key: item.key, side: hover.side }), color: "face", closed: true, fill: tool === "extrude" });
      if (tool === "block" || tool === "cut") out.push({ kind: "dot", point: this.snapSpot(hover), color: "main" });
    }
    return out;
  }
}

function ring(middle: THREE.Vector3, axis: number, size: number): Mark {
  const [u, v] = [AXIS[(axis + 1) % 3], AXIS[(axis + 2) % 3]];
  const points = Array.from({ length: 49 }, (_, i) => {
    const t = (i / 48) * Math.PI * 2;
    return middle.clone().addScaledVector(u, Math.cos(t) * size).addScaledVector(v, Math.sin(t) * size);
  });
  return { kind: "line", points, color: COLORS[axis], wide: true };
}

const axisLine = (p: THREE.Vector3, axis: number): Mark => ({
  kind: "line",
  points: [p.clone().addScaledVector(AXIS[axis], -4096), p.clone().addScaledVector(AXIS[axis], 4096)],
  color: COLORS[axis],
});

