// What the left mouse button and the tool keys do. Every tool works the same way: it turns the
// mouse position into a command, shows what that command would do, and carries it out when you let go.
import * as THREE from "three";
import type { Command, FaceId } from "../commands";
import type { Vec3 } from "../map";
import type { Fitting } from "../PartsPanel";
import { choices, fitTo, shapeOf, type Sheet } from "../parts";
import type { Place, Values } from "../scripts";
import { hang, joinRooms, openingAt, WALL } from "./building";
import { about, alongLine, AXIS, mainAxis, onPlane, rectangle, rows, snapOn, snapTo, tidy, vec } from "./geometry";
import { bend, between, HOW_NAMES, howOf, LAND, LAND_SIZES, MOST_DABS, type LandSettings } from "./land";
import type { Pane } from "./layout";
import { BRUSH, MOST_PAINTED, PLACING, SIZES, roomFor, spread, stand, type Box, type Brush, type PropPlacing, type Spread } from "./props";
import { lineUp, meeting, SNAP, type SnapTo, type Spot } from "./snap";
import { bow } from "./wires";
import type { Hit, World } from "./world";
import { distanceToLine } from "./world";

export type ToolName =
  | ("select" | "move" | "rotate" | "scale" | "block" | "extrude" | "cut" | "entity")
  // Parts of a building, for beginners.
  | ("room" | "wall" | "door" | "window" | "stairs" | "ramp" | "paint" | "light" | "player")
  // Puts part of a texture on a side.
  | "part"
  // Paints with many props.
  | "brush"
  // Makes, shapes and paints land.
  | "terrain"
  // Lets one thing set off another.
  | "link"
  // One of the scripts. Which one is in the settings.
  | "script";

/** Things a key starts right where the mouse is. */
export type Act = "move" | "copy" | "rotate" | "scale" | "pull" | "place";

/** Tools that show what a click would do while you point. */
const AIMED: ToolName[] = ["door", "window", "paint", "part", "light", "player", "entity"];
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
  snapTo: SnapTo;
  /** Clicks pick single sides instead of whole things. */
  faces: boolean;
  textureLock: boolean;
  material: string;
  /** `box` is around the model of a prop. */
  entity: { class: string; values: [string, string][]; box?: Box };
  placing: PropPlacing;
  brush: Brush;
  land: LandSettings;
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
  /** Ctrl is down: snapping is the other way round. */
  other?: boolean;
}

/** Moving something from one point to another. */
export interface Placing {
  from: Vec3;
  /** Nothing while you still pick the first point. */
  to: Vec3 | null;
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
  onPlacing(placing: Placing | null): void;
  /** The parts of a texture. Undefined while they load, and then the tools are asked again. */
  sheet(material: string): Sheet | null | undefined;
  /** Scrolling asks for another prop like this one. */
  onNext(by: number): void;
  onBrush(some: Partial<Brush>): void;
  onLand(some: Partial<LandSettings>): void;
  /** The terrain you worked on last. */
  onLandKey(key: number): void;
  /** How many points the path you are drawing has. */
  onLine(points: number): void;
  /** The terrain as it looks now, with the change you are making. */
  ground(from: THREE.Vector3, way: THREE.Vector3): Hit | null;
  /** What the middle of the 3D view shows. */
  ahead(): THREE.Vector3;
  /** Moves the view so this fills it. */
  fill(box: THREE.Box3): void;
  onFitting(fitting: Fitting | null): void;
  /** You dragged from one thing to another. The numbers are where on screen you let go. */
  onLink(from: number, to: number, x: number, y: number): void;
}

type Color = "x" | "y" | "z" | "main" | "face" | "leak" | "snap" | "before" | Wired;
/** Lines between things: one that works, one you picked, one with a problem and one that just went off. */
type Wired = "plain" | "picked" | "bad" | "went" | "to";
export type Mark =
  | { kind: "line"; points: THREE.Vector3[]; color: Color; closed?: boolean; fill?: boolean; wide?: boolean; dash?: boolean }
  | { kind: "dot"; point: THREE.Vector3; color: Color; square?: boolean }
  | { kind: "text"; text: string; at: At; problem?: string }
  /** Words beside something in the map. */
  | { kind: "label"; text: string; point: THREE.Vector3; color: Color }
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
  /** It also goes on while the mouse stands still. */
  steady?: boolean;
  /** Finishing it does not change the map yet. */
  keep?: boolean;
  /** Called when it is stopped halfway. */
  stop?(): void;
  /** Called when it is finished. It can start a next step instead. */
  done?(at: At): Action | null;
}

/** A spot of what you move, and where it was on screen when you took hold. */
type Held = Spot & { x: number; y: number };

const COLORS = ["x", "y", "z"] as const;
const REACH = 9;
const NONE = new Set<number>();
/** Milliseconds between two dabs of a brush that is held still. */
const HOLD = 120;
/** The edge of the map, with room for a wall. */
const FAR = 16352;
const NO_LINE = { points: [] as Vec3[], lifts: [] as number[], normal: [0, 0, 1] as Vec3 };

export class Tools {
  settings: ToolSettings = { tool: "select", grid: 16, snap: true, snapTo: SNAP, faces: false, textureLock: true, material: "", entity: { class: "", values: [] }, placing: PLACING, brush: BRUSH, land: LAND, script: null };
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

  /** The spot the mouse clicked onto. */
  private caught: THREE.Vector3 | null = null;
  /** Where point to point goes when it was typed. */
  private exact: Vec3 | null = null;
  private placing = false;
  /** The mouse is in the views. */
  private over = false;
  /** Which part of the texture the scroll wheel picked, for one side. */
  private part = { face: "", at: 0, of: 0 };
  /** How far a new prop is turned: standing free, and with its back to a wall. */
  private turned = { free: 0, wall: 0 };
  /** The prop you are placing has its back to a wall. */
  private against = false;
  /** Makes each prop a bit different. */
  private chance = 0;
  /** The path you are drawing, and how far each point is above the ground. */
  private line: { points: Vec3[]; lifts: number[]; normal: Vec3 } = NO_LINE;
  /** Where that line runs. */
  private track: THREE.Vector3[] = [];
  /** Where new land will be. */
  private middle: Vec3 | null = null;

  constructor(private views: Views) {}

  get busy() {
    return this.action !== null;
  }

  private get grid() {
    return this.snaps && this.settings.snapTo.grid ? this.settings.grid : 0;
  }

  private get snaps() {
    return this.settings.snap !== !!this.last?.other;
  }

  /** New settings from the buttons. Changing tool stops what you were doing. */
  set(settings: ToolSettings) {
    const other = settings.tool !== this.settings.tool || settings.script?.id !== this.settings.script?.id || settings.script?.place !== this.settings.script?.place || (settings.tool === "terrain" && settings.land.part !== this.settings.land.part);
    const changed = settings.land !== this.settings.land;
    if (other) {
      this.dropLand();
      this.cancel();
      this.unpin();
      this.turned = { free: 0, wall: 0 };
    }
    this.dropAim();
    this.settings = settings;
    this.hover = null;
    // These need no spot, so they show what they would do right away.
    if (other && settings.tool === "script" && settings.script?.place === "selection") this.hold([]);
    else if (this.pin && !this.action) this.hold(this.pin);
    if (other && settings.tool === "terrain" && settings.land.part === "new") this.startLand();
    else if (changed) this.showLand();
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
    else if (this.landCommand()) this.showLand();
    else if (!this.unpin()) this.views.preview(null);
  }

  /** Puts what the script shows in the map, or the land or path you are making. */
  place() {
    const land = this.action ? null : this.landCommand();
    if (land) {
      this.forgetLand();
      return this.views.commit(land);
    }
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
    return ["select", "move", "rotate", "scale", "link"].includes(tool) || (tool === "script" && script?.place === "selection");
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
    if (this.settings.tool === "terrain" && this.settings.land.part === "new" && !this.middle) this.startLand();
    else if (!this.action) this.showLand();
  }

  // Mouse

  down(at: At, shift: boolean) {
    this.last = at;
    this.caught = null;
    if (this.action?.modal) return this.finish(at, shift);
    const action = this.start(at, shift);
    if (action) return this.begin(action, at, shift);
    this.press = { at, shift, moved: false };
  }

  move(at: At, shift: boolean) {
    this.last = at;
    this.over = true;
    this.caught = null;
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
    if (this.settings.tool === "brush" || this.settings.tool === "terrain") return this.views.redraw();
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
    this.over = false;
    if (!this.press) this.dropAim();
    if (this.hover) this.views.redraw();
    this.hover = null;
  }

  private dropAim() {
    if (this.aimed?.command) this.views.preview(null);
    if (this.settings.tool === "part") this.views.onFitting(null);
    if (this.aimed) this.views.redraw();
    this.aimed = null;
  }

  /** Stops without changing anything. Says whether there was something to stop. */
  cancel(): boolean {
    this.press = null;
    if (!this.action) return false;
    this.action.stop?.();
    this.action = null;
    this.lastCommand = null;
    this.stopPlacing();
    this.settle();
    this.views.redraw();
    return true;
  }

  // Keys

  /** Keys while something is going on: an axis, an exact number, done or stop. Says whether the key was used. */
  key(e: { code: string; key: string; shiftKey: boolean; ctrlKey: boolean }): boolean {
    const a = this.action;
    if (!a) {
      if (["ArrowLeft", "ArrowRight"].includes(e.code) && this.scroll(e.code === "ArrowLeft" ? -1 : 1, e.shiftKey)) return true;
      if (this.settings.tool === "terrain" && !e.ctrlKey && this.landKey(e.code)) return true;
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

  /** The next part of a texture, another turn, or a bigger brush. Says whether the wheel did something. */
  scroll(by: number, shift = false): boolean {
    const { tool, entity, brush, land } = this.settings;
    if (tool === "brush" && this.last?.pane.id === "3d") {
      const size = Math.round(brush.size * (by < 0 ? 1.15 : 1 / 1.15));
      this.views.onBrush({ size: Math.min(SIZES[1], Math.max(SIZES[0], size)) });
      return true;
    }
    if (tool === "terrain" && this.last?.pane.id === "3d" && (land.part === "shape" || land.part === "paint")) {
      const size = Math.round(land.size * (by < 0 ? 1.15 : 1 / 1.15));
      this.views.onLand({ size: Math.min(LAND_SIZES[1], Math.max(LAND_SIZES[0], size)) });
      return true;
    }
    if (tool === "entity" && entity.box && this.aimed && this.last && !this.action) {
      if (shift) this.views.onNext(by);
      else if (this.against) this.turned.wall = (this.turned.wall + by * 90) % 360;
      else this.turned.free = (this.turned.free + by * (this.snaps ? this.settings.snapTo.turn : 5)) % 360;
      if (!shift) this.aimAgain();
      return true;
    }
    if (this.settings.tool !== "part" || !this.aimed || !this.last || this.part.of < 2) return false;
    this.part.at = (this.part.at + by + this.part.of) % this.part.of;
    this.aimAgain();
    return true;
  }

  /** What it shows depends on something that is different now. */
  aimAgain() {
    if (this.aimed && this.last && !this.action) this.move(this.last, false);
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
    if (name === "place") {
      const item = keys.length ? null : this.itemAt(at);
      const from = item === null ? keys : [this.views.world!.owner(item)];
      if (!from.length || !this.views.world?.spots.of(this.views.world.members(from)).length) return false;
      if (item !== null) this.views.onSelect({ keys: from, faces: [] });
      this.begin(this.pickPoint(from), at, false);
      return true;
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
    if (!action.steady) return;
    const timer = setInterval(() => (this.action === action ? this.run(this.last ?? at, shift) : clearInterval(timer)), HOLD);
  }

  private run(at: At, shift: boolean) {
    const a = this.action!;
    a.marks = [];
    a.problem = undefined;
    this.caught = null;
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
    this.stopPlacing();
    if (a.keep) this.showLand();
    else if (command?.do === "script") this.hold(command.at);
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
    if (tool === "brush") return shift ? this.rubOut(at) : this.paintProps(at);
    if (tool === "terrain") return this.settings.land.part === "new" ? this.moveLand(at) : this.settings.land.part === "path" ? this.drawPath(at, shift) : this.sculpt(at, shift);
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
    if (this.settings.tool === "link") return this.drawLink(at);
    if (!this.picks || !this.views.world || (!axes && this.settings.tool !== "move")) return null;
    const item = this.itemAt(at);
    const { world } = this.views;
    if (item !== null && this.selection.keys.includes(world.owner(item))) return this.slide(at, null, this.selection.keys, shift);
    if (!axes) return null;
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

  /** From one thing to another. What it does is picked after that. */
  private drawLink(start: At): Action | null {
    const { world } = this.views;
    const item = this.itemAt(start);
    if (item === null || !world) return null;
    const from = world.owner(item);
    let to: number | null = null;
    return this.make("Link", (now, a) => {
      const on = this.itemAt(now);
      to = on === null || world.owner(on) === from ? null : world.owner(on);
      const first = world.middle(from)!;
      const ray = this.views.ray(now);
      const end = (to !== null && world.middle(to)) || ray.at(this.views.axes(now.pane) ? 0 : first.distanceTo(ray.origin), new THREE.Vector3());
      a.label = to === null ? "Let go on what it should set off" : "Let go here";
      a.marks.push({ kind: "line", points: bow(first, end), color: "picked", dash: true, wide: true }, { kind: "dot", point: first, color: "picked" });
      if (to !== null) a.marks.push({ kind: "dot", point: end, color: "picked" });
      return null;
    }, (at) => {
      if (to !== null) this.views.onLink(from, to, at.x, at.y);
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

  thingAt(at: At): number | null {
    const item = this.itemAt(at);
    return item === null ? null : this.views.world!.owner(item);
  }

  /** The select tool leaves drags on what is selected free in the 3D view. */
  isPicked(at: At): boolean {
    const { tool, faces } = this.settings;
    if (tool !== "select" || faces || !this.selection.keys.length) return false;
    const key = this.thingAt(at);
    return key !== null && this.selection.keys.includes(key);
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
      this.chance = Math.random() * 2 - 1;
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
    if (tool === "part") return this.aimPart(hit, at, shift);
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

  private aimPart(hit: Hit, at: At, mirror: boolean): Aim | null {
    this.views.onFitting(null);
    if (hit.side < 0) return null;
    const world = this.views.world!;
    const face = { key: world.map.items[hit.item].key, side: hit.side };
    const corners = world.outline(face);
    const marks: Mark[] = [{ kind: "line", points: corners, color: "face", closed: true }];
    const sheet = this.views.sheet(this.materialOf(hit));
    if (!sheet) return { command: null, label: sheet === null ? "Your game does not have this texture" : "Loading its picture", marks };
    const shape = shapeOf(corners, hit.normal);
    const list = choices(sheet, shape);
    const name = `${face.key} ${face.side}`;
    if (this.part.face !== name || this.part.of !== list.length) this.part = { face: name, at: 0, of: list.length };
    this.views.onFitting({ sheet, list, at: this.part.at, x: at.x, y: at.y });
    return { command: fitTo([face], list[this.part.at], sheet, shape, mirror), label: "", marks };
  }

  private aimEntity(at: At): Aim | null {
    const { entity } = this.settings;
    const spot = this.surface(at);
    if (!spot || !entity.class) return null;
    const on = this.snapSpot(spot, at);
    if (entity.box) return this.aimProp({ ...spot, point: on }, entity.box);
    const point = on.clone();
    // Players stand on the surface. Other things float just off it, where you can see them.
    if (!entity.values.some(([k]) => k === "model") && !(spot.normal.z > 0.7 && entity.class.startsWith("info_player"))) point.addScaledVector(spot.normal, 16);
    const command: Command = { do: "addEntity", class: entity.class, origin: vec(point), values: entity.values };
    return { command, label: "", marks: [{ kind: "dot", point: on, color: "main" }] };
  }

  private aimProp(spot: { point: THREE.Vector3; normal: THREE.Vector3; hit: Hit | null }, box: Box): Aim {
    const { entity, placing } = this.settings;
    const free = this.turned.free + (placing.vary ? this.chance * 25 : 0);
    const s = stand(this.views.world!, box, spot, placing, { free, wall: this.turned.wall + (placing.vary ? this.chance * 3 : 0) });
    this.against = s.against;
    const values = entity.values.map(([k, v]): [string, string] => [k, k === "angles" ? s.angles.join(" ") : v]);
    const marks: Mark[] = [{ kind: "dot", point: spot.point, color: "main" }];
    if (s.drop) marks.push({ kind: "line", points: s.drop, color: "snap", dash: true });
    return { command: { do: "addEntity", class: entity.class, origin: vec(s.origin), values }, label: s.label, marks };
  }

  // The prop brush

  /** The spot under the brush. It works on blocks and terrain, not on other props. */
  private ground3d(at: At): Hit | null {
    if (at.pane.id !== "3d") return null;
    const ray = this.views.ray(at);
    return this.views.world?.cast(ray.origin, ray.direction) ?? null;
  }

  private circle({ point, normal }: Hit, size = this.settings.brush.size): Extract<Mark, { kind: "line" }> {
    const turn = new THREE.Quaternion().setFromUnitVectors(AXIS[2], normal);
    const radius = size / 2;
    const points = Array.from({ length: 48 }, (_, i) => {
      const t = (i / 48) * Math.PI * 2;
      return new THREE.Vector3(Math.cos(t) * radius, Math.sin(t) * radius, 1).applyQuaternion(turn).add(point);
    });
    return { kind: "line", points, color: "face", closed: true, fill: true, wide: true };
  }

  private paintProps(start: At): Action | null {
    const first = this.ground3d(start);
    const { brush } = this.settings;
    if (!first) return start.pane.id === "3d" ? null : this.notHere("Do this in the 3D view");
    if (!brush.mix.length) return this.notHere("Pick a prop below first");
    const world = this.views.world!;
    const taken = world.props().map((p) => roomFor(p.box));
    const made: Spread[] = [];
    let last: THREE.Vector3 | null = null;
    return this.make("Paint", (at, a) => {
      const hit = this.ground3d(at);
      if (hit) {
        a.marks.push(this.circle(hit));
        // Holding still does not keep adding.
        const moved = !last || last.distanceTo(hit.point) > Math.max(4, brush.size / 16);
        if (moved && made.length < MOST_PAINTED) {
          last = hit.point;
          made.push(...spread(world, brush, first, hit, [...taken, ...made]).slice(0, MOST_PAINTED - made.length));
        }
      }
      a.label = made.length >= MOST_PAINTED ? `${made.length} props. That is the most in one go` : made.length === 1 ? "1 prop" : `${made.length} props`;
      const list = made.map((m) => ({ class: m.model.class, origin: vec(m.origin), values: propValues(m.model.model, m.angles.join(" "), m.model.class) }));
      return list.length ? { do: "addEntities", list } : null;
    });
  }

  /** Takes away props that are in the mix. Others stay, so furniture is safe. */
  private rubOut(start: At): Action | null {
    const world = this.views.world;
    if (!world || !this.ground3d(start)) return null;
    const { brush } = this.settings;
    const mix = new Set(brush.mix.map((m) => m.model.toLowerCase()));
    const props = world.props().filter((p) => mix.has(p.model.toLowerCase()));
    const gone = new Set<number>();
    return this.make("Rub out", (at, a) => {
      const hit = this.ground3d(at);
      if (hit) {
        a.marks.push(this.circle(hit));
        for (const p of props) if (p.box.distanceToPoint(hit.point) < brush.size / 2) gone.add(p.key);
      }
      a.label = gone.size ? `${gone.size} gone` : "Rubs out props from your list";
      return gone.size ? { do: "delete", keys: [...gone] } : null;
    });
  }

  // Terrain

  /** Ground is shaped straight up and down, so its brush lies level too. */
  private upOf(normal: THREE.Vector3) {
    return Math.abs(normal.z) > 0.3 ? new THREE.Vector3(0, 0, Math.sign(normal.z)) : normal;
  }

  /** The brush on the ground, going up and down with it. */
  private ring(hit: Hit): Mark {
    const { size } = this.settings.land;
    const up = this.upOf(hit.normal);
    const mark = this.circle({ ...hit, normal: up }, size);
    const down = up.clone().negate();
    const points = mark.points.map((p) => {
      const found = this.views.ground(p.clone().addScaledVector(up, size * 2), down);
      return found && found.point.distanceTo(p) < size * 2 ? found.point.addScaledVector(up, 1) : p;
    });
    return { ...mark, points };
  }

  private sculpt(start: At, shift: boolean): Action | null {
    const { land } = this.settings;
    const world = this.views.world;
    const first = this.ground3d(start);
    if (!world || !first) return start.pane.id === "3d" ? null : this.notHere("Do this in the 3D view");
    if (!world.isLand(first)) return this.notHere("This is not terrain. Make new land first");
    this.views.onLandKey(world.map.items[first.item].key);
    const how = howOf(land, shift, !!start.other);
    const dabs: Vec3[] = [];
    let last = first.point;
    let when = -Infinity;
    const action = this.make(HOW_NAMES[how], (at, a) => {
      const hit = this.ground3d(at);
      if (hit) {
        a.marks.push(this.ring(hit));
        const now = performance.now();
        const more = between(last, hit.point, land.size / 10);
        // Holding still goes on too, but slower.
        if (!more.length && now - when >= HOLD * 0.9) more.push(hit.point);
        if (more.length && dabs.length < MOST_DABS) {
          when = now;
          last = more[more.length - 1];
          dabs.push(...more.map(vec));
        }
      }
      a.label = dabs.length < MOST_DABS ? HOW_NAMES[how] : "Let go to keep this";
      // A copy, because this list grows while the last one is still being worked on.
      return dabs.length ? { do: "sculpt", how, dabs: [...dabs], normal: vec(first.normal), size: land.size, strength: land.strength, edges: land.edges && land.part === "shape" } : null;
    });
    action.steady = true;
    return action;
  }

  private landCommand(): Command | null {
    const { tool, land } = this.settings;
    if (tool !== "terrain") return null;
    const { fresh, path } = land;
    if (land.part === "new") return this.middle && (fresh.form !== "picture" || fresh.picture) ? { do: "addLand", middle: this.middle, ...fresh } : null;
    if (land.part !== "path" || this.line.points.length < 2) return null;
    const { width, soft, level, paint } = path;
    return { do: "path", ...this.line, width, soft, level, paint, dig: path.kind === "riverbed" ? path.dig : 0 };
  }

  /** Shows the land or path you are making. */
  private showLand() {
    const command = this.landCommand();
    if (command) this.views.preview(command);
  }

  private forgetLand() {
    this.middle = null;
    if (this.line.points.length) this.views.onLine(0);
    this.line = NO_LINE;
    this.track = [];
  }

  /** Drops it without making it. */
  dropLand() {
    const had = this.landCommand() || this.line.points.length;
    this.forgetLand();
    if (had) this.views.preview(null);
    this.views.redraw();
  }

  /** New land starts beside everything that is there. */
  private startLand() {
    const world = this.views.world;
    if (!world) return;
    const { width, height } = this.settings.land.fresh;
    const all = world.bounds(null);
    const z = Number.isFinite(this.ground) ? this.ground : 0;
    const away = width / 2 + 64;
    const [x, y] = [0, 1].map((i) => (all.min.getComponent(i) + all.max.getComponent(i)) / 2);
    const beside = [[all.max.x + away, y], [all.min.x - away, y], [x, all.max.y + away], [x, all.min.y - away]].map((p) => p.map((n) => snapTo(n, 64)));
    const free = all.isEmpty() ? [0, 0] : beside.find((p) => p.every((n) => Math.abs(n) + width / 2 <= FAR));
    if (!free) {
      // The map is as large as it gets, so it starts where you are looking.
      const { x, y, z } = this.views.ahead();
      const keep = (n: number) => THREE.MathUtils.clamp(snapTo(n, 64), width / 2 - FAR, FAR - width / 2);
      this.middle = [keep(x), keep(y), snapTo(z, 1)];
      return this.showLand();
    }
    this.middle = [free[0], free[1], z];
    const [half, middle] = [width / 2, new THREE.Vector3(...this.middle)];
    this.views.fill(new THREE.Box3(middle.clone().addScalar(-half).setZ(z), middle.clone().addScalar(half).setZ(z + height)));
    this.showLand();
  }

  /** Puts new land where the mouse is. */
  private moveLand(start: At): Action | null {
    const axes = this.views.axes(start.pane);
    if (axes && axes.depth !== 2) return this.notHere("Do this in the 3D or top view");
    const before = this.middle;
    if (!before) return null;
    const plane = new THREE.Vector3(...before);
    const from = onPlane(this.views.ray(start), plane, AXIS[2]);
    if (!from) return null;
    const action = this.make("Land", (at, a) => {
      const p = onPlane(this.views.ray(at), plane, AXIS[2]);
      const room = FAR - this.settings.land.fresh.width / 2;
      const step = Math.max(64, this.grid);
      const place = (n: number, i: 0 | 1) => Math.min(room, Math.max(-room, snapTo(before[i] + n - from.getComponent(i), step)));
      if (p) this.middle = [place(p.x, 0), place(p.y, 1), before[2]];
      a.label = "Drag it where you want it";
      a.marks.push(...this.landMarks(at.pane));
      return this.landCommand();
    });
    action.keep = true;
    action.stop = () => (this.middle = before);
    return action;
  }

  private landMarks(pane: Pane): Mark[] {
    if (!this.middle || this.settings.land.part !== "new") return [];
    const { width } = this.settings.land.fresh;
    const middle = new THREE.Vector3(...this.middle);
    const [low, high] = [-1, 1].map((n) => middle.clone().add(new THREE.Vector3((n * width) / 2, (n * width) / 2, 0)));
    const points = rectangle(low, high, AXIS[2]);
    // At whichever side is lowest on the screen.
    const sides = points.map((p, i) => this.views.project(pane, p.clone().add(points[(i + 1) % 4]).multiplyScalar(0.5)));
    const at = sides.filter((s) => s !== null).sort((a, b) => b[1] - a[1])[0];
    // A player walks 200 units each second.
    const text = `${width} wide, about ${Math.round(width / 200)} seconds to walk across`;
    return [{ kind: "line", points, color: "main", closed: true, wide: true }, ...(at ? [{ kind: "text", text, at: { pane, x: at[0], y: at[1] } } as const] : [])];
  }

  /** Keys for land that is not made yet. Says whether the key did something. */
  private landKey(code: string): boolean {
    const { points, lifts, normal } = this.line;
    if (code === "Enter" || code === "NumpadEnter") {
      const ready = !!this.landCommand();
      this.place();
      return ready;
    }
    if (!points.length) return false;
    if (code === "Escape") this.dropLand();
    else if (code === "Backspace") this.setLine({ points: points.slice(0, -1), lifts: lifts.slice(0, -1), normal });
    else return false;
    return true;
  }

  private setLine(line: Tools["line"]) {
    if (line.points.length !== this.line.points.length) this.views.onLine(line.points.length);
    this.line = line;
    const up = this.upOf(new THREE.Vector3(...line.normal));
    this.track = bend(line.points).map((p) => {
      const found = this.views.world?.cast(p.clone().addScaledVector(up, 1024), up.clone().negate());
      return found && this.views.world!.isLand(found) ? found.point : p;
    });
    if (line.points.length > 1) this.showLand();
    else this.views.preview(null);
    this.views.redraw();
  }

  /** A click adds a point to the path. Dragging a point moves it, and with Shift lifts it. */
  private drawPath(start: At, shift: boolean): Action | null {
    const world = this.views.world;
    if (!world) return null;
    const old = this.line;
    const up = this.upOf(new THREE.Vector3(...old.normal));
    const spots = old.points.map((p, i) => this.views.project(start.pane, new THREE.Vector3(...p).addScaledVector(up, old.lifts[i])));
    let near = spots.findIndex((s) => s && Math.hypot(s[0] - start.x, s[1] - start.y) < REACH);
    const hit = this.ground3d(start);
    if (near < 0) {
      if (!hit) return start.pane.id === "3d" ? null : this.notHere("Do this in the 3D view");
      if (!world.isLand(hit)) return this.notHere("This is not terrain. Make new land first");
      this.views.onLandKey(world.map.items[hit.item].key);
      near = old.points.length;
      this.setLine({ points: [...old.points, vec(hit.point)], lifts: [...old.lifts, 0], normal: near ? old.normal : vec(hit.normal) });
    }
    const from = this.line;
    const base = new THREE.Vector3(...from.points[near]);
    const way = this.upOf(new THREE.Vector3(...from.normal));
    const grip = alongLine(this.views.ray(start), base, way) ?? 0;
    const lifts = shift && near < old.points.length;
    const action = this.make("Path", (at, a) => {
      if (lifts) {
        const t = alongLine(this.views.ray(at), base, way);
        const lift = tidy(from.lifts[near] + snapTo(t === null ? 0 : t - grip, 4));
        if (lift !== this.line.lifts[near]) this.setLine({ ...from, lifts: from.lifts.map((l, i) => (i === near ? lift : l)) });
        a.label = `${Math.abs(lift)} ${lift < 0 ? "lower" : "higher"}`;
      } else {
        // A click must not move the point a little.
        const moved = Math.hypot(at.x - start.x, at.y - start.y) >= 4;
        const p = moved ? this.ground3d(at) : null;
        if (p && world.isLand(p)) this.setLine({ ...from, points: from.points.map((o, i) => (i === near ? vec(p.point) : o)) });
        a.label = near < old.points.length ? "Drag to bend the path" : "";
      }
      a.marks.push(...this.lineMarks());
      return this.landCommand();
    });
    action.keep = true;
    action.stop = () => this.setLine(old);
    return action;
  }

  private lineMarks(): Mark[] {
    const { points, lifts, normal } = this.line;
    if (!points.length) return [];
    const up = this.upOf(new THREE.Vector3(...normal));
    const dots = points.map((p, i): Mark => ({ kind: "dot", point: new THREE.Vector3(...p).addScaledVector(up, lifts[i]), color: "main", square: true }));
    return [...(points.length > 1 ? [{ kind: "line", points: this.track, color: "main", wide: true } as const] : []), ...dots];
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

  /** A corner near the mouse that is on the same surface, or else the grid. */
  private snapSpot(s: { point: THREE.Vector3; normal: THREE.Vector3 }, at: At, on = s.point) {
    const flat = this.views.axes(at.pane);
    const near = this.spotAt(at, NONE, (p) => !!flat || Math.abs(p.clone().sub(on).dot(s.normal)) < 0.1);
    if (!near) return snapOn(s.point, on, s.normal, this.grid);
    this.caught = flat ? near.point.setComponent(flat.depth, on.getComponent(flat.depth)) : near.point;
    return this.caught.clone();
  }

  /** How far a corner near the mouse is along a line, for tools that change one size. */
  private levelAt(at: At, from: THREE.Vector3, way: THREE.Vector3, skip: Set<number>): number | null {
    const near = this.spotAt(at, skip);
    if (!near) return null;
    this.caught = near.point;
    return tidy(near.point.clone().sub(from).dot(way));
  }

  /** What a point on screen can click onto. */
  private spotAt(at: At, skip: Set<number>, fits: (p: THREE.Vector3) => boolean = () => true, kinds = this.settings.snapTo): Spot | null {
    return this.snaps ? (this.spotsAt(at, skip, fits, kinds, 1)[0] ?? null) : null;
  }

  private spotsAt(at: At, skip: Set<number>, fits: (p: THREE.Vector3) => boolean, kinds: SnapTo, most: number): (Spot & { px: number })[] {
    const { world } = this.views;
    if (!world || !(kinds.corner || kinds.middle || kinds.origin)) return [];
    const ray = this.views.ray(at);
    const flat = !!this.views.axes(at.pane);
    const found = world.spots.near(ray, this.pixels(at.pane, ray), kinds, (i) => !skip.has(i) && (flat || world.isShown(i)));
    return this.inSight(found.filter((s) => fits(s.point)), flat, ray, skip, most);
  }

  /** Leaves out what is behind something. Only the nearest are tried, because looking takes time on big maps. */
  private inSight<T extends { point: THREE.Vector3 }>(found: T[], flat: boolean, ray: THREE.Ray, skip: Set<number>, most: number): T[] {
    if (flat) return found.slice(0, most);
    const out: T[] = [];
    const seen = new Map<string, boolean>();
    for (const s of found) {
      const name = vec(s.point).join();
      if (!seen.has(name) && seen.size >= 6) break;
      const sees = seen.get(name) ?? this.views.world!.sees(ray.origin, s.point, skip);
      seen.set(name, sees);
      if (sees) out.push(s);
      if (out.length >= most) break;
    }
    return out;
  }

  /** Map units for one pixel, at a distance along a ray. */
  private pixels(pane: Pane, ray: THREE.Ray): (t: number) => number {
    if (this.views.axes(pane)) {
      const flat = this.views.scaleAt(pane, ray.origin);
      return () => flat;
    }
    const each = this.views.scaleAt(pane, ray.at(1024, new THREE.Vector3())) / 1024;
    return (t) => each * t;
  }

  private stopPlacing() {
    if (this.placing) this.views.onPlacing(null);
    this.placing = false;
    this.exact = null;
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
    const world = this.views.world!;
    const box = this.box(keys);
    const middle = box.getCenter(new THREE.Vector3());
    // Brushes keep their corner on the grid. A single prop or light keeps its own position on it.
    const only = keys.length === 1 ? world.item(keys[0]) : null;
    const point = only?.kind === "entity" && !!only.origin && !only.sides && !this.hasBrushes(only.key);
    const corner = point ? new THREE.Vector3(...only.origin!) : box.min;
    const axes = this.views.axes(start.pane);
    const ray = this.views.ray(start);
    // Without a chosen axis, slide along the ground, or along a wall when you look at it straight on.
    const sheet = axes ? axes.depth : Math.abs(ray.direction.z) > 0.25 ? 2 : Math.abs(ray.direction.x) > Math.abs(ray.direction.y) ? 0 : 1;
    const from = onPlane(ray, middle, AXIS[sheet]);
    const own = world.members(keys);
    const { snapTo: kinds } = this.settings;
    const spots = world.spots.of(own);
    // You mean the outside of something made of many parts, unless it is turned and has no straight outside.
    const outer = spots.filter((s) => s.kind !== "corner" || isCorner(box, s.point));
    const best = outer.filter((s) => s.kind === "corner").length >= 4 ? outer : spots;
    const grabs = this.nearest(start, best.filter((s) => (s.kind === "origin" ? point || kinds.origin : kinds[s.kind])));
    // A copy can also click onto what it was copied from.
    const skip = copy ? NONE : own;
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
      const meets = a.typed || !this.snaps ? null : this.meet(at, start, grabs, by, a.axis, box, skip);
      const guides: Mark[] = [];
      for (let i = 0; i < 3 && !meets; i++) {
        const low = corner.getComponent(i);
        const moves = a.axis === null ? i !== sheet : i === a.axis;
        const free = by.getComponent(i);
        by.setComponent(i, moves ? snapTo(low + free, this.grid) - low : 0);
        if (!moves || !this.snaps || !kinds.edge || a.typed) continue;
        const guide = lineUp(box.clone().translate(by.clone().setComponent(i, free)), world.around(skip), i, 8 * this.views.scaleAt(at.pane, middle));
        // The grid wins when it is closer.
        if (!guide || (this.grid && Math.abs(guide.by) > Math.abs(by.getComponent(i) - free) + 1e-6)) continue;
        by.setComponent(i, free + guide.by);
        guides.push({ kind: "line", points: guide.line, color: "snap", dash: true });
      }
      const typedAxis = a.axis ?? (sheet === 0 ? 1 : 0);
      if (a.typed) by.set(0, 0, 0).setComponent(typedAxis, this.amount(a, 0));
      a.label = this.amounts(by) + (meets ? `.  ${meets.label}` : "");
      if (a.axis !== null) a.marks.push(axisLine(middle, a.axis));
      if (by.lengthSq()) a.marks.push(...guides);
      if (meets) this.caught = meets.point;
      if (this.snaps && kinds.corner && by.lengthSq()) {
        const met = world.spots.meets(spots.filter((s) => s.kind === "corner").map((s) => s.point.clone().add(by)), skip);
        a.marks.push(...met.map((point): Mark => ({ kind: "dot", point, color: "snap", square: true })));
        if (met.length >= 4) a.label = `${this.amounts(by)}.  Fits exactly`;
      }
      if (copy) return { do: "duplicate", keys, by: vec(by) };
      return this.shift(keys, by);
    });
    a.axis = axis;
    return a;
  }

  private amounts(by: THREE.Vector3) {
    return vec(by).map((n, i) => (n ? `${"XYZ"[i]} ${Math.round(n * 100) / 100}` : "")).filter(Boolean).join("  ") || "0";
  }

  private shift(keys: number[], by: THREE.Vector3): Command | null {
    return vec(by).some((n) => n) ? { do: "transform", keys, matrix: rows(new THREE.Matrix4().makeTranslation(new THREE.Vector3(...vec(by)))), textureLock: this.settings.textureLock } : null;
  }

  /** Where these spots are on screen, the closest to the mouse first. Others only when they are nearly as close. */
  private nearest(at: At, spots: Spot[]): Held[] {
    const eye = this.views.ray(at).origin;
    const all = spots.flatMap((s) => {
      const p = this.views.project(at.pane, s.point);
      return p ? [{ ...s, x: p[0], y: p[1], px: Math.hypot(p[0] - at.x, p[1] - at.y), away: s.point.distanceTo(eye) }] : [];
    });
    all.sort((a, b) => (Math.abs(a.px - b.px) < 0.5 ? a.away - b.away : a.px - b.px));
    return all.filter((s) => s.px < all[0].px + 24).slice(0, 4);
  }

  /**
   * Whether something that moves clicks onto something else here. Changes `by` when it does.
   * What counts is where the corners nearest to where you took hold would be on screen.
   */
  private meet(at: At, start: At, grabs: Held[], by: THREE.Vector3, axis: number | null, box: THREE.Box3, skip: Set<number>): { point: THREE.Vector3; label: string } | null {
    const kinds = this.settings.snapTo;
    if (!grabs.length) return null;
    if (axis !== null) {
      // Along one axis nothing can reach the spot itself, so line up with the one under the mouse.
      const [near] = this.spotsAt(at, skip, () => true, kinds, 1);
      if (!near) return null;
      const to = near.point.getComponent(axis);
      const free = by.getComponent(axis);
      const gaps = [box.min, box.max, grabs[0].point].map((p) => to - p.getComponent(axis));
      by.setComponent(axis, gaps.reduce((a, b) => (Math.abs(b - free) < Math.abs(a - free) ? b : a)));
      return { point: near.point, label: `In line with this ${near.kind}` };
    }
    const flat = this.views.axes(at.pane);
    const hand = (grab: Held) => ({ ...at, x: grab.x + at.x - start.x, y: grab.y + at.y - start.y });
    const land = (grab: Held, to: THREE.Vector3) => {
      const gap = to.clone().sub(grab.point);
      return flat ? gap.setComponent(flat.depth, 0) : gap;
    };
    const world = this.views.world!;
    const corners = world.spots.of(world.members(this.selection.keys)).filter((s) => s.kind === "corner").map((s) => s.point);
    // Of spots nearly on top of each other, the one where most corners meet is the one you mean.
    const near = grabs.flatMap((grab) => this.spotsAt(hand(grab), skip, () => true, kinds, 2).map((s) => ({ ...s, grab })));
    const found = near.map((s) => {
      const gap = land(s.grab, s.point);
      return { ...s, gap, score: s.px - 3 * Math.min(8, world.spots.meets(corners.map((c) => c.clone().add(gap)), skip).length) };
    });
    const best = found.sort((a, b) => a.score - b.score)[0];
    if (best) {
      by.copy(best.gap);
      return { point: best.grab.point.clone().add(by), label: meeting(best.grab.kind, best.kind) };
    }
    if (!kinds.edge || flat) return null;
    const [grab] = grabs;
    const ray = this.views.ray(hand(grab));
    const edges = world.spots.edges(ray, this.pixels(at.pane, ray), (i) => !skip.has(i) && world.isShown(i), 9);
    const [edge] = this.inSight(edges, false, ray, skip, 1);
    if (!edge) return null;
    by.copy(this.alongEdge(edge).sub(grab.point));
    return { point: grab.point.clone().add(by), label: meeting(grab.kind, "edge") };
  }

  /** Keeps to the grid along an edge. */
  private alongEdge({ point, ends: [a, b] }: { point: THREE.Vector3; ends: [THREE.Vector3, THREE.Vector3] }): THREE.Vector3 {
    const way = b.clone().sub(a);
    const main = mainAxis(way);
    const t = (snapTo(point.getComponent(main), this.grid) - a.getComponent(main)) / way.getComponent(main);
    return a.clone().addScaledVector(way, THREE.MathUtils.clamp(t, 0, 1));
  }

  // Point to point

  /** First step: which point of the thing. */
  private pickPoint(keys: number[]): Action {
    const world = this.views.world!;
    const spots = world.spots.of(world.members(keys));
    let from: Spot | null = null;
    this.placing = true;
    const a = this.make(
      "Point to point",
      (at, a) => {
        from = this.nearest(at, spots)[0] ?? null;
        a.label = `Click the ${from?.kind ?? "corner"} to move`;
        a.marks.push(...spots.filter((s) => s.kind === "corner").map((s): Mark => ({ kind: "dot", point: s.point, color: "main" })));
        this.caught = from && from.point;
        if (from) this.views.onPlacing({ from: vec(from.point), to: null });
        return null;
      },
      () => from && this.placePoint(keys, from),
    );
    a.modal = true;
    return a;
  }

  /** Second step: where that point goes. */
  private placePoint(keys: number[], from: Spot): Action {
    const world = this.views.world!;
    const own = world.members(keys);
    const all: SnapTo = { ...this.settings.snapTo, corner: true, middle: true, origin: true };
    const find = (at: At): Spot | null => {
      const flat = this.views.axes(at.pane);
      const [near] = this.spotsAt(at, own, () => true, all, 1);
      if (near) return near;
      const ray = this.views.ray(at);
      if (!flat) {
        const edges = world.spots.edges(ray, this.pixels(at.pane, ray), (i) => !own.has(i) && world.isShown(i), 8);
        const [edge] = this.inSight(edges, false, ray, own, 1);
        if (edge) return { kind: "edge", point: this.alongEdge(edge) };
      }
      const hit = flat ? null : world.pick(ray);
      const [on, normal] = hit && !own.has(hit.item) ? [hit.point, hit.normal] : [from.point, AXIS[flat?.depth ?? 2]];
      const p = onPlane(ray, on, normal);
      return p && { kind: "corner", point: snapOn(p, on, normal, this.grid) };
    };
    const a = this.make("Point to point", (at, a) => {
      const to = from.point.clone();
      const flat = this.views.axes(at.pane);
      const spot = this.exact ? null : find(at);
      if (this.exact) to.fromArray(this.exact);
      else if (spot) for (let i = 0; i < 3; i++) if (a.axis === null ? i !== flat?.depth : i === a.axis) to.setComponent(i, spot.point.getComponent(i));
      if (a.typed && !this.exact) to.copy(from.point).setComponent(a.axis ?? 0, from.point.getComponent(a.axis ?? 0) + this.amount(a, 0));
      const by = to.clone().sub(from.point);
      a.label = `${tidy(Math.round(by.length() * 100) / 100)} units`;
      if (a.axis !== null) a.marks.push(axisLine(from.point, a.axis));
      a.marks.push({ kind: "line", points: [from.point, to], color: "main", wide: true }, { kind: "dot", point: from.point, color: "main", square: true });
      this.caught = to;
      this.views.onPlacing({ from: vec(from.point), to: vec(to) });
      return this.shift(keys, by);
    });
    a.modal = true;
    return a;
  }

  /** A typed spot for point to point. */
  aimPlace(to: Vec3) {
    if (!this.placing || !this.action || !this.last) return;
    this.exact = to;
    this.run(this.last, false);
  }

  /** Done with point to point, from its card. */
  endPlace() {
    if (this.placing && this.last) this.finish(this.last, false);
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
      degrees = this.amount(a, this.snaps ? snapTo(degrees, this.settings.snapTo.turn) : tidy(degrees));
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
      const by = this.amount(a, this.snaps ? Math.max(0.25, snapTo(mouse, 0.25)) : tidy(mouse));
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
    const own = this.views.world!.members(keys);
    const a = this.make("Resize", (at, a) => {
      const line = middle.clone().setComponent(axis, 0);
      const t = alongLine(this.views.ray(at), line, AXIS[axis]);
      const least = this.grid || 1;
      let to = this.levelAt(at, new THREE.Vector3(), AXIS[axis], own) ?? (t === null ? moving : snapTo(t, this.grid));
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
    const own = new Set([hit.item]);
    return this.make("Pull", (at, a, shift) => {
      const t = alongLine(this.views.ray(at), hit.point, hit.normal);
      let by = t === null ? 0 : t - from;
      const level = this.levelAt(at, hit.point, hit.normal, own);
      if (level !== null) by = level;
      else if (straight) {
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
    const from = this.snapSpot(spot, start);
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
        if (p) to = this.snapSpot({ point: p, normal }, at, from);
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
    return p && this.snapSpot({ point: p, normal: AXIS[2] }, at);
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
      const mouse = this.levelAt(at, on, AXIS[2], NONE) ?? snapTo(tall + (t === null ? 0 : t - from), this.grid);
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
      const by = tidy(this.amount(a, this.levelAt(at, on, normal, NONE) ?? snapTo(t === null ? 0 : t - from, this.grid)));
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
    const from = this.snapSpot(spot, start);
    return this.make("Cut", (at, a) => {
      const p = onPlane(this.views.ray(at), from, spot.normal);
      const to = p ? this.snapSpot({ point: p, normal: spot.normal }, at, from) : from;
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
      const caught: Mark[] = this.caught ? [{ kind: "dot", point: this.caught, color: "snap", square: true }] : [];
      return [...a.marks, ...caught, ...(here ? [{ kind: "text", text: a.typed ? `${a.label}  (typed)` : a.label, at: this.last!, problem: a.problem } as const] : [])];
    }
    const out: Mark[] = this.handles(pane).flatMap((h): Mark[] => {
      const color = COLORS[h.axis];
      const line: Mark = { kind: "line", points: h.points, color, wide: true };
      return h.tip ? [line, { kind: "dot", point: h.tip, color, square: this.settings.tool === "scale" }] : [line];
    });
    const { hover, settings, aimed, pin } = this;
    if (settings.tool === "brush" && this.last && this.last.pane.id === pane.id) {
      const hit = this.over ? this.ground3d(this.last) : null;
      if (hit) out.push(this.circle(hit), { kind: "text", text: settings.brush.mix.length ? "Paint here" : "Pick a prop below first", at: this.last });
    }
    if (settings.tool === "terrain") {
      const { land } = settings;
      if (land.part === "new") return [...out, ...this.landMarks(pane)];
      if (land.part === "path") out.push(...this.lineMarks());
      const hit = this.over && this.last?.pane.id === pane.id ? this.ground3d(this.last) : null;
      if (hit && !this.views.world!.isLand(hit)) out.push({ kind: "text", text: "This is not terrain", at: this.last! });
      else if (hit && land.part !== "path") out.push(this.ring(hit));
    }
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
      if (tool === "block" || tool === "cut") out.push({ kind: "dot", point: this.snapSpot(hover, this.last!), color: "main" });
    }
    if (this.caught && (aimed || hover)) out.push({ kind: "dot", point: this.caught, color: "snap", square: true });
    return out;
  }
}

export const propValues = (model: string, angles: string, kind: string): [string, string][] => [["model", model], ["angles", angles], ["skin", "0"], ...(kind === "prop_physics" ? [] : ([["solid", "6"]] as [string, string][]))];

const isCorner = (box: THREE.Box3, p: THREE.Vector3) => [0, 1, 2].every((i) => [box.min, box.max].some((end) => Math.abs(end.getComponent(i) - p.getComponent(i)) < 0.01));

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

