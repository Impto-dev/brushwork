// Draws the 3D view and the three flat views with one renderer.
// Source's axes are used as they are: X right, Y forward, Z up, in map units.
import * as THREE from "three";
import { gridStep, paneAt, panesFor, type Pane, type PaneId, type ViewLayout } from "./layout";

/** Source maps end 16384 units from the centre. */
const WORLD = 16384;
const BACK_3D = 0x393939;
const BACK_FLAT = 0x262626;
const MINOR = 0x333333;
const MAJOR = 0x454545;
const AXES = [0x9c3b4a, 0x5f8a2b, 0x35659f];

interface FlatView {
  /** Axis numbers (0 X, 1 Y, 2 Z) that point right and up. */
  right: number;
  up: number;
  center: [number, number];
  unitsPerPx: number;
}

export class Viewport {
  onPointer: (text: string) => void = () => {};
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(60, 1, 4, WORLD * 4);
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
  private drag: { pane: Pane; pan: boolean; x: number; y: number } | null = null;
  private stop = new AbortController();
  private watcher: ResizeObserver;

  constructor(private canvas: HTMLCanvasElement) {
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
    this.renderer.setPixelRatio(window.devicePixelRatio);
    this.renderer.autoClear = false;
    this.scene.fog = new THREE.Fog(BACK_3D, 1500, 7000);
    this.scene.add(
      lines(floorGrid(8192, 64, 512), 0x474747),
      lines(floorGrid(8192, 512, 0), 0x585858),
      lines([-WORLD, 0, 0, WORLD, 0, 0], AXES[0]),
      lines([0, -WORLD, 0, 0, WORLD, 0], AXES[1]),
    );

    const on = <K extends keyof HTMLElementEventMap>(type: K, fn: (e: HTMLElementEventMap[K]) => void, passive = true) =>
      canvas.addEventListener(type, fn, { signal: this.stop.signal, passive });
    on("pointerdown", (e) => this.pointerDown(e), false);
    on("pointermove", (e) => this.pointerMove(e));
    on("pointerup", () => (this.drag = null));
    on("pointercancel", () => (this.drag = null));
    on("pointerleave", () => this.onPointer(""));
    on("wheel", (e) => this.wheel(e), false);
    this.watcher = new ResizeObserver(() => this.resize());
    this.watcher.observe(canvas.parentElement!);
    this.resize();
  }

  setLayout(layout: ViewLayout) {
    this.layout = layout;
    this.drag = null;
    this.resize();
  }

  dispose() {
    this.stop.abort();
    this.watcher.disconnect();
    cancelAnimationFrame(this.queued);
    this.scene.children.forEach((o) => free(o as Lines));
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

  private draw3d(p: Pane) {
    const flat = Math.cos(this.pitch) * this.distance;
    this.camera.position.set(
      this.target.x + Math.cos(this.yaw) * flat,
      this.target.y + Math.sin(this.yaw) * flat,
      this.target.z + Math.sin(this.pitch) * this.distance,
    );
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
  }

  private pointerDown(e: PointerEvent) {
    const pane = paneAt(this.panes, e.offsetX, e.offsetY);
    if (!pane || e.button !== 1) return;
    e.preventDefault();
    this.canvas.setPointerCapture(e.pointerId);
    this.drag = { pane, pan: e.shiftKey || pane.id !== "3d", x: e.offsetX, y: e.offsetY };
  }

  private pointerMove(e: PointerEvent) {
    this.report(e.offsetX, e.offsetY);
    const d = this.drag;
    if (!d) return;
    const dx = e.offsetX - d.x;
    const dy = e.offsetY - d.y;
    d.x = e.offsetX;
    d.y = e.offsetY;
    if (d.pane.id !== "3d") {
      const v = this.flat[d.pane.id];
      v.center = [clamp(v.center[0] - dx * v.unitsPerPx), clamp(v.center[1] + dy * v.unitsPerPx)];
    } else if (d.pan) {
      const perPx = (2 * this.distance * Math.tan(THREE.MathUtils.degToRad(this.camera.fov / 2))) / d.pane.h;
      const m = this.camera.matrixWorld.elements;
      this.target.addScaledVector(new THREE.Vector3(m[0], m[1], m[2]), -dx * perPx);
      this.target.addScaledVector(new THREE.Vector3(m[4], m[5], m[6]), dy * perPx);
      this.target.clampScalar(-WORLD, WORLD);
    } else {
      this.yaw -= dx * 0.006;
      this.pitch = THREE.MathUtils.clamp(this.pitch + dy * 0.006, -1.55, 1.55);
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
