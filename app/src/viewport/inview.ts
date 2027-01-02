// Which parts of a map the camera can see. Drawing what is behind you takes as long as what is in front.
import * as THREE from "three";
import type { MapData } from "../map";

/** How big the blocks are that a map is divided in. */
const CELL = 1024;
/** With fewer materials than this there is nothing to win. */
const FEW = 32;

type Group = THREE.BufferGeometry["groups"][number];

/** Everything the camera looks at, as planes. */
export function viewOf(camera: THREE.Camera, out = new THREE.Frustum()): THREE.Frustum {
  camera.updateMatrixWorld();
  return out.setFromProjectionMatrix(new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse));
}

/** The sides of all brushes, by material and by where they are. */
export class BrushView {
  private cells: THREE.Box3[] = [];
  /** For each group, the cells it has sides in. */
  private where: number[][];

  constructor(
    { faces, indices, vertices }: MapData,
    private groups: Group[],
  ) {
    const places = new Map<string, number>();
    const where = groups.map(() => new Set<number>());
    const [side, p] = [new THREE.Box3(), new THREE.Vector3()];
    let group = 0;
    for (let f = 0; groups.length >= FEW && f < faces.length; f += 4) {
      const [start, end] = [faces[f + 1], faces[f + 1] + faces[f + 2]];
      if (end === start) continue;
      while (group < groups.length - 1 && groups[group + 1].start <= start) group++;
      side.makeEmpty();
      for (let i = start; i < end; i++) side.expandByPoint(p.fromArray(vertices, indices[i] * 9));
      const key = side.getCenter(p).divideScalar(CELL).floor().toArray().join();
      let cell = places.get(key);
      if (cell === undefined) {
        places.set(key, (cell = this.cells.length));
        this.cells.push(new THREE.Box3());
      }
      // A cell grows with what is in it, so a long wall counts as far as it reaches.
      this.cells[cell].union(side);
      where[group].add(cell);
    }
    this.where = where.map((w) => [...w]);
  }

  /** The groups with something in view. */
  seen(view: THREE.Frustum): Group[] {
    if (this.groups.length < FEW) return this.groups;
    const on = this.cells.map((c) => view.intersectsBox(c));
    return this.groups.filter((_, i) => this.where[i].some((c) => on[c]));
  }
}

/** A ball around each copy of a prop: its middle and its radius. */
export function ballsOf(mesh: THREE.InstancedMesh): Float32Array {
  const { boundingBox } = mesh.geometry;
  const ball = boundingBox!.getBoundingSphere(new THREE.Sphere());
  const [at, one] = [new THREE.Matrix4(), new THREE.Sphere()];
  const out = new Float32Array(mesh.count * 4);
  for (let i = 0; i < mesh.count; i++) {
    mesh.getMatrixAt(i, at);
    one.copy(ball).applyMatrix4(at);
    out.set([...one.center.toArray(), one.radius], i * 4);
  }
  return out;
}

export function seesAny(view: THREE.Frustum, balls: Float32Array, ball = new THREE.Sphere()): boolean {
  for (let i = 0; i < balls.length; i += 4) {
    ball.center.fromArray(balls, i);
    ball.radius = balls[i + 3];
    // A hidden prop has no size.
    if (ball.radius > 0 && view.intersectsSphere(ball)) return true;
  }
  return false;
}
