// One version of the map, or a preview of a change, as things to draw, pick and highlight.
import * as THREE from "three";
import type { FaceId } from "../commands";
import { isTool, type Item, type MapData } from "../map";
import type { Assets, Model } from "./assets";
import { ballsOf, BrushView, seesAny } from "./inview";
import { bulb, mirror } from "./light";
import { Spots } from "./snap";

const SELECTED = 0xff9a3c;
const MARK = 16;
/** Looking inside rooms is worked out again after every change, so very big maps go without. */
const MOST_WALLS = 1500;
const NONE = new Set<number>();
const HIDDEN = new THREE.Matrix4().makeScale(0, 0, 0);
const FAR_AWAY: [number, number, number] = [1e7, 1e7, 1e7];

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
  /** The same shapes for finding what is under the mouse. A preview hides nothing here. */
  private solidParts: THREE.Mesh<THREE.BufferGeometry, THREE.Material[]>;
  /** Places in `faces` of outsides of walls, left out so you can look into rooms. */
  private cut: number[] = [];
  /** Edges of the walls of rooms, and where walls and ceilings touch. You see them, but nobody means to click them. */
  private joints: number[] = [];
  private lines: THREE.LineSegments;
  /** Coloured boxes and what each stands for. Lamps have their own, because the lit view shows bulbs. */
  private marks = new Map<THREE.InstancedMesh, number[]>();
  private lamps: THREE.InstancedMesh | null = null;
  private bulbs: THREE.Points<THREE.BufferGeometry, THREE.PointsMaterial> | null = null;
  private models = new Map<THREE.InstancedMesh, number[]>();
  /** Where the copies of each prop are, for leaving out what is not in view. */
  private balls = new Map<THREE.InstancedMesh, Float32Array>();
  private brushView: BrushView | null = null;
  /** Items whose model has not arrived yet. */
  private waiting: number[] = [];
  private missingModels = new Set<string>();
  /** Corners of each prop's box, once its model has loaded. */
  private modelLines = new Map<number, Float32Array>();
  private highlight = [new THREE.Group(), new THREE.Group()];
  private places = new Map<number, number>();
  private hidden = new Set<number>();
  private spotList: Spots | null = null;
  private blockList: Map<number, { box: THREE.Box3; faces: { start: number; end: number; side: number; material: number }[] }> | null = null;
  /** Props that are shown somewhere else than in the map, while they fall. */
  private posed = new Map<number, THREE.Matrix4>();
  private picked: { keys: number[]; faces: FaceId[] } = { keys: [], faces: [] };
  /** Doors and other things that are not in their own place while you try the map, and how they were. */
  private tried = new Map<number, { move: THREE.Matrix4; corners: Uint32Array; from: Float32Array; edges: Float32Array }>();

  constructor(
    readonly map: MapData,
    private assets: Assets,
  ) {
    map.items.forEach((item, i) => this.places.set(item.key, i));
    this.brushes = this.makeBrushes();
    const shape = new THREE.BufferGeometry().setIndex(new THREE.BufferAttribute(map.indices.slice(), 1));
    shape.setAttribute("position", this.brushes.geometry.getAttribute("position"));
    shape.groups = this.brushes.geometry.groups;
    this.solidParts = new THREE.Mesh(shape, this.brushes.material);
    this.lines = this.makeLines();
    this.makeMarks();
    map.items.forEach((item, i) => item.model && item.origin && !item.hidden && this.waiting.push(i));
    this.solid.add(this.brushes, this.highlight[0]);
    this.flat.add(this.lines, this.highlight[1]);
    this.update();
    this.relight();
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
    if (ready.size) {
      this.spotList = null;
      this.drawHighlight();
    }
  }

  /** Puts new light on everything. */
  relight() {
    const { light } = this.assets;
    const glow = this.brushes.geometry.getAttribute("glow") as THREE.BufferAttribute;
    light.places(this.map, glow.array as Float32Array);
    glow.needsUpdate = true;
    for (const [mesh, list] of this.models) this.lightModels(mesh, list);
    if (this.lamps) this.lamps.visible = !light.shown;
    if (this.bulbs) this.bulbs.visible = light.shown;
  }

  /** Leaves out what the camera can't see. Call it before every picture, because it only holds for that one. */
  look(view: THREE.Frustum) {
    const { groups } = this.solidParts.geometry;
    // Doors that are somewhere else while you try the map are not where they were counted.
    this.brushes.geometry.groups = this.tried.size ? groups : (this.brushView ??= new BrushView(this.map, groups)).seen(view);
    for (const [mesh, balls] of this.balls) mesh.visible = seesAny(view, balls);
  }

  missing() {
    return { ...this.assets.materials.counts(), models: [...this.missingModels] };
  }

  /** Leaves these out, while a preview shows them changed. */
  hide(keys: number[]) {
    const { items } = this.map;
    const all = new Set(keys);
    const now = new Set<number>();
    items.forEach((item, i) => {
      if (all.has(item.key) || (item.parent !== null && all.has(items[item.parent].key))) now.add(i);
    });
    if (now.size === this.hidden.size && [...now].every((i) => this.hidden.has(i))) return;
    this.hidden = now;
    this.fillBrushes();
    this.fillLines(this.lines.geometry);
    this.placeMarks();
    for (const [mesh, list] of this.models) this.placeModels(mesh, list);
  }

  private fillBrushes() {
    const { faces, indices } = this.map;
    const [shown, solid] = [this.brushes, this.solidParts].map((m) => m.geometry.index!.array as Uint32Array);
    solid.set(indices);
    for (const f of this.cut) solid.fill(0, faces[f + 1], faces[f + 1] + faces[f + 2]);
    shown.set(solid);
    for (const f of this.joints) solid.fill(0, faces[f + 1], faces[f + 1] + faces[f + 2]);
    for (let f = 0; f < faces.length; f += 4) if (this.hidden.has(faces[f])) shown.fill(0, faces[f + 1], faces[f + 1] + faces[f + 2]);
    this.brushes.geometry.index!.needsUpdate = true;
  }

  /** Brushes that close off rooms: part of the world, not of an entity. */
  private *walls() {
    for (const [i, item] of this.map.items.entries())
      if (item.kind === "brush" && item.parent === null && !item.hidden && !this.hidden.has(i) && item.sides > 0) yield item;
  }

  /**
   * Leaves out the outsides of rooms, so you look past a wall or ceiling into the room behind it.
   * `around` is the map a preview belongs to.
   */
  lookInside(on: boolean, around: World | null = null) {
    const { items, faces, indices, vertices } = this.map;
    const all = on ? [...this.walls(), ...(around?.walls() ?? [])] : [];
    this.cut = [];
    this.joints = [];
    if (all.length && all.length <= MOST_WALLS) {
      const [ofRooms, edges] = [new Set<number>(), [] as number[]];
      const [middle, normal, p] = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()];
      for (let f = 0; f < faces.length; f += 4) {
        const item = items[faces[f]];
        if (item.parent !== null || item.hidden) continue;
        const [start, count] = [faces[f + 1], faces[f + 2]];
        middle.set(0, 0, 0);
        for (let i = start; i < start + count; i++) middle.add(p.fromArray(vertices, indices[i] * 9));
        middle.divideScalar(count);
        normal.fromArray(vertices, indices[start] * 9 + 3);
        if (isInside(all, p.copy(middle).add(normal))) {
          // The box around a ramp also has the air above its slope.
          if (isSolid(all, p, item)) this.joints.push(f);
          else ofRooms.add(faces[f]);
          continue;
        }
        const thick = [0, 1, 2].reduce((n, i) => n + Math.abs(normal.getComponent(i)) * (item.high[i] - item.low[i]), 0);
        if (isInside(all, pastWalls(all, p.copy(middle).addScaledVector(normal, -thick - 1), normal))) this.cut.push(f);
        else edges.push(f);
      }
      this.joints.push(...edges.filter((f) => ofRooms.has(faces[f])));
    }
    this.fillBrushes();
  }

  /** Whether a point is in a room: walls in nearly every direction, so a doorway does not count as outside. */
  isInside(point: THREE.Vector3) {
    return isInside([...this.walls()], point);
  }

  /** What is not in its own place right now. */
  moved(): Set<number> {
    return new Set([...this.tried.keys(), ...this.posed.keys()]);
  }

  /** Whether a point is in a wall. Goes by the box around each brush. */
  isSolid(point: THREE.Vector3) {
    return isSolid(this.walls(), point);
  }

  /** Low and high ends of the walls of the map, for new rooms to line up with. */
  boxes(): { low: Item["low"]; high: Item["high"] }[] {
    return [...this.walls()];
  }

  isLand({ item, side }: Hit): boolean {
    return this.map.items[item].land.includes(side);
  }

  /** The first brush in some direction. */
  cast(from: THREE.Vector3, way: THREE.Vector3): (Hit & { distance: number }) | null {
    const ray = new THREE.Ray(from, way.clone().normalize());
    let best: (Hit & { distance: number }) | null = null;
    for (const hit of this.through(ray, NONE)) if (!best || hit.distance < best.distance) best = hit;
    return best;
  }

  /** Every triangle on a ray, in no order. `skip` are items to look through. */
  private *through(ray: THREE.Ray, skip: Set<number>, far = Infinity): Iterable<Hit & { distance: number }> {
    const solid = this.solidParts.geometry.index!.array;
    const { vertices } = this.map;
    const [a, b, c, hit] = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()];
    // Asking the box around each brush first is many times faster than trying every triangle of the map.
    for (const [item, { box, faces }] of this.blocks()) {
      if (skip.has(item) || !(box.containsPoint(ray.origin) || (ray.intersectBox(box, hit) && hit.distanceTo(ray.origin) < far))) continue;
      for (const { start, end, side, material } of faces) {
        const look = this.brushes.material[material];
        for (let i = start; look.visible && i < end; i += 3) {
          a.fromArray(vertices, solid[i] * 9);
          b.fromArray(vertices, solid[i + 1] * 9);
          c.fromArray(vertices, solid[i + 2] * 9);
          if (!ray.intersectTriangle(a, b, c, look.side === THREE.FrontSide, hit)) continue;
          const distance = hit.distanceTo(ray.origin);
          if (distance < far) yield { item, side, point: hit.clone(), normal: b.clone().sub(a).cross(c.clone().sub(a)).normalize(), distance };
        }
      }
    }
  }

  /** Corners, middles and origins to click onto. */
  get spots(): Spots {
    return (this.spotList ??= new Spots(this.map, this.modelLines));
  }

  /** Places in `items` of these things and of the brushes that belong to them. */
  members(keys: number[]): Set<number> {
    const all = new Set(keys);
    const { items } = this.map;
    return new Set([...items.keys()].filter((i) => all.has(items[i].key) || (items[i].parent !== null && all.has(items[items[i].parent!].key))));
  }

  /** Low and high ends of everything else you can see, for things to line up with. */
  *around(skip: Set<number>): Iterable<{ low: Item["low"]; high: Item["high"] }> {
    for (const [i, item] of this.map.items.entries()) if (item.kind === "brush" && !item.hidden && !skip.has(i) && this.isShown(i)) yield item;
  }

  /** Clips and triggers can be left out of the 3D view. */
  isShown(item: number): boolean {
    const { kind, materials } = this.map.items[item];
    return kind !== "brush" || this.assets.materials.toolsShown || !materials.every((m) => isTool(this.map.materials[m]));
  }

  /** Whether nothing is between two points. `skip` are items to look through. */
  sees(from: THREE.Vector3, to: THREE.Vector3, skip: Set<number>): boolean {
    const way = to.clone().sub(from);
    const far = way.length() - 1;
    if (far <= 0) return true;
    for (const _ of this.through(new THREE.Ray(from, way.normalize()), skip, far)) return false;
    return true;
  }

  /** Shows props somewhere else for now, or everything back in its place. */
  pose(at: Map<number, THREE.Matrix4> | null) {
    const moved = new Set(this.posed.keys());
    this.posed = new Map();
    for (const [key, matrix] of at ?? []) {
      const item = this.places.get(key);
      if (item !== undefined) this.posed.set(item, matrix);
    }
    const other = [...this.posed.keys()].some((i) => !moved.has(i)) || this.posed.size !== moved.size;
    for (const [mesh, list] of this.models) {
      if (!list.some((i) => moved.has(i) || this.posed.has(i))) continue;
      for (const i of list) if (this.modelLines.has(i)) this.modelLines.set(i, boxLines(mesh.geometry.boundingBox!, this.placeOf(i)));
      this.placeModels(mesh, list);
    }
    if (other) this.fillLines(this.lines.geometry);
    if (!at) this.spotList = null;
    this.drawHighlight();
  }

  /**
   * Shows doors, blocks and props somewhere else while you try the map. Everything not in the list goes back.
   * Nothing for the place means it is gone.
   */
  tryOut(at: Map<number, THREE.Matrix4 | null>) {
    const { items, vertices, edges, faces, indices } = this.map;
    const want = new Map<number, THREE.Matrix4>();
    const props = new Map<number, THREE.Matrix4>();
    for (const [key, move] of at) {
      const i = this.places.get(key);
      if (i === undefined) continue;
      want.set(i, move ?? HIDDEN);
      if (items[i].model && items[i].origin) props.set(key, (move ?? HIDDEN).clone().multiply(placement(items[i])));
    }
    // The blocks a door is made of go along.
    if (want.size) items.forEach((item, i) => item.parent !== null && want.has(item.parent) && want.set(i, want.get(item.parent)!));
    const p = new THREE.Vector3();
    const put = (i: number, back: boolean) => {
      const t = this.tried.get(i)!;
      const turn = new THREE.Matrix3().setFromMatrix4(t.move);
      t.corners.forEach((v, n) => {
        for (let k = 0; k < 6; k++) vertices[v * 9 + k] = t.from[n * 6 + k];
        if (back) return;
        p.fromArray(t.from, n * 6).applyMatrix4(t.move).toArray(vertices, v * 9);
        if (t.move !== HIDDEN) p.fromArray(t.from, n * 6 + 3).applyMatrix3(turn).toArray(vertices, v * 9 + 3);
      });
      const start = items[i].edges[0] * 6;
      for (let n = 0; n < t.edges.length; n += 3) (back ? p.fromArray(t.edges, n) : p.fromArray(t.edges, n).applyMatrix4(t.move)).toArray(edges, start + n);
    };
    let changed = false;
    for (const i of [...this.tried.keys()]) {
      if (want.has(i)) continue;
      put(i, true);
      this.tried.delete(i);
      changed = true;
    }
    const fresh = [...want.keys()].filter((i) => !this.tried.has(i));
    if (fresh.length) {
      const corners = new Map(fresh.map((i) => [i, new Set<number>()]));
      for (let f = 0; f < faces.length; f += 4) {
        const own = corners.get(faces[f]);
        if (own) for (let n = faces[f + 1]; n < faces[f + 1] + faces[f + 2]; n++) own.add(indices[n]);
      }
      for (const [i, own] of corners) {
        const list = Uint32Array.from(own);
        const from = new Float32Array(list.length * 6);
        list.forEach((v, n) => from.set(vertices.subarray(v * 9, v * 9 + 6), n * 6));
        this.tried.set(i, { move: HIDDEN, corners: list, from, edges: edges.slice(items[i].edges[0] * 6, (items[i].edges[0] + items[i].edges[1]) * 6) });
      }
    }
    for (const [i, move] of want) {
      const t = this.tried.get(i)!;
      t.move = move;
      put(i, false);
      changed = true;
    }
    if (!changed) return;
    (this.brushes.geometry.getAttribute("position") as THREE.InterleavedBufferAttribute).data.needsUpdate = true;
    this.lines.geometry.getAttribute("position").needsUpdate = true;
    this.blockList = null;
    this.pose(props.size ? props : null);
  }

  /** The middle of a thing, where it is now. Nothing when it is not in the map. */
  middle(key: number): THREE.Vector3 | null {
    const i = this.places.get(key);
    if (i === undefined) return null;
    const { low, high, origin } = this.map.items[i];
    // Doors that turn have a point they turn around, and that is not where you look for them.
    const at = this.modelLines.has(i) && !this.posed.has(i) ? new THREE.Box3().setFromArray(this.modelLines.get(i)!).getCenter(new THREE.Vector3()) : low.every((n) => Number.isFinite(n)) ? new THREE.Vector3(...low).add(new THREE.Vector3(...high)).multiplyScalar(0.5) : origin ? new THREE.Vector3(...origin) : null;
    const t = this.tried.get(i);
    return at && t && t.move !== HIDDEN ? at.applyMatrix4(t.move) : at;
  }

  placeOf(item: number): THREE.Matrix4 {
    return this.posed.get(item) ?? placement(this.map.items[item]);
  }

  /** Corners of the box around a prop. */
  corners(key: number): THREE.Vector3[] {
    const lines = this.modelLines.get(this.places.get(key) ?? -1);
    return lines ? Array.from({ length: lines.length / 3 }, (_, i) => new THREE.Vector3().fromArray(lines, i * 3)) : [];
  }

  /** Every prop, with the box around it. */
  props(): { key: number; model: string; box: THREE.Box3 }[] {
    return [...this.modelLines].map(([i, lines]) => ({ key: this.map.items[i].key, model: this.map.items[i].model, box: new THREE.Box3().setFromArray(lines) }));
  }

  /** The faces of every brush, with a box around them. */
  private blocks() {
    if (this.blockList) return this.blockList;
    const { faces, indices, vertices } = this.map;
    // All of them, also what is not in view.
    const { groups } = this.solidParts.geometry;
    const out: NonNullable<World["blockList"]> = new Map();
    const p = new THREE.Vector3();
    let group = 0;
    for (let f = 0; f < faces.length; f += 4) {
      const [item, start, end, side] = [faces[f], faces[f + 1], faces[f + 1] + faces[f + 2], faces[f + 3]];
      while (group < groups.length - 1 && groups[group + 1].start <= start) group++;
      const block = out.get(item) ?? { box: new THREE.Box3(), faces: [] };
      block.faces.push({ start, end, side, material: groups[group].materialIndex! });
      for (let i = start; i < end; i++) block.box.expandByPoint(p.fromArray(vertices, indices[i] * 9));
      out.set(item, block);
    }
    return (this.blockList = out);
  }

  select(keys: number[], faces: FaceId[]) {
    this.picked = { keys, faces };
    this.drawHighlight();
  }

  /** The first thing the ray goes through. */
  pick(ray: THREE.Ray): Hit | null {
    const wall = this.cast(ray.origin, ray.direction);
    const caster = new THREE.Raycaster(ray.origin, ray.direction, 0, wall?.distance);
    const [hit] = caster.intersectObjects([...this.marks.keys(), ...this.models.keys()], false);
    if (!hit) return wall;
    const normal = hit.face?.normal.clone() ?? new THREE.Vector3(0, 0, 1);
    const mesh = hit.object as THREE.InstancedMesh;
    const list = this.marks.get(mesh) ?? this.models.get(mesh)!;
    const at = new THREE.Matrix4();
    mesh.getMatrixAt(hit.instanceId!, at);
    return { item: list[hit.instanceId!], side: -1, point: hit.point, normal: normal.transformDirection(at) };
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
    return outlineOf(this.map, face, this.places.get(face.key));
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
    this.solidParts.geometry.dispose();
    this.lines.geometry.dispose();
    (this.lines.material as THREE.Material).dispose();
    for (const m of this.marks.keys()) {
      m.geometry.dispose();
      const look = m.material as THREE.Material & { matcap?: THREE.Texture | null };
      look.matcap?.dispose();
      look.dispose();
      m.dispose();
    }
    if (this.bulbs) {
      this.bulbs.geometry.dispose();
      this.bulbs.material.map!.dispose();
      this.bulbs.material.dispose();
    }
    // Geometry and materials of models belong to `Assets`.
    for (const m of this.models.keys()) m.dispose();
  }

  private grow(box: THREE.Box3, item: Item) {
    box.expandByPoint(new THREE.Vector3(...item.low)).expandByPoint(new THREE.Vector3(...item.high));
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
    g.setAttribute("glow", new THREE.BufferAttribute(new Float32Array((vertices.length / 9) * 2), 2));
    // A copy, because hiding things writes in it.
    g.setIndex(new THREE.BufferAttribute(indices.slice(), 1));
    batches.forEach((b, i) => g.addGroup(b.start, b.count, i));
    const mesh = new THREE.Mesh(g, batches.map((b) => this.assets.materials.get(materials[b.material], true) as THREE.Material));
    mesh.frustumCulled = false;
    return mesh;
  }

  /** Without the boxes and outlines that are only there to edit with. */
  bare(on: boolean) {
    for (const m of this.marks.keys()) m.visible = !on;
    if (this.bulbs && on) this.bulbs.visible = false;
    this.highlight[0].visible = !on;
  }

  /** A coloured box for every entity that is just a point. */
  private makeMarks() {
    const [lamps, balls, others]: [number[], number[], number[]] = [[], [], []];
    this.map.items.forEach((item, i) => {
      if (item.kind === "entity" && item.origin && item.edges[1] > 0 && !item.hidden) (isLamp(item) ? lamps : item.label.toLowerCase() === "env_cubemap" ? balls : others).push(i);
    });
    for (const list of [lamps, balls, others]) {
      if (!list.length) continue;
      const marks = new THREE.InstancedMesh<THREE.BufferGeometry, THREE.Material>(list === balls ? new THREE.SphereGeometry(MARK * 0.7, 20, 14) : new THREE.BoxGeometry(MARK, MARK, MARK), list === balls ? new THREE.MeshMatcapMaterial({ matcap: mirror(), fog: false }) : new THREE.MeshLambertMaterial({ fog: false }), list.length);
      marks.frustumCulled = false;
      if (list !== balls) list.forEach((item, i) => marks.setColorAt(i, new THREE.Color(colorOf(this.map.items[item]))));
      this.marks.set(marks, list);
      this.solid.add(marks);
      if (list === lamps) this.lamps = marks;
    }
    if (this.lamps) {
      const g = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(new Float32Array(lamps.length * 3), 3));
      this.bulbs = new THREE.Points(g, new THREE.PointsMaterial({ map: bulb(), size: 34, alphaTest: 0.1, transparent: true, fog: false }));
      this.bulbs.frustumCulled = false;
      this.solid.add(this.bulbs);
    }
    this.placeMarks();
  }

  private placeMarks() {
    const at = new THREE.Matrix4();
    for (const [marks, list] of this.marks) {
      list.forEach((item, i) => {
        // The model takes the place of the plain box.
        const out = this.hidden.has(item) || this.modelLines.has(item);
        const { origin } = this.map.items[item];
        marks.setMatrixAt(i, out ? HIDDEN : at.makeTranslation(...origin!));
        if (marks === this.lamps) this.bulbs!.geometry.getAttribute("position").setXYZ(i, ...(out ? FAR_AWAY : origin!));
      });
      marks.instanceMatrix.needsUpdate = true;
      marks.boundingSphere = null;
    }
    if (this.bulbs) this.bulbs.geometry.getAttribute("position").needsUpdate = true;
  }

  private addModel(model: Model, list: number[]) {
    if (!model.materials.length) return;
    const mesh = new THREE.InstancedMesh(model.geometry, model.materials, list.length);
    mesh.frustumCulled = false;
    for (const i of list) this.modelLines.set(i, boxLines(model.geometry.boundingBox!, placement(this.map.items[i])));
    this.models.set(mesh, list);
    this.lightModels(mesh, list);
    this.placeModels(mesh, list);
    this.placeMarks();
    this.solid.add(mesh);
  }

  /** The place of a colour says which light is a prop's own. */
  private lightModels(mesh: THREE.InstancedMesh, list: number[]) {
    mesh.instanceColor ??= new THREE.InstancedBufferAttribute(new Float32Array(list.length * 3), 3);
    list.forEach((item, i) => mesh.instanceColor!.setX(i, this.assets.light.prop(this.map.items[item].key)));
    mesh.instanceColor.needsUpdate = true;
  }

  private placeModels(mesh: THREE.InstancedMesh, list: number[]) {
    list.forEach((item, i) => mesh.setMatrixAt(i, this.hidden.has(item) ? HIDDEN : this.placeOf(item)));
    mesh.instanceMatrix.needsUpdate = true;
    mesh.boundingSphere = null;
    this.balls.set(mesh, ballsOf(mesh));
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
      if (item.hidden || this.hidden.has(i) || this.posed.has(i)) return;
      for (let v = item.edges[0] * 2; v < (item.edges[0] + item.edges[1]) * 2; v++) index.array[count++] = v;
    });
    index.needsUpdate = true;
    g.setDrawRange(0, count);
  }
}

/** Where a side starts in `indices`, and how many there are. */
function sideOf(map: MapData, { key, side }: FaceId, item = map.items.findIndex((i) => i.key === key)): Uint32Array {
  const { faces, indices } = map;
  for (let f = 0; f < faces.length; f += 4) if (faces[f] === item && faces[f + 3] === side) return indices.subarray(faces[f + 1], faces[f + 1] + faces[f + 2]);
  return new Uint32Array();
}

/** Corners of one side, in order around it. */
export const outlineOf = (map: MapData, face: FaceId, item?: number): THREE.Vector3[] => [...new Set(sideOf(map, face, item))].map((i) => new THREE.Vector3().fromArray(map.vertices, i * 9));

export function normalOf(map: MapData, face: FaceId): THREE.Vector3 {
  const [first] = sideOf(map, face);
  return first === undefined ? new THREE.Vector3(0, 0, 1) : new THREE.Vector3().fromArray(map.vertices, first * 9 + 3);
}

type Box = Pick<Item, "low" | "high">;

function isSolid(walls: Iterable<Box>, { x, y, z }: THREE.Vector3, but?: Box): boolean {
  for (const wall of walls) {
    const { low, high } = wall;
    if (wall !== but && x > low[0] && x < high[0] && y > low[1] && y < high[1] && z > low[2] && z < high[2]) return true;
  }
  return false;
}

/** Goes on through what is right behind a wall, so something stuck on a house is not taken for a wall of a room. */
export function pastWalls(walls: Box[], p: THREE.Vector3, normal: THREE.Vector3): THREE.Vector3 {
  for (let i = 0; i < 4; i++) {
    const wall = walls.find((w) => isSolid([w], p));
    if (!wall) break;
    const out = [0, 1, 2].map((n) => {
      const way = -normal.getComponent(n);
      return Math.abs(way) < 1e-6 ? Infinity : ((way > 0 ? wall.high[n] : wall.low[n]) - p.getComponent(n)) / way;
    });
    p.addScaledVector(normal, -Math.min(...out) - 1);
  }
  return p;
}

/** Looks along each axis. A room can be open on one side and still be a room. */
export function isInside(walls: Iterable<Box>, point: THREE.Vector3): boolean {
  let hit = 0;
  const { x, y, z } = point;
  for (const { low, high } of walls) {
    const [inX, inY, inZ] = [x > low[0] && x < high[0], y > low[1] && y < high[1], z > low[2] && z < high[2]];
    if (inY && inZ) hit |= (high[0] > x ? 1 : 0) | (low[0] < x ? 2 : 0);
    if (inX && inZ) hit |= (high[1] > y ? 4 : 0) | (low[1] < y ? 8 : 0);
    if (inX && inY) hit |= (high[2] > z ? 16 : 0) | (low[2] < z ? 32 : 0);
    if (hit === 63) return true;
  }
  let open = 0;
  for (let i = 0; i < 6; i++) if (!(hit & (1 << i))) open++;
  return open <= 1;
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

const isLamp = ({ label }: Item) => label.startsWith("light") || label.includes("spotlight");

function colorOf(item: Item): number {
  const { label } = item;
  if (isLamp(item)) return 0xf5d04c;
  if (label.startsWith("info_player") || label.startsWith("gmod_player")) return 0x55c955;
  if (label.startsWith("prop_")) return 0xb0b0b0;
  if (label.startsWith("info_node") || label.startsWith("info_hint")) return 0x5f8fbf;
  return 0xc06bc9;
}
