// The open map as things to draw, pick and highlight.
import * as THREE from "three";
import { isTool, loadModel, type Item, type MapData } from "../map";
import { Materials, Queue } from "./materials";

const SELECTED = 0xff9a3c;
const MARK = 16;

export class World {
  /** For the 3D view. */
  readonly solid = new THREE.Group();
  /** For the flat views. */
  readonly flat = new THREE.Group();
  readonly materials: Materials;
  private brushes: THREE.Mesh;
  private marks: THREE.InstancedMesh | null = null;
  private markItems: number[] = [];
  private modelMeshes = new Map<THREE.InstancedMesh, number[]>();
  /** Corners of each prop's box, once its model has loaded. */
  private modelLines = new Map<number, Float32Array>();
  private missingModels: string[] = [];
  private highlight = [new THREE.Group(), new THREE.Group()];
  private queue = new Queue(4);
  private stopped = false;
  private selected: number | null = null;
  private round = 0;

  constructor(
    readonly map: MapData,
    anisotropy: number,
    private onChange: () => void,
  ) {
    this.materials = new Materials(anisotropy);
    this.materials.onChange = onChange;
    this.brushes = this.makeBrushes();
    this.solid.add(this.brushes);
    this.makeMarks();
    this.loadModels(map.items.keys());
    this.flat.add(this.makeLines());
    this.solid.add(this.highlight[0]);
    this.flat.add(this.highlight[1]);
  }

  /** Clips, triggers, sky and other surfaces you never see in the game. */
  showTools(show: boolean) {
    this.map.batches.forEach((b, i) => {
      if (isTool(this.map.materials[b.material])) (this.brushes.material as THREE.Material[])[i].visible = show;
    });
  }

  retryMissing() {
    this.round++;
    this.materials.retryMissing();
    const again = new Set(this.missingModels);
    this.missingModels = [];
    this.loadModels([...this.map.items.keys()].filter((i) => again.has(this.map.items[i].model)));
  }

  missing() {
    return { ...this.materials.counts(), models: this.missingModels };
  }

  select(index: number | null) {
    this.selected = index;
    for (const g of this.highlight) {
      g.children.forEach((c) => (c as THREE.LineSegments).geometry.dispose());
      g.clear();
    }
    if (index === null) return;
    const { items, edges } = this.map;
    const parts = this.modelLines.has(index)
      ? [this.modelLines.get(index)!]
      : [items[index], ...items.filter((i) => i.parent === index)].map((i) => edges.subarray(i.edges[0] * 6, (i.edges[0] + i.edges[1]) * 6));
    const points = new Float32Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) {
      points.set(p, at);
      at += p.length;
    }
    for (const g of this.highlight) {
      const geometry = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(points, 3));
      const line = new THREE.LineSegments(geometry, new THREE.LineBasicMaterial({ color: SELECTED, depthTest: false, transparent: true, fog: false }));
      line.renderOrder = 10;
      g.add(line);
    }
  }

  /** What the ray hits first, as something you can select. */
  pick(ray: THREE.Raycaster): number | null {
    for (const hit of ray.intersectObjects([this.brushes, ...(this.marks ? [this.marks] : []), ...this.modelMeshes.keys()], false)) {
      if (hit.object === this.brushes) {
        const material = (this.brushes.material as THREE.Material[])[hit.face!.materialIndex];
        if (material.visible) return this.owner(this.faceItem(hit.faceIndex! * 3));
      } else {
        const list = hit.object === this.marks ? this.markItems : this.modelMeshes.get(hit.object as THREE.InstancedMesh)!;
        return list[hit.instanceId!];
      }
    }
    return null;
  }

  /** The nearest line in a flat view. `a` and `b` are the axes it shows. */
  pickFlat(a: number, b: number, x: number, y: number, reach: number): number | null {
    const { items, edges } = this.map;
    let best: number | null = null;
    let near = reach;
    let size = Infinity;
    items.forEach((item, index) => {
      if (item.hidden || x < item.low[a] - reach || x > item.high[a] + reach || y < item.low[b] - reach || y > item.high[b] + reach) return;
      const area = (item.high[a] - item.low[a]) * (item.high[b] - item.low[b]);
      for (let e = item.edges[0]; e < item.edges[0] + item.edges[1]; e++) {
        const i = e * 6;
        const d = distanceToLine(x, y, edges[i + a], edges[i + b], edges[i + 3 + a], edges[i + 3 + b]);
        // Lines often lie on top of each other. The smaller thing is the harder one to reach.
        if (d < near - 1e-3 || (d <= near + 1e-3 && d < reach && area < size)) {
          near = Math.min(d, near);
          size = area;
          best = index;
        }
      }
    });
    return best === null ? null : this.owner(best);
  }

  bounds(index: number | null): THREE.Box3 {
    const box = new THREE.Box3();
    if (index !== null) {
      const lines = this.modelLines.get(index);
      if (lines) return box.setFromArray(lines);
      const { low, high } = this.map.items[index];
      return box.set(new THREE.Vector3(...low), new THREE.Vector3(...high));
    }
    // Sky and clip brushes reach far past what you see, so they only count when nothing else is there.
    const tool = (i: Item) => i.kind === "brush" && i.materials.every((m) => isTool(this.map.materials[m]));
    const visible = this.map.items.filter((i) => !i.hidden);
    const seen = visible.filter((i) => !tool(i));
    for (const i of seen.length ? seen : visible) {
      box.expandByPoint(new THREE.Vector3(...i.low)).expandByPoint(new THREE.Vector3(...i.high));
    }
    return box;
  }

  dispose() {
    this.stopped = true;
    this.select(null);
    this.materials.dispose();
    for (const group of [this.solid, this.flat])
      group.traverse((o) => {
        if (o instanceof THREE.Mesh || o instanceof THREE.LineSegments) o.geometry.dispose();
        if (o instanceof THREE.InstancedMesh) o.dispose();
      });
  }

  private owner = (index: number) => this.map.items[index].parent ?? index;

  /** Sides are in index order, so halve the list until the right one is left. */
  private faceItem(index: number): number {
    const f = this.map.faces;
    let low = 0;
    let high = f.length / 3 - 1;
    while (low < high) {
      const mid = (low + high + 1) >> 1;
      if (f[mid * 3 + 1] <= index) low = mid;
      else high = mid - 1;
    }
    return f[low * 3];
  }

  private makeBrushes() {
    const { vertices, indices, batches, materials } = this.map;
    const g = new THREE.BufferGeometry();
    const data = new THREE.InterleavedBuffer(vertices, 9);
    g.setAttribute("position", new THREE.InterleavedBufferAttribute(data, 3, 0));
    g.setAttribute("normal", new THREE.InterleavedBufferAttribute(data, 3, 3));
    g.setAttribute("uv", new THREE.InterleavedBufferAttribute(data, 2, 6));
    g.setAttribute("blend", new THREE.InterleavedBufferAttribute(data, 1, 8));
    g.setIndex(new THREE.BufferAttribute(indices, 1));
    batches.forEach((b, i) => g.addGroup(b.start, b.count, i));
    return new THREE.Mesh(g, batches.map((b) => this.materials.get(materials[b.material], true)));
  }

  /** A coloured box for every entity that is just a point. */
  private makeMarks() {
    this.map.items.forEach((item, i) => {
      if (item.kind === "entity" && item.origin && item.edges[1] > 0 && !item.hidden) this.markItems.push(i);
    });
    if (!this.markItems.length) return;
    const marks = new THREE.InstancedMesh(new THREE.BoxGeometry(MARK, MARK, MARK), new THREE.MeshLambertMaterial({ fog: false }), this.markItems.length);
    const at = new THREE.Matrix4();
    this.markItems.forEach((item, i) => {
      marks.setMatrixAt(i, at.makeTranslation(...this.map.items[item].origin!));
      marks.setColorAt(i, new THREE.Color(colorOf(this.map.items[item])));
    });
    this.marks = marks;
    this.solid.add(marks);
  }

  private loadModels(indexes: Iterable<number>) {
    const groups = new Map<string, number[]>();
    for (const i of indexes) {
      const { model, skin, origin, hidden } = this.map.items[i];
      if (!model || !origin || hidden) continue;
      const key = `${skin} ${model}`;
      groups.set(key, [...(groups.get(key) ?? []), i]);
    }
    for (const list of groups.values()) this.queue.add(() => this.loadModel(list));
  }

  private async loadModel(list: number[]): Promise<void> {
    if (this.stopped) return;
    const { model, skin } = this.map.items[list[0]];
    const round = this.round;
    const data = await loadModel(model, skin).catch(() => null);
    if (this.stopped) return;
    if (!data) {
      if (round !== this.round) return this.loadModel(list);
      this.missingModels.push(model);
      return this.onChange();
    }
    if (!data.meshes.length) return;
    const g = new THREE.BufferGeometry();
    const buffer = new THREE.InterleavedBuffer(data.vertices, 8);
    g.setAttribute("position", new THREE.InterleavedBufferAttribute(buffer, 3, 0));
    g.setAttribute("normal", new THREE.InterleavedBufferAttribute(buffer, 3, 3));
    g.setAttribute("uv", new THREE.InterleavedBufferAttribute(buffer, 2, 6));
    g.setIndex(new THREE.BufferAttribute(data.indices, 1));
    data.meshes.forEach((m, i) => g.addGroup(m.start, m.count, i));
    g.computeBoundingBox();
    const mesh = new THREE.InstancedMesh(g, data.meshes.map((m) => this.materials.get(m.material, false)), list.length);
    const at = new THREE.Matrix4();
    list.forEach((index, i) => {
      const item = this.map.items[index];
      mesh.setMatrixAt(i, placement(item, at));
      this.modelLines.set(index, boxLines(g.boundingBox!, at));
      // The model takes the place of the plain box.
      this.marks?.setMatrixAt(this.markItems.indexOf(index), HIDDEN);
    });
    if (this.marks) {
      this.marks.instanceMatrix.needsUpdate = true;
      this.marks.boundingSphere = null;
    }
    this.modelMeshes.set(mesh, list);
    this.solid.add(mesh);
    if (this.selected !== null && list.includes(this.selected)) this.select(this.selected);
    this.onChange();
  }

  /** Outlines for the flat views. Brushes that belong to an entity get their own colour. */
  private makeLines() {
    const { edges, items } = this.map;
    const colors = new Uint8Array(edges.length);
    const shown = new Uint32Array(edges.length / 3);
    let count = 0;
    const c = new THREE.Color();
    for (const item of items) {
      c.set(item.kind === "entity" ? colorOf(item) : item.parent === null ? 0xa8a8a8 : 0x6fa3d8);
      for (let v = item.edges[0] * 2; v < (item.edges[0] + item.edges[1]) * 2; v++) {
        colors.set([c.r * 255, c.g * 255, c.b * 255], v * 3);
        if (!item.hidden) shown[count++] = v;
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(edges, 3));
    g.setAttribute("color", new THREE.BufferAttribute(colors, 3, true));
    g.setIndex(new THREE.BufferAttribute(shown.subarray(0, count), 1));
    const line = new THREE.LineSegments(g, new THREE.LineBasicMaterial({ vertexColors: true, depthTest: false }));
    line.frustumCulled = false;
    return line;
  }
}

const HIDDEN = new THREE.Matrix4().makeScale(0, 0, 0);

/** Source turns by roll, then pitch, then yaw. */
export function placement(item: Pick<Item, "origin" | "angles" | "scale">, out = new THREE.Matrix4()): THREE.Matrix4 {
  const [pitch, yaw, roll] = item.angles.map(THREE.MathUtils.degToRad);
  const turn = new THREE.Quaternion().setFromEuler(new THREE.Euler(roll, pitch, yaw, "ZYX"));
  return out.compose(new THREE.Vector3(...(item.origin ?? [0, 0, 0])), turn, new THREE.Vector3().setScalar(item.scale));
}

function boxLines(box: THREE.Box3, at: THREE.Matrix4): Float32Array {
  const out: number[] = [];
  const corner = (i: number) =>
    new THREE.Vector3(i & 1 ? box.max.x : box.min.x, i & 2 ? box.max.y : box.min.y, i & 4 ? box.max.z : box.min.z).applyMatrix4(at);
  for (let i = 0; i < 8; i++) for (const n of [1, 2, 4]) if (!(i & n)) out.push(...corner(i).toArray(), ...corner(i | n).toArray());
  return new Float32Array(out);
}

export function distanceToLine(x: number, y: number, x1: number, y1: number, x2: number, y2: number): number {
  const [dx, dy] = [x2 - x1, y2 - y1];
  const length = dx * dx + dy * dy;
  const t = length ? Math.min(1, Math.max(0, ((x - x1) * dx + (y - y1) * dy) / length)) : 0;
  return Math.hypot(x - x1 - t * dx, y - y1 - t * dy);
}

function colorOf({ label }: Item): number {
  if (label.startsWith("light") || label.includes("spotlight")) return 0xf5d04c;
  if (label.startsWith("info_player") || label.startsWith("gmod_player")) return 0x55c955;
  if (label.startsWith("prop_")) return 0xb0b0b0;
  if (label.startsWith("info_node") || label.startsWith("info_hint")) return 0x5f8fbf;
  return 0xc06bc9;
}
