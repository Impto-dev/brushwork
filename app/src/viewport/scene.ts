// Draws the 3D view and the three flat views with one renderer.
// Source's axes are used as they are: X right, Y forward, Z up, in map units.
import * as THREE from "three";
import { previewMap, type Command } from "../commands";
import type { Fitting } from "../PartsPanel";
import { sheetNow } from "../parts";
import { poseAt, type Fall } from "../fall";
import type { Pose } from "../play";
import type { Report } from "../scripts";
import { loadLight, propShape, type MapData, type Vec3 } from "../map";
import { Assets } from "./assets";
import { viewOf } from "./inview";
import { gridStep, paneAt, panesFor, type Pane, type PaneId, type ViewLayout } from "./layout";
import type { LandSettings } from "./land";
import { LOOK, type Look } from "./light";
import { Tools, type Act, type At, type Mark, type Placing, type Selection, type ToolSettings, type Views } from "./tools";
import type { Brush } from "./props";
import { bow, counting, MOST_LABELS, type Wire } from "./wires";
import { REST, Solids, Walker } from "./walk";
import { distanceToLine, World, type Hit } from "./world";

/** Source maps end 16384 units from the centre. */
const WORLD = 16384;
const BACK_3D = 0x393939;
const BACK_FLAT = 0x262626;
const MINOR = 0x333333;
const MAJOR = 0x454545;
/** What shows where the sky is, in a picture for the Workshop. */
const SKY = 0x8badcd;
const MARKS = { x: "#ec4b5e", y: "#86c232", z: "#4a8ff0", main: "#ffd23f", face: "#ff9a3c", leak: "#ff3b30", snap: "#62d98b", before: "#ffffff", plain: "#f0a040", picked: "#ffffff", bad: "#e98a7c", went: "#7fd08f", to: "#6fa8f0" };
const AXES = [0x9c3b4a, 0x5f8a2b, 0x35659f];

/** Right, forward and up for each key while looking around. */
const FLY: Record<string, [number, number, number]> = {
  KeyW: [0, 1, 0],
  KeyS: [0, -1, 0],
  KeyD: [1, 0, 0],
  KeyA: [-1, 0, 0],
  KeyE: [0, 0, 1],
  KeyQ: [0, 0, -1],
};

/** What else you do on foot. */
const FEET = /^(Space|Control(Left|Right)|Shift(Left|Right))$/;
/** How far you can reach on foot. */
const REACH = 100;

/** How you walk: with a free mouse and the right button to look, or as in the game, where the mouse always looks. */
export type WalkStyle = "free" | "game";

interface FlatView {
  /** Axis numbers (0 X, 1 Y, 2 Z) that point right and up. */
  right: number;
  up: number;
  center: [number, number];
  unitsPerPx: number;
}

/** How the map is at one moment while you try it out. */
export interface Trying {
  poses: Pose[];
  signs: { key: number; text: string; good: boolean }[];
  usable: number[];
  /** Another one for each time you start. */
  run: object;
}

/** Moves it, or turns it around a point. */
function matrixOf({ by, turn }: Pose): THREE.Matrix4 {
  const m = new THREE.Matrix4().makeTranslation(...by);
  if (!turn) return m;
  const about = new THREE.Vector3(...turn.about);
  return m
    .multiply(new THREE.Matrix4().makeTranslation(about))
    .multiply(new THREE.Matrix4().makeRotationAxis(new THREE.Vector3(...turn.axis), THREE.MathUtils.degToRad(turn.angle)))
    .multiply(new THREE.Matrix4().makeTranslation(about.negate()));
}

export class Viewport implements Views {
  onPointer: (text: string) => void = () => {};
  onSelect: (selection: Selection) => void = () => {};
  /** Carry out a command. `shown` is the last one that worked in the preview. */
  onCommand: (command: Command, shown: Command | null) => void = () => {};
  onPin: (pinned: boolean) => void = () => {};
  onPlacing: (placing: Placing | null) => void = () => {};
  onFitting: (fitting: Fitting | null) => void = () => {};
  onNext: (by: number) => void = () => {};
  onBrush: (some: Partial<Brush>) => void = () => {};
  onLand: (some: Partial<LandSettings>) => void = () => {};
  onLandKey: (key: number) => void = () => {};
  onLine: (points: number) => void = () => {};
  onLink: (from: number, to: number, x: number, y: number) => void = () => {};
  onWire: (id: string) => void = () => {};
  /** You clicked something players can use, while trying the map. */
  onUse: (key: number) => void = () => {};
  /** You started walking, or stopped. */
  onWalk: (style: WalkStyle | null) => void = () => {};
  /** What a script would do, or why it cannot. */
  onReport: (report: Report | string | null) => void = () => {};
  /** How many lamps there are, when that is known, and whether better light is on its way. */
  onLight: (lamps: number | null, working: boolean) => void = () => {};
  /** More of the map has loaded. */
  onLoad: (missing: ReturnType<World["missing"]>) => void = () => {};
  world: World | null = null;
  readonly assets: Assets;
  private tools = new Tools(this);
  private ghost: World | null = null;
  private wanted: Command | null = null;
  private asking = false;
  /** Goes up when earlier previews no longer matter. */
  private round = 0;
  private shown: Command | null = null;
  /** Why the change under the mouse is not possible. */
  private problem = "";
  private inside = false;
  private look: Look = LOOK;
  /** Light is needed for the small pictures in the menu too. */
  private peek = false;
  /** The light is older than what is shown. */
  private unlit = false;
  private lighting = false;
  private better = 0;
  private overlay: CanvasRenderingContext2D;
  /** The way out of a map with a hole, from outside to the thing that can be reached. */
  private leak: THREE.Vector3[] = [];
  /** The gap it goes through, and a point on the way. */
  private gap: { sides: THREE.Vector3[][]; at: THREE.Vector3 | null } = { sides: [], at: null };
  /** Props that are falling, and the boxes they started in. Nothing else can be done meanwhile. */
  private falling: { fall: Fall; starts: THREE.Vector3[][] } | null = null;
  /** Where things were before they came to rest, for a moment. */
  private trail: { key: number; box: THREE.Vector3[] }[] = [];
  private trailTimer = 0;
  /** What sets off what, as lines between things. */
  private wires: Wire[] = [];
  /** You are trying the map out. Nothing can be changed meanwhile. */
  private trying: Trying | null = null;
  private linking = false;
  /** Middle and width of the words drawn so far. */
  private taken: number[][] = [];
  private wiresFixed = false;
  /** Where the things are that you can use. */
  private usable = new Map<number, THREE.Box3>();
  /** Walking through the map, instead of flying. */
  private walker: Walker | null = null;
  private style: WalkStyle = "free";
  private solids: { world: World; all: Solids } | null = null;
  /** Collision shapes of props. Nothing while they are on their way. */
  private shapes = new Map<string, Vec3[][] | null>();
  /** The first movement after the mouse is taken is how it got to the middle, not yours. */
  private skip = false;
  /** Whether you moved in the last picture. */
  private moving = false;
  /** Zones you stand in while trying the map. */
  private within = new Set<number>();
  /** Only the map itself is shown. */
  private photo = false;
  private toolSurfaces = false;
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private flatScene = new THREE.Scene();
  private floor = new THREE.Group();
  private camera = new THREE.PerspectiveCamera(70, 1, 4, WORLD * 8);
  private seen = new THREE.Frustum();
  private target = new THREE.Vector3(0, 0, 32);
  private yaw = -1.8;
  private pitch = 0.5;
  private distance = 900;
  private flat: Record<Exclude<PaneId, "3d">, FlatView> = {
    top: { right: 0, up: 1, center: [0, 0], unitsPerPx: 2 },
    front: { right: 0, up: 2, center: [0, 128], unitsPerPx: 2 },
    side: { right: 1, up: 2, center: [0, 128], unitsPerPx: 2 },
  };
  private layout: ViewLayout = "one";
  private panes: Pane[] = [];
  private queued = 0;
  private drag: { pane: Pane; does: "turn" | "slide" | "look" | "pick"; x: number; y: number } | null = null;
  private held: Pane | null = null;
  /** Movement keys held while looking around. */
  private keys = new Set<string>();
  private lastFly = 0;
  private stop = new AbortController();
  private watcher: ResizeObserver;

  constructor(
    private canvas: HTMLCanvasElement,
    overlay: HTMLCanvasElement,
  ) {
    this.overlay = overlay.getContext("2d")!;
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
    this.renderer.setPixelRatio(window.devicePixelRatio);
    this.renderer.autoClear = false;
    this.assets = new Assets(Math.min(8, this.renderer.capabilities.getMaxAnisotropy()));
    this.assets.onChange = () => {
      this.world?.update();
      this.ghost?.update();
      if (this.world) this.onLoad(this.world.missing());
      this.redraw();
    };
    this.scene.fog = new THREE.Fog(BACK_3D, 1500, 7000);
    this.floor.add(
      lines(floorGrid(8192, 64, 512), 0x474747),
      lines(floorGrid(8192, 512, 0), 0x585858),
      lines([-WORLD, 0, 0, WORLD, 0, 0], AXES[0]),
      lines([0, -WORLD, 0, 0, WORLD, 0], AXES[1]),
    );
    const sun = new THREE.DirectionalLight(0xffffff, 1.6);
    sun.position.set(-0.4, -0.75, 1);
    const sky = new THREE.HemisphereLight(0xffffff, 0x9a9a9a, 2.2);
    sky.position.set(0, 0, 1);
    this.scene.add(this.floor, sun, sky);

    const on = <K extends keyof HTMLElementEventMap>(type: K, fn: (e: HTMLElementEventMap[K]) => void, passive = true) =>
      canvas.addEventListener(type, fn, { signal: this.stop.signal, passive });
    on("pointerdown", (e) => this.pointerDown(e), false);
    on("pointermove", (e) => this.pointerMove(e));
    on("pointerup", (e) => this.pointerUp(e));
    on("contextmenu", (e) => e.preventDefault(), false);
    const held = (e: KeyboardEvent) => {
      if (!this.takes(e)) return;
      e.preventDefault();
      if (this.walker && e.code === "KeyE") return e.type === "keydown" && !e.repeat ? this.reach() : undefined;
      if (e.type === "keyup") this.keys.delete(e.code);
      else this.keys.add(e.code);
      this.redraw();
    };
    window.addEventListener("keydown", held, { signal: this.stop.signal });
    window.addEventListener("keyup", held, { signal: this.stop.signal });
    window.addEventListener("blur", () => (this.endDrag(), this.keys.clear()), { signal: this.stop.signal });
    // Esc always gives the mouse back, and that ends a walk like in the game.
    const lock = () => {
      this.skip = this.locked;
      if (!this.locked && this.walker && this.style === "game") this.endWalk();
    };
    document.addEventListener("pointerlockchange", lock, { signal: this.stop.signal });
    on("pointercancel", () => this.endDrag());
    on("pointerleave", () => {
      this.onPointer("");
      this.tools.leave();
    });
    on("wheel", (e) => this.wheel(e), false);
    this.watcher = new ResizeObserver(() => this.resize());
    this.watcher.observe(canvas.parentElement!);
    this.resize();
  }

  /** Shows a map. `fresh` means another map than before, so the views start over. */
  setMap(map: MapData | null, fresh: boolean) {
    this.dropPreview();
    this.tryOut(null);
    this.falling = null;
    if (this.world) {
      this.scene.remove(this.world.solid);
      this.flatScene.remove(this.world.flat);
      this.world.dispose();
    }
    this.world = null;
    this.solids = null;
    if (fresh || !map) this.endWalk();
    if (fresh) {
      this.assets.light.set(null);
      this.assets.light.show(false);
      this.tools.cancel();
      this.tools.unpin();
    }
    if (!map) return this.redraw();
    this.world = new World(map, this.assets);
    if (this.inside) this.world.lookInside(true);
    this.scene.add(this.world.solid);
    this.flatScene.add(this.world.flat);
    if (fresh) this.startView(map);
    this.relight();
    this.onLoad(this.world.missing());
    this.redraw();
  }

  private startView(map: MapData) {
    if (!map.items.length) {
      // Nearly square to the grid, so dragging across the ground gives a room and not a thin strip.
      Object.assign(this, { yaw: -1.8, pitch: 0.5, distance: 900 });
      this.target.set(0, 0, 32);
      for (const v of Object.values(this.flat)) Object.assign(v, { center: [0, 0], unitsPerPx: 2 });
      return;
    }
    this.frame(null);
    // Start where a player would, if the map says where that is.
    const start = map.items.find((i) => i.label.startsWith("info_player") && i.origin);
    if (!start) return;
    this.yaw = THREE.MathUtils.degToRad(start.angles[1]) + Math.PI;
    this.pitch = 0.12;
    this.distance = 256;
    this.target.set(...start.origin!).add(new THREE.Vector3(0, 0, 64)).addScaledVector(this.outward(), -this.distance);
  }

  select(selection: Selection) {
    this.world?.select(selection.keys, selection.faces);
    this.tools.select(selection);
    this.redraw();
  }

  setTools(settings: ToolSettings) {
    this.linking = settings.tool === "link";
    this.tools.set(settings);
    this.canvas.style.cursor = ["select", "move", "rotate", "scale", "extrude"].includes(settings.tool) || (settings.tool === "script" && settings.script?.place === "selection") ? "default" : "crosshair";
  }

  showTools(show: boolean) {
    this.toolSurfaces = show;
    this.assets.materials.showTools(show && !this.photo);
    this.redraw();
  }

  /** Looks past the outside of walls and ceilings, into the rooms. */
  lookInside(on: boolean) {
    if (on === this.inside) return;
    this.inside = on;
    this.world?.lookInside(on);
    this.redraw();
  }

  setLook(look: Look, peek: boolean) {
    const old = this.look;
    const { light } = this.assets;
    const needed = look.lit || peek;
    const again = needed && (!(old.lit || this.peek) || look.shadows !== old.shadows || look.off !== old.off);
    [this.look, this.peek] = [look, peek];
    light.uniforms.exposure.value = 2 ** look.brightness;
    this.showLight();
    if (again) this.relight();
  }

  private showLight() {
    this.assets.light.show(this.look.lit);
    this.world?.relight();
    this.ghost?.relight();
    this.redraw();
  }

  /** Something that light depends on is different. */
  relight() {
    if (!(this.look.lit || this.peek) || !this.world) return;
    this.unlit = true;
    clearTimeout(this.better);
    if (this.lighting) return;
    this.lighting = true;
    // Several reasons at once count as one.
    setTimeout(() => void this.light());
  }

  /** Quick light first, one at a time and skipping to the newest. Good light when nothing changes for a moment. */
  private async light() {
    while (this.unlit && this.world) {
      this.unlit = false;
      this.onLight(this.assets.light.lamps, true);
      await this.loadLight(false);
    }
    this.lighting = false;
    this.better = window.setTimeout(() => {
      void this.loadLight(true).then((done) => done && this.onLight(this.assets.light.lamps, false));
    }, 250);
  }

  private async loadLight(fine: boolean): Promise<boolean> {
    const { world } = this;
    const { shadows, off } = this.look;
    try {
      const data = await loadLight({ fine, shadows, off, trying: !!this.ghost });
      // Another map was opened, or something newer comes after this.
      if (!data || !this.world || (fine && this.unlit) || (world !== this.world && this.unlit)) return false;
      this.assets.light.set(data);
      this.showLight();
      return true;
    } catch (e) {
      console.error(e);
      return false;
    }
  }

  /** The 3D view as a small picture, plain or lit. */
  snapshot(lit: boolean, width: number, height: number, type: "jpeg" | "png" = "jpeg"): string {
    const pane = this.panes.find((p) => p.id === "3d");
    const { light } = this.assets;
    if (!pane || (lit && !light.lamps)) return "";
    light.show(lit);
    this.world?.relight();
    this.renderer.setScissorTest(false);
    const { clientWidth: w, clientHeight: h } = this.canvas;
    this.renderer.setViewport(0, 0, w, h);
    this.renderer.setClearColor(this.photo ? SKY : BACK_3D);
    this.renderer.clear();
    this.draw3d({ ...pane, w, h });
    const small = document.createElement("canvas");
    [small.width, small.height] = [width, height];
    const { width: cw, height: ch } = this.canvas;
    const k = Math.min(cw / width, ch / height);
    small.getContext("2d")!.drawImage(this.canvas, (cw - width * k) / 2, (ch - height * k) / 2, width * k, height * k, 0, 0, width, height);
    light.show(this.look.lit);
    this.world?.relight();
    this.draw();
    return small.toDataURL(`image/${type}`, width > 400 ? 0.92 : 0.85);
  }

  showFloor(show: boolean) {
    this.floor.visible = show;
    this.redraw();
  }

  /** Hides everything that is not part of the map, to take its picture. Nothing can be changed meanwhile. */
  setPhoto(on: boolean) {
    if (on === this.photo) return;
    this.tools.cancel();
    this.tools.leave();
    if (on) this.endWalk();
    this.photo = on;
    (this.scene.fog as THREE.Fog).color.set(on ? SKY : BACK_3D);
    this.assets.materials.showTools(!on && this.toolSurfaces);
    if (!on) this.world?.bare(false);
    this.world?.relight();
    this.redraw();
  }

  /** The largest square in the middle of the 3D view. */
  takePhoto(size: number, type: "jpeg" | "png"): string {
    return this.snapshot(this.look.lit && !!this.assets.light.lamps, size, size, type);
  }

  /** Shows a fall at one moment. */
  showFall(fall: Fall, moment: number) {
    const { world } = this;
    if (!world) return;
    if (this.falling?.fall !== fall) {
      this.tools.cancel();
      this.tools.leave();
      world.pose(null);
      this.falling = { fall, starts: fall.keys.map((k) => world.corners(k)) };
    }
    const one = new THREE.Vector3(1, 1, 1);
    const at = fall.keys.map((key, i): [number, THREE.Matrix4] => {
      const { place, turn } = poseAt(fall, i, moment);
      return [key, new THREE.Matrix4().compose(place, turn, one.clone().multiplyScalar(world.item(key)?.scale ?? 1))];
    });
    world.pose(new Map(at));
    this.redraw();
  }

  /** Nothing can be picked or changed now. */
  private get still() {
    return !!this.falling || this.photo || !!this.trying;
  }

  /** Puts everything that fell back. */
  endFall() {
    if (!this.falling) return;
    this.falling = null;
    this.world?.pose(null);
    this.redraw();
  }

  // What sets off what

  /** `fixed` means a click goes through them, to what is behind. */
  showWires(wires: Wire[], fixed = false) {
    this.wires = wires;
    this.wiresFixed = fixed;
    this.redraw();
  }

  /** Shows the map as it would be after some time in the game, or as it is. */
  tryOut(now: Trying | null) {
    const { world } = this;
    if (!now && !this.trying) return;
    if (now?.run !== this.trying?.run) this.within.clear();
    if (now && !this.trying) {
      this.tools.cancel();
      this.tools.leave();
      this.usable = new Map(now.usable.map((key) => [key, world?.bounds([key]) ?? new THREE.Box3()]));
    }
    this.trying = now;
    world?.tryOut(new Map(now?.poses.map((p) => [p.key, p.gone ? null : matrixOf(p)]) ?? []));
    if (!now) this.canvas.style.cursor = "default";
    this.redraw();
  }

  // Walking

  get walking(): WalkStyle | null {
    return this.walker && this.style;
  }

  private get locked() {
    return document.pointerLockElement === this.canvas;
  }

  /** Whether this key moves you right now, so it does nothing else. */
  takes(e: KeyboardEvent): boolean {
    const { code } = e;
    if (this.walker && this.trying && code === "KeyE" && !document.querySelector("dialog[open]") && !(e.target instanceof HTMLElement && e.target.matches("input, textarea, select"))) return true;
    if (this.drag?.does !== "look" && !(this.walker && this.locked)) return false;
    return code in FLY || (this.walker ? FEET.test(code) : code.startsWith("Shift"));
  }

  /** Starts to walk where you look. Says whether there is a place to stand. */
  walk(style: WalkStyle): boolean {
    const { world } = this;
    if (!world || this.photo) return false;
    this.shapes.clear();
    this.solids = null;
    const walker = new Walker(() => this.walls());
    if (!this.land(walker)) return false;
    this.tools.leave();
    this.keys.clear();
    // Else Space would press the button that started this.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    [this.walker, this.style, this.moving] = [walker, style, false];
    this.distance = 256;
    if (style === "game") {
      // Not every computer lets go of the mouse. Then it stays free.
      const failed = () => {
        if (this.walker !== walker) return;
        this.style = "free";
        this.onWalk("free");
      };
      try {
        void Promise.resolve(this.canvas.requestPointerLock()).catch(failed);
      } catch {
        failed();
      }
    }
    this.onWalk(style);
    this.redraw();
    return true;
  }

  /** You fly again, from where you are. */
  endWalk() {
    if (!this.walker) return;
    this.walker = null;
    this.keys.clear();
    if (this.locked) document.exitPointerLock();
    // You are no longer in them.
    for (const key of this.within) this.useSoon(key);
    this.within.clear();
    this.onWalk(null);
    this.redraw();
  }

  private walls(): Solids {
    const world = this.world!;
    if (this.solids?.world !== world) this.solids = { world, all: new Solids(world, (path) => this.shapeOf(path)) };
    return this.solids.all;
  }

  private shapeOf(path: string): Vec3[][] | null {
    const known = this.shapes.get(path);
    if (known !== undefined) return known;
    this.shapes.set(path, null);
    const got = (parts: Vec3[][]) => {
      this.shapes.set(path, parts);
      if (this.walker) this.redraw();
    };
    propShape(path).then(got, () => got([]));
    return null;
  }

  /** Finds a place to stand: here, else at what is in the middle of the view, else where players start. */
  private land(walker: Walker): boolean {
    const world = this.world!;
    const eye = this.outward().multiplyScalar(this.distance).add(this.target);
    // Looking into a room from outside, it is the room you want to be in.
    if ((!this.inside || world.isInside(eye)) && walker.stand([eye.x, eye.y, eye.z - 64], 160)) return true;
    // The middle can be the top of a wall. Then something close to it will do.
    for (const [x, y] of [[0, 0], [0, -0.15], [-0.15, -0.1], [0.15, -0.1], [0, -0.35]]) {
      const caster = new THREE.Raycaster();
      caster.setFromCamera(new THREE.Vector2(x, y), this.camera);
      const hit = world.pick(caster.ray);
      if (!hit) continue;
      const at = hit.point.clone().addScaledVector(hit.normal, 24);
      for (const up of [1, -48, -72]) if (walker.stand([at.x, at.y, (hit.normal.z > 0.7 ? hit.point.z : at.z) + up])) return true;
    }
    for (const { label, origin, angles } of world.map.items) {
      if (!origin || !/^info_player/i.test(label) || !walker.stand([origin[0], origin[1], origin[2] + 1])) continue;
      this.yaw = THREE.MathUtils.degToRad(angles[1]) + Math.PI;
      this.pitch = 0;
      return true;
    }
    return false;
  }

  /** Walks over to something, to a side where there is room. Says whether there is one. */
  private walkTo(box: THREE.Box3): boolean {
    const middle = box.getCenter(new THREE.Vector3());
    const half = box.getSize(new THREE.Vector3()).multiplyScalar(0.5);
    const looks = this.outward();
    const from = Math.atan2(looks.y, looks.x);
    for (const away of [96, 48, 160])
      for (const turn of [0, 1, -1, 2, -2, 3, -3, 4]) {
        const a = from + (turn * Math.PI) / 4;
        const [x, y] = [middle.x + Math.cos(a) * (half.x + away), middle.y + Math.sin(a) * (half.y + away)];
        for (const z of [middle.z, box.min.z + 1, box.max.z + 1]) {
          if (!this.walker!.stand([x, y, z], 512)) continue;
          const to = middle.clone().sub(new THREE.Vector3(...this.walker!.eye));
          this.yaw = Math.atan2(to.y, to.x) + Math.PI;
          this.pitch = THREE.MathUtils.clamp(-Math.atan2(to.z, Math.hypot(to.x, to.y)), -1.5, 1.5);
          return true;
        }
      }
    return false;
  }

  /** Not while drawing, as it changes what is drawn. */
  private useSoon(key: number) {
    setTimeout(() => this.trying && this.onUse(key));
  }

  /** Uses the door or button in front of you. */
  private reach() {
    if (!this.trying) return;
    const at = this.center();
    const key = at && this.usableAt(at, REACH);
    if (key !== null) this.onUse(key);
  }

  /** The middle of the 3D view, where you point when the mouse looks. */
  private center(): At | null {
    const pane = this.panes.find((p) => p.id === "3d");
    return pane ? { pane, x: pane.x + pane.w / 2, y: pane.y + pane.h / 2, other: false } : null;
  }

  /** Walks for one picture, and puts the camera at your eyes. */
  private pace(walker: Walker, seconds: number) {
    const on = (code: string) => (this.keys.has(code) ? 1 : 0);
    const some = (name: string) => [...this.keys].some((k) => k.startsWith(name));
    const wish = this.keys.size ? { ahead: on("KeyW") - on("KeyS"), right: on("KeyD") - on("KeyA"), run: some("Shift"), duck: some("Control"), jump: this.keys.has("Space") } : REST;
    this.walls().update();
    // After a pause there is no last picture to count from.
    this.moving = walker.step(this.moving ? seconds : 1 / 60, wish, this.yaw + Math.PI, -this.pitch);
    this.target.set(...walker.eye).addScaledVector(this.outward(), -this.distance);
    if (this.trying) this.zones(walker);
    if (this.moving) this.redraw();
  }

  /** Walks into and out of zones while you try the map. */
  private zones(walker: Walker) {
    const you = new THREE.Box3(new THREE.Vector3(...walker.low), new THREE.Vector3(...walker.high));
    for (const [key, box] of this.usable) {
      if (!this.isZone(key) || box.intersectsBox(you) === this.within.has(key)) continue;
      if (!this.within.delete(key)) this.within.add(key);
      this.useSoon(key);
    }
  }

  private isZone(key: number) {
    return !!this.world?.item(key)?.label.toLowerCase().startsWith("trigger_");
  }

  /** The thing here that players can use. */
  private usableAt(at: At, reach = Infinity): number | null {
    const { world } = this;
    if (!world || at.pane.id !== "3d") return null;
    const ray = this.ray(at);
    const hit = world.pick(ray);
    if (hit && hit.point.distanceTo(ray.origin) <= reach) {
      const key = world.owner(hit.item);
      if (this.usable.has(key)) return key;
    }
    // On foot you walk into them.
    if (this.walker) return null;
    // Zones can't be seen, so it is their box that counts.
    let near = hit ? hit.point.distanceTo(ray.origin) + 8 : Infinity;
    let best: number | null = null;
    const p = new THREE.Vector3();
    for (const [key, box] of this.usable) {
      if (!this.isZone(key) || !ray.intersectBox(box, p)) continue;
      const away = p.distanceTo(ray.origin);
      if (away < near) [near, best] = [away, key];
    }
    return best;
  }

  private wireAt({ pane, x, y }: At): string | null {
    let near = 7;
    let best: string | null = null;
    const bows = this.bows().map(({ wire, points }) => ({ wire, flat: points.map((p) => this.project(pane, p)) }));
    // The ends are on the things themselves, and those you want to click too.
    if (bows.some(({ flat }) => [flat[0], flat.at(-1)].some((p) => p && Math.hypot(p[0] - x, p[1] - y) < 14))) return null;
    for (const { wire, flat } of bows) {
      for (let i = 4; i < flat.length - 3; i++) {
        const [a, b] = [flat[i - 1], flat[i]];
        if (!a || !b) continue;
        const away = distanceToLine(x, y, ...a, ...b);
        if (away < near) [near, best] = [away, wire.id];
      }
    }
    return best;
  }

  private bows() {
    const nth = counting();
    return this.wires.flatMap((wire) => {
      const [a, b] = [this.world?.middle(wire.from), this.world?.middle(wire.to)];
      return a && b ? [{ wire, points: bow(a, b, nth(wire)) }] : [];
    });
  }

  private wireMarks(): Mark[] {
    const out: Mark[] = [];
    const all = this.bows();
    for (const { wire, points } of all) {
      out.push({ kind: "line", points, color: wire.tone, wide: true, dash: wire.tone === "bad" }, { kind: "dot", point: points[0], color: wire.tone, square: true }, { kind: "dot", point: points.at(-1)!, color: wire.tone });
      // Close to what it reaches, so you can tell which is which.
      if (wire.label && (all.length <= MOST_LABELS || wire.tone === "picked")) out.push({ kind: "label", text: wire.label, point: points[Math.round(points.length * 0.7)], color: wire.tone === "plain" ? "before" : wire.tone });
    }
    for (const key of this.trying ? [...this.usable.keys()].slice(0, 200) : []) {
      const corners = boxEdges(this.usable.get(key)!);
      for (let i = 0; i < corners.length; i += 2) out.push({ kind: "line", points: [corners[i], corners[i + 1]], color: "went" });
    }
    for (const s of this.trying?.signs ?? []) {
      const point = this.world?.middle(s.key);
      if (point) out.push({ kind: "label", text: s.text, point, color: s.good ? "went" : "before" });
    }
    return out;
  }

  /** Shows for a moment where these things were, after the next change. */
  remember(keys: number[]) {
    const { world } = this;
    if (!world) return;
    const box = (key: number) => {
      const own = world.corners(key);
      return own.length ? own : boxEdges(world.bounds([key]));
    };
    this.trail = keys.slice(0, 40).map((key) => ({ key, box: box(key) }));
    clearTimeout(this.trailTimer);
    this.trailTimer = window.setTimeout(() => {
      this.trail = [];
      this.redraw();
    }, 2500);
  }

  /** Lines from where things were to where they are now. */
  private before(): Mark[] {
    const { world, falling } = this;
    if (!world) return [];
    const list = falling ? falling.fall.keys.map((key, i) => ({ key, box: falling.starts[i] })) : this.trail;
    // Many at once would hide what you want to see.
    return list.slice(0, 40).flatMap(({ key, box }): Mark[] => {
      const from = new THREE.Box3().setFromPoints(box);
      const to = world.bounds([key]);
      if (from.isEmpty() || to.isEmpty()) return [];
      const [a, b] = [from, to].map((b) => b.getCenter(new THREE.Vector3()));
      if (a.distanceTo(b) < 1) return [];
      const color = falling ? "before" : "snap";
      const lines = list.length > 12 ? [] : Array.from({ length: box.length / 2 }, (_, i): Mark => ({ kind: "line", points: [box[i * 2], box[i * 2 + 1]], color: "before", dash: true }));
      return [...lines, { kind: "line", points: [a, b], color, wide: true }, { kind: "dot", point: b, color: falling ? "before" : "main" }];
    });
  }

  /** Lets the tools use a key first. Says whether they did. */
  key(e: KeyboardEvent): boolean {
    return this.drag === null && !this.still && this.tools.key(e);
  }

  /** The thing at this place in the view. */
  thingAt(x: number, y: number): number | null {
    const pane = paneAt(this.panes, x, y);
    return pane ? this.tools.thingAt({ pane, x, y }) : null;
  }

  /** Whether dragging from here takes along what is selected, to drop it on a list. */
  carries(x: number, y: number): boolean {
    const pane = paneAt(this.panes, x, y);
    return pane?.id === "3d" && !this.still && !this.busy && this.tools.isPicked({ pane, x, y });
  }

  /** Whether you are in the middle of drawing, dragging or picking. */
  get busy() {
    return this.drag?.does === "pick" || this.tools.busy || this.still;
  }

  /** Whether the keys are flying you around right now. */
  get flying() {
    return this.drag?.does === "look";
  }

  /** Starts a tool where the mouse is, as its key does. Says whether it could. */
  act(name: Act): boolean {
    return this.drag === null && !this.still && this.tools.act(name);
  }

  /** Puts what a script shows in the map. */
  place() {
    this.tools.place();
  }

  /** Where point to point should go, typed as numbers. */
  aimPlace(to: Vec3) {
    this.tools.aimPlace(to);
  }

  endPlace() {
    this.tools.endPlace();
  }

  cancel() {
    this.tools.cancel();
  }

  // What the tools need

  sheet(material: string) {
    return sheetNow(material, () => this.tools.aimAgain());
  }

  preview(command: Command | null) {
    this.wanted = command;
    if (!command) this.dropPreview();
    else if (!this.asking) void this.ask();
  }

  commit(command: Command) {
    this.wanted = null;
    this.round++;
    const { shown } = this;
    this.onCommand(command, shown);
  }

  ground(from: THREE.Vector3, way: THREE.Vector3): Hit | null {
    for (const world of [this.ghost, this.world]) {
      const hit = world?.cast(from, way);
      if (hit && world!.isLand(hit)) return hit;
    }
    return null;
  }

  ahead(): THREE.Vector3 {
    const caster = new THREE.Raycaster();
    caster.setFromCamera(new THREE.Vector2(), this.camera);
    return this.world?.cast(caster.ray.origin, caster.ray.direction)?.point ?? this.target.clone();
  }

  fill(box: THREE.Box3) {
    this.frame(null, box);
  }

  /** Forgets the land or path that is not made yet. */
  dropLand() {
    this.tools.dropLand();
  }

  /** Puts everything back as it is in the map. */
  dropPreview() {
    this.wanted = null;
    this.round++;
    this.problem = "";
    this.clearGhost();
  }

  private clearGhost() {
    this.shown = null;
    if (!this.ghost) return;
    this.scene.remove(this.ghost.solid);
    this.flatScene.remove(this.ghost.flat);
    this.ghost.dispose();
    this.ghost = null;
    this.world?.hide([]);
    this.world?.select(this.tools.selection.keys, this.tools.selection.faces);
    this.relight();
    this.redraw();
  }

  /** Asks for one preview at a time and skips to the newest, so it never falls behind the mouse. */
  private async ask() {
    this.asking = true;
    while (this.wanted) {
      const command = this.wanted;
      const { round } = this;
      this.wanted = null;
      try {
        const { map, hide, report } = await previewMap(command);
        if (round !== this.round) continue;
        if (command.do === "script") this.onReport(report);
        const old = this.ghost;
        if (old) {
          this.scene.remove(old.solid);
          this.flatScene.remove(old.flat);
        }
        this.ghost = new World(map, this.assets);
        old?.dispose();
        this.scene.add(this.ghost.solid);
        this.flatScene.add(this.ghost.flat);
        // A hole already shows where it is, and on land you want to see the ground itself.
        this.ghost.select(["opening", "addLand", "sculpt", "path"].includes(command.do) ? [] : map.items.filter((i) => i.parent === null).map((i) => i.key), []);
        this.world?.select([], []);
        this.world?.hide(hide);
        if (this.inside) this.ghost.lookInside(true, this.world);
        this.shown = command;
        this.problem = "";
        this.relight();
      } catch (e) {
        if (round === this.round && command.do === "script") {
          // Its panel says what is wrong. An old result would only confuse.
          this.clearGhost();
          this.onReport(String(e));
        } else if (round === this.round) this.problem = String(e);
      }
      this.redraw();
    }
    this.asking = false;
  }

  ray({ pane, x, y }: At): THREE.Ray {
    if (pane.id !== "3d") {
      const v = this.flat[pane.id];
      const [a, b] = toMap(pane, v, x, y);
      const depth = 3 - v.right - v.up;
      const far = depth === 1 ? -WORLD * 2 : WORLD * 2;
      const origin = new THREE.Vector3().setComponent(v.right, a).setComponent(v.up, b).setComponent(depth, far);
      return new THREE.Ray(origin, new THREE.Vector3().setComponent(depth, -Math.sign(far)));
    }
    const caster = new THREE.Raycaster();
    caster.setFromCamera(new THREE.Vector2(((x - pane.x) / pane.w) * 2 - 1, 1 - ((y - pane.y) / pane.h) * 2), this.camera);
    return caster.ray;
  }

  project(pane: Pane, p: THREE.Vector3): [number, number] | null {
    if (pane.id !== "3d") {
      const v = this.flat[pane.id];
      const [a, b] = [p.getComponent(v.right), p.getComponent(v.up)];
      return [pane.x + pane.w / 2 + (a - v.center[0]) / v.unitsPerPx, pane.y + pane.h / 2 - (b - v.center[1]) / v.unitsPerPx];
    }
    const c = p.clone().applyMatrix4(this.camera.matrixWorldInverse);
    if (c.z > -this.camera.near) return null;
    c.applyMatrix4(this.camera.projectionMatrix);
    return [pane.x + ((c.x + 1) / 2) * pane.w, pane.y + ((1 - c.y) / 2) * pane.h];
  }

  axes(pane: Pane) {
    if (pane.id === "3d") return null;
    const { right, up } = this.flat[pane.id];
    return { right, up, depth: 3 - right - up };
  }

  scaleAt(pane: Pane, p: THREE.Vector3): number {
    if (pane.id !== "3d") return this.flat[pane.id].unitsPerPx;
    const away = Math.max(this.camera.near, -p.clone().applyMatrix4(this.camera.matrixWorldInverse).z);
    return (2 * away * Math.tan(THREE.MathUtils.degToRad(this.camera.fov / 2))) / pane.h;
  }

  /** Shows where a map leaks. An empty list hides it. */
  showLeak(points: Vec3[]) {
    this.leak = points.map((p) => new THREE.Vector3(...p));
    this.redraw();
  }

  /** Shows the block that would close a gap, and a point on the way out. */
  showGap(fill: { low: Vec3; high: Vec3 } | null, at: Vec3 | null) {
    const corner = (n: number) => new THREE.Vector3(...([0, 1, 2].map((i) => (n & (1 << i) ? fill!.high : fill!.low)[i]) as Vec3));
    const sides = fill ? [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]].map((s) => s.map(corner)) : [];
    this.gap = { sides, at: at && new THREE.Vector3(...at) };
    this.redraw();
  }

  /** Looks at one place from close by. */
  lookAt(low: Vec3, high: Vec3) {
    this.frame(null, new THREE.Box3(new THREE.Vector3(...low), new THREE.Vector3(...high)));
  }

  frameLeak() {
    if (this.leak.length) this.frame(null, new THREE.Box3().setFromPoints(this.leak).expandByScalar(64));
  }

  facing(): number {
    return THREE.MathUtils.radToDeg(this.yaw) + 180;
  }

  /** Moves every view so one thing, or the whole map, fills it. */
  frame(keys: number[] | null, place?: THREE.Box3) {
    const whole = keys === null && !place;
    const box = place ?? this.world?.bounds(keys);
    if (!box) return;
    if (box.isEmpty()) return;
    const [center, size] = [box.getCenter(new THREE.Vector3()), box.getSize(new THREE.Vector3())];
    // The whole map can't be seen on foot.
    if (this.walker && (whole || !this.walkTo(box))) this.endWalk();
    if (!this.walker) {
      this.target.copy(center);
      this.distance = THREE.MathUtils.clamp(size.length() * 0.9, 64, WORLD * 2);
      if (keys === null) this.pitch = Math.max(this.pitch, 0.45);
    }
    for (const id of ["top", "front", "side"] as const) {
      const v = this.flat[id];
      const pane = panesFor("four", this.canvas.clientWidth, this.canvas.clientHeight).find((p) => p.id === id)!;
      v.center = [center.getComponent(v.right), center.getComponent(v.up)];
      const fit = Math.max(size.getComponent(v.right) / pane.w, size.getComponent(v.up) / pane.h) * 1.15;
      v.unitsPerPx = THREE.MathUtils.clamp(fit, keys === null ? 1 / 32 : 0.25, 128);
    }
    this.redraw();
  }

  setLayout(layout: ViewLayout) {
    this.layout = layout;
    this.endDrag();
    this.resize();
  }

  dispose() {
    this.stop.abort();
    if (this.locked) document.exitPointerLock();
    this.watcher.disconnect();
    cancelAnimationFrame(this.queued);
    this.dropPreview();
    clearTimeout(this.better);
    clearTimeout(this.trailTimer);
    // The map outlives this view, so its doors go back first.
    this.world?.tryOut(new Map());
    this.world?.dispose();
    this.world = null;
    this.assets.dispose();
    this.floor.children.forEach((o) => free(o as Lines));
    this.renderer.dispose();
  }

  private resize() {
    const { clientWidth: w, clientHeight: h } = this.canvas.parentElement!;
    this.renderer.setSize(w, h);
    const { canvas } = this.overlay;
    [canvas.width, canvas.height] = [w * devicePixelRatio, h * devicePixelRatio];
    this.panes = panesFor(this.layout, w, h);
    // Drawn now, not next frame, so the picture never flickers while a panel is dragged.
    this.draw();
  }

  redraw() {
    // Asking again leaves the first one be. Something that asks every frame would never be drawn otherwise.
    this.queued ||= requestAnimationFrame(() => {
      this.queued = 0;
      this.draw();
    });
  }

  private draw() {
    const height = this.canvas.parentElement!.clientHeight;
    this.renderer.setScissorTest(false);
    this.renderer.setClearColor(0x111111);
    this.renderer.clear();
    this.renderer.setScissorTest(true);
    for (const p of this.panes) {
      const bottom = height - p.y - p.h;
      this.renderer.setViewport(p.x, bottom, p.w, p.h);
      this.renderer.setScissor(p.x, bottom, p.w, p.h);
      this.renderer.setClearColor(p.id === "3d" ? (this.photo ? SKY : BACK_3D) : BACK_FLAT);
      this.renderer.clear();
      if (p.id === "3d") this.draw3d(p);
      else this.drawFlat(p, this.flat[p.id]);
    }
    this.drawOverlay();
  }

  /** Handles, guides and sizes, drawn on top of the views. */
  private drawOverlay() {
    const c = this.overlay;
    c.setTransform(devicePixelRatio, 0, 0, devicePixelRatio, 0, 0);
    c.clearRect(0, 0, c.canvas.width, c.canvas.height);
    for (const pane of this.panes) {
      c.save();
      c.beginPath();
      c.rect(pane.x, pane.y, pane.w, pane.h);
      c.clip();
      const marks = this.photo ? [] : [...(this.falling || this.trying ? [] : this.tools.marks(pane)), ...this.before(), ...this.wireMarks()];
      if (this.leak.length && !this.photo) marks.push({ kind: "line", points: this.leak, color: "leak", wide: true }, { kind: "dot", point: this.gap.at ?? this.leak[0], color: "leak" });
      if (!this.photo) for (const points of this.gap.sides) marks.push({ kind: "line", points, color: "leak", closed: true, fill: true, wide: true });
      if (this.walker && pane.id !== "3d") {
        const eye = new THREE.Vector3(...this.walker.eye);
        marks.push({ kind: "line", points: [eye, eye.clone().addScaledVector(this.outward(), -96)], color: "main", wide: true }, { kind: "dot", point: eye, color: "main" });
      }
      // Words go last, so nothing covers them.
      const words = (m: Mark) => (m.kind === "text" ? 2 : m.kind === "label" ? 1 : 0);
      this.taken = [];
      for (const m of marks.sort((a, b) => words(a) - words(b))) this.drawMark(c, pane, m);
      if (this.walker && pane.id === "3d" && (this.locked || this.trying || this.drag?.does === "look")) cross(c, pane.x + pane.w / 2, pane.y + pane.h / 2);
      c.restore();
    }
  }

  private drawMark(c: CanvasRenderingContext2D, pane: Pane, m: Mark) {
    if (m.kind === "text") {
      const problem = this.problem || m.problem;
      const lines = [m.text, problem].filter((l): l is string => !!l);
      c.font = "600 13px 'Segoe UI', system-ui, sans-serif";
      const w = Math.max(...lines.map((l) => c.measureText(l).width)) + 16;
      const x = Math.min(m.at.x + 18, pane.x + pane.w - w - 6);
      const y = Math.min(m.at.y + 18, pane.y + pane.h - lines.length * 20 - 8);
      if (!lines.length) return;
      c.fillStyle = "#181818e6";
      c.fillRect(x, y, w, lines.length * 20 + 4);
      lines.forEach((l, i) => {
        c.fillStyle = l === problem ? "#ff9b8f" : "#ffffff";
        c.fillText(l, x + 8, y + 16 + i * 20);
      });
      return;
    }
    if (m.kind === "label") {
      const at = this.project(pane, m.point);
      if (!at) return;
      c.font = "600 12px 'Segoe UI', system-ui, sans-serif";
      const w = c.measureText(m.text).width + 14;
      // Words that would land on others go below them.
      const over = (t: number[]) => Math.abs(t[0] - at[0]) < (t[2] + w) / 2 + 2 && Math.abs(t[1] - at[1]) < 23;
      for (let hit = this.taken.find(over); hit; hit = this.taken.find(over)) at[1] = hit[1] + 24;
      this.taken.push([...at, w]);
      c.fillStyle = "#222222e6";
      c.beginPath();
      c.roundRect(at[0] - w / 2, at[1] - 11, w, 22, 5);
      c.fill();
      c.fillStyle = MARKS[m.color];
      c.fillText(m.text, at[0] - w / 2 + 7, at[1] + 4);
      return;
    }
    if (m.kind === "frame") {
      c.strokeStyle = "#ffffff";
      c.setLineDash([4, 3]);
      c.strokeRect(m.from.x, m.from.y, m.to.x - m.from.x, m.to.y - m.from.y);
      c.setLineDash([]);
      return;
    }
    c.strokeStyle = c.fillStyle = MARKS[m.color];
    if (m.kind === "dot") {
      const p = this.project(pane, m.point);
      if (!p) return;
      c.beginPath();
      c.setLineDash([]);
      if (m.color === "snap") {
        c.lineWidth = 2.5;
        c.strokeRect(p[0] - 6, p[1] - 6, 12, 12);
        return;
      }
      if (m.square) c.rect(p[0] - 6, p[1] - 6, 12, 12);
      else c.arc(...p, m.color === "main" ? 4 : 7, 0, Math.PI * 2);
      c.fill();
      return;
    }
    c.lineWidth = m.wide ? 2.5 : 1.25;
    c.setLineDash(m.dash ? [7, 5] : []);
    const points = m.points.map((p) => this.project(pane, p));
    if (m.closed && points.every((p) => p)) {
      c.beginPath();
      points.forEach((p) => c.lineTo(...p!));
      c.closePath();
      c.stroke();
      c.globalAlpha = 0.2;
      if (m.fill) c.fill();
      c.globalAlpha = 1;
      return;
    }
    // Long lines can start behind you, so each piece is cut where it passes the camera.
    const all = m.closed ? [...m.points, m.points[0]] : m.points;
    for (let i = 1; i < all.length; i++) {
      const [a, b] = this.inFront(pane, all[i - 1], all[i]);
      if (!a || !b) continue;
      c.beginPath();
      c.moveTo(...a);
      c.lineTo(...b);
      c.stroke();
    }
  }

  private inFront(pane: Pane, a: THREE.Vector3, b: THREE.Vector3) {
    if (pane.id === "3d") {
      const edge = -this.camera.near * 1.01;
      const [za, zb] = [a, b].map((p) => p.clone().applyMatrix4(this.camera.matrixWorldInverse).z);
      if (za > edge && zb < edge) a = a.clone().lerp(b, (za - edge) / (za - zb));
      if (zb > edge && za < edge) b = b.clone().lerp(a, (zb - edge) / (zb - za));
    }
    return [this.project(pane, a), this.project(pane, b)];
  }

  /** From the target towards the camera. */
  private outward() {
    const flat = Math.cos(this.pitch);
    return new THREE.Vector3(Math.cos(this.yaw) * flat, Math.sin(this.yaw) * flat, Math.sin(this.pitch));
  }

  private draw3d(p: Pane) {
    if (this.photo) this.world?.bare(true);
    const { visible } = this.floor;
    this.floor.visible = visible && !this.photo;
    this.fly();
    this.camera.position.copy(this.target).addScaledVector(this.outward(), this.distance);
    this.camera.up.set(0, 0, 1);
    this.camera.lookAt(this.target);
    this.camera.aspect = p.w / p.h;
    this.camera.updateProjectionMatrix();
    viewOf(this.camera, this.seen);
    this.world?.look(this.seen);
    this.ghost?.look(this.seen);
    this.renderer.render(this.scene, this.camera);
    this.floor.visible = visible;
  }

  private drawFlat(p: Pane, v: FlatView) {
    const halfW = (p.w / 2) * v.unitsPerPx;
    const halfH = (p.h / 2) * v.unitsPerPx;
    const [cx, cy] = v.center;
    const [l, r, b, t] = [cx - halfW, cx + halfW, cy - halfH, cy + halfH];
    const step = gridStep(v.unitsPerPx);
    const grids = [
      lines(flatGrid(l, r, b, t, step), MINOR),
      lines(flatGrid(l, r, b, t, step * 8), MAJOR),
      lines([l, 0, 0, r, 0, 0], AXES[v.right]),
      lines([0, b, 0, 0, t, 0], AXES[v.up]),
    ];
    // Later lines go on top; without this the depth buffer decides.
    grids.forEach((g, i) => {
      g.renderOrder = i;
      g.material.depthTest = false;
    });
    const scene = new THREE.Scene();
    scene.add(...grids);
    this.renderer.render(scene, new THREE.OrthographicCamera(l, r, t, b, -1, 1));
    grids.forEach(free);
    if (!this.world) return;
    const camera = new THREE.OrthographicCamera(-halfW, halfW, halfH, -halfH, 0, WORLD * 4);
    // Look along the axis this view does not show.
    const depth = 3 - v.right - v.up;
    camera.position.setComponent(v.right, cx).setComponent(v.up, cy);
    camera.position.setComponent(depth, depth === 1 ? -WORLD * 2 : WORLD * 2);
    camera.up.set(0, 0, 0).setComponent(v.up, 1);
    camera.lookAt(camera.position.clone().setComponent(depth, 0));
    this.renderer.render(this.flatScene, camera);
  }

  /** Moves the camera with the held keys, once for each picture. */
  private fly() {
    const now = performance.now();
    const seconds = Math.min(0.1, (now - this.lastFly) / 1000);
    this.lastFly = now;
    if (this.walker) return this.pace(this.walker, seconds);
    const move = new THREE.Vector3();
    for (const k of this.keys) if (k in FLY) move.add(new THREE.Vector3(...FLY[k]));
    if (this.drag?.does !== "look" || !move.lengthSq()) return;
    const back = this.outward();
    const right = new THREE.Vector3(-Math.sin(this.yaw), Math.cos(this.yaw), 0);
    const fast = [...this.keys].some((k) => k.startsWith("Shift")) ? 3 : 1;
    const step = 700 * fast * seconds;
    this.target.addScaledVector(right, move.x * step).addScaledVector(back, -move.y * step);
    this.target.z += move.z * step;
    this.target.clampScalar(-WORLD * 2, WORLD * 2);
    this.redraw();
  }

  private endDrag() {
    this.drag = null;
    if (!this.locked) this.keys.clear();
  }

  /** While a tool is busy it keeps the view it started in, even when the mouse leaves that. */
  private at(e: PointerEvent): At | null {
    if (this.locked) {
      const at = this.center();
      return at && { ...at, other: e.ctrlKey };
    }
    const pane = (this.tools.busy || this.drag?.does === "pick" ? this.held : null) ?? paneAt(this.panes, e.offsetX, e.offsetY);
    if (pane) this.held = pane;
    return pane ? { pane, x: e.offsetX, y: e.offsetY, other: e.ctrlKey } : null;
  }

  private pointerDown(e: PointerEvent) {
    const at = this.at(e);
    if (!at || this.drag || e.button > 2) return;
    // The canvas cannot take focus, so let go of whatever has it. Keys then work in the view.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    e.preventDefault();
    if (e.button === 2 && this.tools.cancel()) return;
    if (!this.locked) this.canvas.setPointerCapture(e.pointerId);
    const { pane } = at;
    const flat = pane.id !== "3d";
    const does = e.button === 0 ? "pick" : !flat && this.walker ? "look" : flat || (e.button === 1 && e.shiftKey) ? "slide" : e.button === 1 ? "turn" : "look";
    this.drag = { pane, does, x: e.offsetX, y: e.offsetY };
    if (does === "pick" && this.trying) {
      const key = this.usableAt(at, this.locked ? REACH : Infinity);
      if (key !== null) this.onUse(key);
    }
    if (does === "pick" && !this.still) {
      const wire = this.linking && !this.wiresFixed ? this.wireAt(at) : null;
      if (wire) {
        this.drag = null;
        return this.onWire(wire);
      }
      this.tools.down(at, e.shiftKey);
    }
  }

  private pointerUp(e: PointerEvent) {
    const d = this.drag;
    const at = this.at(e);
    this.endDrag();
    if (d?.does === "pick" && at && !this.still) this.tools.up(at, e.shiftKey);
  }

  private pointerMove(e: PointerEvent) {
    if (this.locked) {
      if (this.skip) return void (this.skip = false);
      this.turn(e.movementX * 0.003, e.movementY * 0.003);
      this.redraw();
      const at = this.at(e);
      if (at && !this.still) this.tools.move(at, e.shiftKey);
      return;
    }
    this.report(e.offsetX, e.offsetY);
    const d = this.drag;
    if (!d || d.does === "pick") {
      const at = this.at(e);
      if (at && this.trying) this.canvas.style.cursor = this.usableAt(at) === null ? "default" : "pointer";
      if (at && !this.still) this.tools.move(at, e.shiftKey);
      return;
    }
    const dx = e.offsetX - d.x;
    const dy = e.offsetY - d.y;
    d.x = e.offsetX;
    d.y = e.offsetY;
    if (d.pane.id !== "3d") {
      const v = this.flat[d.pane.id];
      v.center = [clamp(v.center[0] - dx * v.unitsPerPx), clamp(v.center[1] + dy * v.unitsPerPx)];
    } else if (d.does === "slide") {
      const perPx = (2 * this.distance * Math.tan(THREE.MathUtils.degToRad(this.camera.fov / 2))) / d.pane.h;
      const m = this.camera.matrixWorld.elements;
      this.target.addScaledVector(new THREE.Vector3(m[0], m[1], m[2]), -dx * perPx);
      this.target.addScaledVector(new THREE.Vector3(m[4], m[5], m[6]), dy * perPx);
      this.target.clampScalar(-WORLD, WORLD);
    } else {
      // Turning circles the target. Looking keeps the camera still and moves the target.
      const eye = this.outward().multiplyScalar(this.distance).add(this.target);
      const speed = d.does === "look" ? 0.004 : 0.006;
      this.turn(dx * speed, dy * speed);
      if (d.does === "look") this.target.copy(eye).addScaledVector(this.outward(), -this.distance);
    }
    this.redraw();
  }

  private turn(x: number, y: number) {
    this.yaw -= x;
    this.pitch = THREE.MathUtils.clamp(this.pitch + y, -1.55, 1.55);
  }

  private wheel(e: WheelEvent) {
    e.preventDefault();
    const pane = this.locked ? this.center()?.pane : paneAt(this.panes, e.offsetX, e.offsetY);
    if (!pane) return;
    // With Shift the wheel counts as sideways. With Ctrl it always zooms.
    const wheel = e.deltaY || e.deltaX;
    if (!this.drag && !this.still && wheel && !e.ctrlKey && this.tools.scroll(Math.sign(wheel), e.shiftKey)) return;
    if (this.walker && pane.id === "3d") return;
    const by = Math.exp(THREE.MathUtils.clamp(wheel, -200, 200) * 0.0015);
    if (pane.id === "3d") this.distance = THREE.MathUtils.clamp(this.distance * by, 16, WORLD * 2);
    else {
      // Keep the point under the mouse where it is.
      const v = this.flat[pane.id];
      const [x, y] = toMap(pane, v, e.offsetX, e.offsetY);
      const next = THREE.MathUtils.clamp(v.unitsPerPx * by, 1 / 32, 128);
      const k = next / v.unitsPerPx;
      v.center = [clamp(x + (v.center[0] - x) * k), clamp(y + (v.center[1] - y) * k)];
      v.unitsPerPx = next;
    }
    this.redraw();
    this.report(e.offsetX, e.offsetY);
  }

  private report(x: number, y: number) {
    const pane = paneAt(this.panes, x, y);
    if (!pane || pane.id === "3d") return this.onPointer("");
    const v = this.flat[pane.id];
    const [a, b] = toMap(pane, v, x, y);
    this.onPointer(`${"XYZ"[v.right]} ${Math.round(a)}   ${"XYZ"[v.up]} ${Math.round(b)}`);
  }
}

function toMap(p: Pane, v: FlatView, x: number, y: number): [number, number] {
  return [v.center[0] + (x - p.x - p.w / 2) * v.unitsPerPx, v.center[1] - (y - p.y - p.h / 2) * v.unitsPerPx];
}

const clamp = (n: number) => THREE.MathUtils.clamp(n, -WORLD, WORLD);

type Lines = THREE.LineSegments<THREE.BufferGeometry, THREE.LineBasicMaterial>;

function lines(points: number[], color: number): Lines {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.Float32BufferAttribute(points, 3));
  const l = new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color }));
  l.frustumCulled = false;
  return l;
}

/** A small cross with a dark edge, so it shows on everything. */
function cross(c: CanvasRenderingContext2D, x: number, y: number) {
  c.setLineDash([]);
  for (const [color, wide] of [["#000000a0", 3.5], ["#ffffff", 1.5]] as const) {
    c.strokeStyle = color;
    c.lineWidth = wide;
    c.beginPath();
    c.moveTo(x - 7, y);
    c.lineTo(x + 7, y);
    c.moveTo(x, y - 7);
    c.lineTo(x, y + 7);
    c.stroke();
  }
}

function free(l: Lines) {
  l.geometry.dispose();
  l.material.dispose();
}

/** The twelve edges of a box, two ends each. */
function boxEdges({ min, max }: THREE.Box3): THREE.Vector3[] {
  const corner = (i: number) => new THREE.Vector3(i & 1 ? max.x : min.x, i & 2 ? max.y : min.y, i & 4 ? max.z : min.z);
  return Array.from({ length: 8 }, (_, i) => [1, 2, 4].filter((n) => !(i & n)).flatMap((n) => [corner(i), corner(i | n)])).flat();
}

/** Lines on the ground every `step` units. Leaves out the axes and every `skip`, which other lines draw. */
function floorGrid(size: number, step: number, skip: number): number[] {
  const out: number[] = [];
  for (let i = -size; i <= size; i += step) {
    if (i === 0 || (skip && i % skip === 0)) continue;
    out.push(i, -size, 0, i, size, 0, -size, i, 0, size, i, 0);
  }
  return out;
}

function flatGrid(left: number, right: number, bottom: number, top: number, step: number): number[] {
  const out: number[] = [];
  for (let x = Math.ceil(left / step) * step; x <= right; x += step) out.push(x, bottom, 0, x, top, 0);
  for (let y = Math.ceil(bottom / step) * step; y <= top; y += step) out.push(left, y, 0, right, y, 0);
  return out;
}
