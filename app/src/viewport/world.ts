// One version of the map, or a preview of a change, as things to draw, pick and highlight.
import * as THREE from "three";
import type { FaceId } from "../commands";
import { isTool, type Item, type MapData } from "../map";
import type { Assets, Model } from "./assets";

const SELECTED = 0xff9a3c;
const MARK = 16;
const HIDDEN = new THREE.Matrix4().makeScale(0, 0, 0);

export interface Hit {
  /** What was hit, as a place in `items`. A brush, even when it belongs to an entity. */
  item: number;
  /** Which side of the brush, or -1. */
  side: number;
  point: THREE.Vector3;
  normal: THREE.Vector3;
}

export class World {
  /** For the 3D view. */
  readonly solid = new THREE.Group();
  /** For the flat views. */
  readonly flat = new THREE.Group();
  private brushes: THREE.Mesh<THREE.BufferGeometry, THREE.Material[]>;
  private lines: THREE.LineSegments;
  private marks: THREE.InstancedMesh | null = null;
  private markItems: number[] = [];
  private models = new Map<THREE.InstancedMesh, number[]>();
  /** Items whose model has not arrived yet. */
  private waiting: number[] = [];
  private missingModels = new Set<string>();
  /** Corners of each prop's box, once its model has loaded. */
  private modelLines = new Map<number, Float32Array>();
  private highlight = [new THREE.Group(), new THREE.Group()];
  private places = new Map<number, number>();
  private hidden = new Set<number>();
  private picked: { keys: number[]; faces: FaceId[] } = { keys: [], faces: [] };

  constructor(
    readonly map: MapData,
    private assets: Assets,
  ) {
    map.items.forEach((item, i) => this.places.set(item.key, i));
    this.brushes = this.makeBrushes();
    this.lines = this.makeLines();
    this.makeMarks();
    map.items.forEach((item, i) => item.model && item.origin && !item.hidden && this.waiting.push(i));
    this.solid.add(this.brushes, this.highlight[0]);
    this.flat.add(this.lines, this.highlight[1]);
    this.update();
  }

  item(key: number): Item | undefined {
    const at = this.places.get(key);
    return at === undefined ? undefined : this.map.items[at];
  }

  /** Puts in models that have arrived since last time. */
  update() {
    const ready = new Map<Model, number[]>();
    this.missingModels.clear();
    this.waiting = this.waiting.filter((i) => {
      const { model: path, skin } = this.map.items[i];
      const model = this.assets.model(path, skin);
      if (model) ready.set(model, [...(ready.get(model) ?? []), i]);
      else if (model === null) this.missingModels.add(path);
      return !model;
    });
    for (const [model, list] of ready) this.addModel(model, list);
    if (ready.size) this.drawHighlight();
  }

  missing() {
    return { ...this.assets.materials.counts(), models: [...this.missingModels] };
  }

  /** Leaves these out, while a preview shows them changed. */
  hide(keys: number[]) {
    const { items, faces, indices } = this.map;
    const all = new Set(keys);
    const now = new Set<number>();
    items.forEach((item, i) => {
      if (all.has(item.key) || (item.parent !== null && all.has(items[item.parent].key))) now.add(i);
    });
    if (now.size === this.hidden.size && [...now].every((i) => this.hidden.has(i))) return;
    this.hidden = now;
    const index = this.brushes.geometry.index!;
    (index.array as Uint32Array).set(indices);
    for (let f = 0; f < faces.length; f += 4) if (now.has(faces[f])) (index.array as Uint32Array).fill(0, faces[f + 1], faces[f + 1] + faces[f + 2]);
    index.needsUpdate = true;
    this.fillLines(this.lines.geometry);
    this.placeMarks();
    for (const [mesh, list] of this.models) this.placeModels(mesh, list);
  }

  select(keys: number[], faces: FaceId[]) {
    this.picked = { keys, faces };
    this.drawHighlight();
  }

  /** Everything the ray goes through, nearest first. */
  pick(ray: THREE.Ray): Hit | null {
    const caster = new THREE.Raycaster(ray.origin, ray.direction);
    for (const hit of caster.intersectObjects([this.brushes, ...(this.marks ? [this.marks] : []), ...this.models.keys()], false)) {
      const normal = hit.face?.normal.clone() ?? new THREE.Vector3(0, 0, 1);
      if (hit.object === this.brushes) {
        if (!this.brushes.material[hit.face!.materialIndex].visible) continue;
        const [item, side] = this.faceAt(hit.faceIndex! * 3);
        return { item, side, point: hit.point, normal };
      }
      const mesh = hit.object as THREE.InstancedMesh;
      const list = mesh === this.marks ? this.markItems : this.models.get(mesh)!;
      const at = new THREE.Matrix4();
      mesh.getMatrixAt(hit.instanceId!, at);
      return { item: list[hit.instanceId!], side: -1, point: hit.point, normal: normal.transformDirection(at) };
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
    return best;
  }

  /** What you select when you click this: a brush of a door selects the door. */
  owner(item: number): number {
    return this.map.items[this.map.items[item].parent ?? item].key;
  }

  /** Keys of everything completely inside a rectangle of a flat view. */
  inside(a: number, b: number, low: [number, number], high: [number, number]): number[] {
    const fits = (i: Item) => !i.hidden && i.parent === null && i.low[a] >= low[0] && i.high[a] <= high[0] && i.low[b] >= low[1] && i.high[b] <= high[1];
    return this.map.items.filter(fits).map((i) => i.key);
  }

  /** Corners of one side, in order around it. */
  outline(face: FaceId): THREE.Vector3[] {
    const { faces, indices, vertices } = this.map;
    const item = this.places.get(face.key);
    for (let f = 0; f < faces.length; f += 4) {
      if (faces[f] !== item || faces[f + 3] !== face.side) continue;
      const ids = [...new Set(indices.subarray(faces[f + 1], faces[f + 1] + faces[f + 2]))];
      return ids.map((i) => new THREE.Vector3().fromArray(vertices, i * 9));
    }
    return [];
  }

  bounds(keys: number[] | null): THREE.Box3 {
    const box = new THREE.Box3();
    if (keys) {
      for (const key of keys) {
        const at = this.places.get(key);
        if (at === undefined) continue;
        const lines = this.modelLines.get(at);
        if (lines) box.union(new THREE.Box3().setFromArray(lines));
        else this.grow(box, this.map.items[at]);
      }
      return box;
    }
    // Sky and clip brushes reach far past what you see, so they only count when nothing else is there.
    const tool = (i: Item) => i.kind === "brush" && i.materials.every((m) => isTool(this.map.materials[m]));
    const visible = this.map.items.filter((i) => !i.hidden);
    const seen = visible.filter((i) => !tool(i));
    for (const i of seen.length ? seen : visible) this.grow(box, i);
    return box;
  }

  dispose() {
    this.clearHighlight();
    this.brushes.geometry.dispose();
    this.lines.geometry.dispose();
    (this.lines.material as THREE.Material).dispose();
    if (this.marks) {
      this.marks.geometry.dispose();
      (this.marks.material as THREE.Material).dispose();
      this.marks.dispose();
    }
    // Geometry and materials of models belong to `Assets`.
    for (const m of this.models.keys()) m.dispose();
  }

  private grow(box: THREE.Box3, item: Item) {
    box.expandByPoint(new THREE.Vector3(...item.low)).expandByPoint(new THREE.Vector3(...item.high));
  }

  /** Sides are in index order, so halve the list until the right one is left. */
  private faceAt(index: number): [item: number, side: number] {
    const f = this.map.faces;
    let low = 0;
    let high = f.length / 4 - 1;
    while (low < high) {
      const mid = (low + high + 1) >> 1;
      if (f[mid * 4 + 1] <= index) low = mid;
      else high = mid - 1;
    }
    return [f[low * 4], f[low * 4 + 3]];
  }

  private clearHighlight() {
    for (const g of this.highlight) {
      for (const c of g.children as THREE.Mesh[]) {
        c.geometry.dispose();
        (c.material as THREE.Material).dispose();
      }
      g.clear();
    }
  }

  private drawHighlight() {
    this.clearHighlight();
    const { items, edges } = this.map;
    const { keys, faces } = this.picked;
    const chosen = new Set(keys.map((k) => this.places.get(k)));
    const parts: Float32Array[] = [];
    if (chosen.size)
      items.forEach((item, i) => {
        if (!chosen.has(i) && (item.parent === null || !chosen.has(item.parent))) return;
        parts.push(this.modelLines.get(i) ?? edges.subarray(item.edges[0] * 6, (item.edges[0] + item.edges[1]) * 6));
      });
    const triangles: number[] = [];
    for (const f of faces) {
      const corners = this.outline(f);
      parts.push(new Float32Array(corners.flatMap((c, i) => [...c.toArray(), ...corners[(i + 1) % corners.length].toArray()])));
      for (let i = 2; i < corners.length; i++) for (const c of [corners[0], corners[i - 1], corners[i]]) triangles.push(...c.toArray());
    }
    const points = new Float32Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) {
      points.set(p, at);
      at += p.length;
    }
    if (!points.length) return;
    const style = { color: SELECTED, transparent: true, fog: false, depthTest: false };
    const shape = (data: Float32Array) => new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(data, 3));
    for (const g of this.highlight) g.add(new THREE.LineSegments(shape(points), new THREE.LineBasicMaterial(style)));
    if (triangles.length)
      this.highlight[0].add(new THREE.Mesh(shape(new Float32Array(triangles)), new THREE.MeshBasicMaterial({ ...style, opacity: 0.3, depthTest: true, depthWrite: false })));
    for (const g of this.highlight) for (const c of g.children) c.renderOrder = 10;
  }

  private makeBrushes() {
    const { vertices, indices, batches, materials } = this.map;
    const g = new THREE.BufferGeometry();
    const data = new THREE.InterleavedBuffer(vertices, 9);
    g.setAttribute("position", new THREE.InterleavedBufferAttribute(data, 3, 0));
    g.setAttribute("normal", new THREE.InterleavedBufferAttribute(data, 3, 3));
    g.setAttribute("uv", new THREE.InterleavedBufferAttribute(data, 2, 6));
    g.setAttribute("blend", new THREE.InterleavedBufferAttribute(data, 1, 8));
    // A copy, because hiding things writes in it.
    g.setIndex(new THREE.BufferAttribute(indices.slice(), 1));
    batches.forEach((b, i) => g.addGroup(b.start, b.count, i));
    const mesh = new THREE.Mesh(g, batches.map((b) => this.assets.materials.get(materials[b.material], true) as THREE.Material));
    mesh.frustumCulled = false;
    return mesh;
  }

  /** A coloured box for every entity that is just a point. */
  private makeMarks() {
    this.map.items.forEach((item, i) => {
      if (item.kind === "entity" && item.origin && item.edges[1] > 0 && !item.hidden) this.markItems.push(i);
    });
    if (!this.markItems.length) return;
    const marks = new THREE.InstancedMesh(new THREE.BoxGeometry(MARK, MARK, MARK), new THREE.MeshLambertMaterial({ fog: false }), this.markItems.length);
    marks.frustumCulled = false;
    this.markItems.forEach((item, i) => marks.setColorAt(i, new THREE.Color(colorOf(this.map.items[item]))));
    this.marks = marks;
    this.placeMarks();
    this.solid.add(marks);
  }

  private placeMarks() {
    if (!this.marks) return;
    const at = new THREE.Matrix4();
    this.markItems.forEach((item, i) => {
      // The model takes the place of the plain box.
      const out = this.hidden.has(item) || this.modelLines.has(item);
      this.marks!.setMatrixAt(i, out ? HIDDEN : at.makeTranslation(...this.map.items[item].origin!));
    });
    this.marks.instanceMatrix.needsUpdate = true;
    this.marks.boundingSphere = null;
  }

  private addModel(model: Model, list: number[]) {
    if (!model.materials.length) return;
    const mesh = new THREE.InstancedMesh(model.geometry, model.materials, list.length);
    mesh.frustumCulled = false;
    for (const i of list) this.modelLines.set(i, boxLines(model.geometry.boundingBox!, placement(this.map.items[i])));
    this.models.set(mesh, list);
    this.placeModels(mesh, list);
    this.placeMarks();
    this.solid.add(mesh);
  }

  private placeModels(mesh: THREE.InstancedMesh, list: number[]) {
    list.forEach((item, i) => mesh.setMatrixAt(i, this.hidden.has(item) ? HIDDEN : placement(this.map.items[item])));
    mesh.instanceMatrix.needsUpdate = true;
    mesh.boundingSphere = null;
  }

  /** Outlines for the flat views. Brushes that belong to an entity get their own colour. */
  private makeLines() {
    const { edges, items } = this.map;
    const colors = new Uint8Array(edges.length);
    const c = new THREE.Color();
    for (const item of items) {
      c.set(item.kind === "entity" ? colorOf(item) : item.parent === null ? 0xa8a8a8 : 0x6fa3d8);
      for (let v = item.edges[0] * 2; v < (item.edges[0] + item.edges[1]) * 2; v++) colors.set([c.r * 255, c.g * 255, c.b * 255], v * 3);
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(edges, 3));
    g.setAttribute("color", new THREE.BufferAttribute(colors, 3, true));
    g.setIndex(new THREE.BufferAttribute(new Uint32Array(edges.length / 3), 1));
    this.fillLines(g);
    const line = new THREE.LineSegments(g, new THREE.LineBasicMaterial({ vertexColors: true, depthTest: false }));
    line.frustumCulled = false;
    return line;
  }

  private fillLines(g: THREE.BufferGeometry) {
    const index = g.index!;
    let count = 0;
    this.map.items.forEach((item, i) => {
      if (item.hidden || this.hidden.has(i)) return;
      for (let v = item.edges[0] * 2; v < (item.edges[0] + item.edges[1]) * 2; v++) index.array[count++] = v;
    });
    index.needsUpdate = true;
    g.setDrawRange(0, count);
  }
}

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
