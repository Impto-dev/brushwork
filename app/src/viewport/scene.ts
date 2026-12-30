// Draws the 3D view and the three flat views with one renderer.
// Source's axes are used as they are: X right, Y forward, Z up, in map units.
import * as THREE from "three";
import type { MapData } from "../map";
import { gridStep, paneAt, panesFor, type Pane, type PaneId, type ViewLayout } from "./layout";
import { World } from "./world";

/** Source maps end 16384 units from the centre. */
const WORLD = 16384;
const BACK_3D = 0x393939;
const BACK_FLAT = 0x262626;
const MINOR = 0x333333;
const MAJOR = 0x454545;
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

interface FlatView {
  /** Axis numbers (0 X, 1 Y, 2 Z) that point right and up. */
  right: number;
  up: number;
  center: [number, number];
  unitsPerPx: number;
}

export class Viewport {
  onPointer: (text: string) => void = () => {};
  onPick: (item: number | null) => void = () => {};
  /** More of the map has loaded. */
  onLoad: (world: World) => void = () => {};
  world: World | null = null;
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private flatScene = new THREE.Scene();
  private floor = new THREE.Group();
  private camera = new THREE.PerspectiveCamera(70, 1, 4, WORLD * 8);
  private target = new THREE.Vector3(0, 0, 32);
  private yaw = -2.2;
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
  private drag: { pane: Pane; does: "turn" | "slide" | "look" | "pick"; x: number; y: number; moved: number } | null = null;
  /** Movement keys held while looking around. */
  private keys = new Set<string>();
  private lastFly = 0;
  private stop = new AbortController();
  private watcher: ResizeObserver;

  constructor(private canvas: HTMLCanvasElement) {
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
    this.renderer.setPixelRatio(window.devicePixelRatio);
    this.renderer.autoClear = false;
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
      if (this.drag?.does !== "look" || !(e.code in FLY || e.code.startsWith("Shift"))) return;
      e.preventDefault();
      if (e.type === "keyup") this.keys.delete(e.code);
      else this.keys.add(e.code);
      this.redraw();
    };
    window.addEventListener("keydown", held, { signal: this.stop.signal });
    window.addEventListener("keyup", held, { signal: this.stop.signal });
    window.addEventListener("blur", () => this.endDrag(), { signal: this.stop.signal });
    on("pointercancel", () => this.endDrag());
    on("pointerleave", () => this.onPointer(""));
    on("wheel", (e) => this.wheel(e), false);
    this.watcher = new ResizeObserver(() => this.resize());
    this.watcher.observe(canvas.parentElement!);
    this.resize();
  }

  setMap(map: MapData | null) {
    if (this.world) {
      this.scene.remove(this.world.solid);
      this.flatScene.remove(this.world.flat);
      this.world.dispose();
    }
    this.world = null;
    this.floor.visible = !map;
    if (!map) return this.redraw();
    const world = new World(map, Math.min(8, this.renderer.capabilities.getMaxAnisotropy()), () => {
      this.onLoad(world);
      this.redraw();
    });
    this.world = world;
    this.scene.add(world.solid);
    this.flatScene.add(world.flat);
    this.frame(null);
    // Start where a player would, if the map says where that is.
    const start = map.items.find((i) => i.label.startsWith("info_player") && i.origin);
    if (start) {
      this.yaw = THREE.MathUtils.degToRad(start.angles[1]) + Math.PI;
      this.pitch = 0.12;
      this.distance = 256;
      this.target.set(...start.origin!).add(new THREE.Vector3(0, 0, 64)).addScaledVector(this.outward(), -this.distance);
    }
    this.onLoad(world);
    this.redraw();
  }

  select(item: number | null) {
    this.world?.select(item);
    this.redraw();
  }

  showTools(show: boolean) {
    this.world?.showTools(show);
    this.redraw();
  }

  /** Moves every view so one thing, or the whole map, fills it. */
  frame(item: number | null) {
    if (!this.world) return;
    const box = this.world.bounds(item);
    if (box.isEmpty()) return;
    const [center, size] = [box.getCenter(new THREE.Vector3()), box.getSize(new THREE.Vector3())];
    this.target.copy(center);
    this.distance = THREE.MathUtils.clamp(size.length() * 0.9, 64, WORLD * 2);
    if (item === null) this.pitch = Math.max(this.pitch, 0.45);
    for (const id of ["top", "front", "side"] as const) {
      const v = this.flat[id];
      const pane = panesFor("four", this.canvas.clientWidth, this.canvas.clientHeight).find((p) => p.id === id)!;
      v.center = [center.getComponent(v.right), center.getComponent(v.up)];
      const fit = Math.max(size.getComponent(v.right) / pane.w, size.getComponent(v.up) / pane.h) * 1.15;
      v.unitsPerPx = THREE.MathUtils.clamp(fit, item === null ? 1 / 32 : 0.25, 128);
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
    this.watcher.disconnect();
    cancelAnimationFrame(this.queued);
    this.world?.dispose();
    this.floor.children.forEach((o) => free(o as Lines));
    this.renderer.dispose();
  }

  private resize() {
    const { clientWidth: w, clientHeight: h } = this.canvas.parentElement!;
    this.renderer.setSize(w, h);
    this.panes = panesFor(this.layout, w, h);
    // Drawn now, not next frame, so the picture never flickers while a panel is dragged.
    this.draw();
  }

  private redraw() {
    cancelAnimationFrame(this.queued);
    this.queued = requestAnimationFrame(() => this.draw());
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
      this.renderer.setClearColor(p.id === "3d" ? BACK_3D : BACK_FLAT);
      this.renderer.clear();
      if (p.id === "3d") this.draw3d(p);
      else this.drawFlat(p, this.flat[p.id]);
    }
  }

  /** From the target towards the camera. */
  private outward() {
    const flat = Math.cos(this.pitch);
    return new THREE.Vector3(Math.cos(this.yaw) * flat, Math.sin(this.yaw) * flat, Math.sin(this.pitch));
  }

  private draw3d(p: Pane) {
    this.fly();
    this.camera.position.copy(this.target).addScaledVector(this.outward(), this.distance);
    this.camera.up.set(0, 0, 1);
    this.camera.lookAt(this.target);
    this.camera.aspect = p.w / p.h;
    this.camera.updateProjectionMatrix();
    this.renderer.render(this.scene, this.camera);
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
    this.keys.clear();
  }

  private pointerDown(e: PointerEvent) {
    const pane = paneAt(this.panes, e.offsetX, e.offsetY);
    if (!pane || this.drag || e.button > 2) return;
    // The canvas cannot take focus, so let go of whatever has it. Keys then work in the view.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    e.preventDefault();
    this.canvas.setPointerCapture(e.pointerId);
    const flat = pane.id !== "3d";
    const does = e.button === 0 ? "pick" : flat || (e.button === 1 && e.shiftKey) ? "slide" : e.button === 1 ? "turn" : "look";
    this.drag = { pane, does, x: e.offsetX, y: e.offsetY, moved: 0 };
  }

  private pointerUp(e: PointerEvent) {
    const d = this.drag;
    this.endDrag();
    if (!d || d.does !== "pick" || d.moved > 4 || !this.world) return;
    const { pane } = d;
    if (pane.id !== "3d") {
      const v = this.flat[pane.id];
      const [x, y] = toMap(pane, v, e.offsetX, e.offsetY);
      return this.onPick(this.world.pickFlat(v.right, v.up, x, y, 6 * v.unitsPerPx));
    }
    const ray = new THREE.Raycaster();
    const at = new THREE.Vector2(((e.offsetX - pane.x) / pane.w) * 2 - 1, 1 - ((e.offsetY - pane.y) / pane.h) * 2);
    ray.setFromCamera(at, this.camera);
    this.onPick(this.world.pick(ray));
  }

  private pointerMove(e: PointerEvent) {
    this.report(e.offsetX, e.offsetY);
    const d = this.drag;
    if (!d) return;
    const dx = e.offsetX - d.x;
    const dy = e.offsetY - d.y;
    d.x = e.offsetX;
    d.y = e.offsetY;
    d.moved += Math.abs(dx) + Math.abs(dy);
    if (d.does === "pick") return;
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
      this.yaw -= dx * speed;
      this.pitch = THREE.MathUtils.clamp(this.pitch + dy * speed, -1.55, 1.55);
      if (d.does === "look") this.target.copy(eye).addScaledVector(this.outward(), -this.distance);
    }
    this.redraw();
  }

  private wheel(e: WheelEvent) {
    e.preventDefault();
    const pane = paneAt(this.panes, e.offsetX, e.offsetY);
    if (!pane) return;
    const by = Math.exp(THREE.MathUtils.clamp(e.deltaY, -200, 200) * 0.0015);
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

function free(l: Lines) {
  l.geometry.dispose();
  l.material.dispose();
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
