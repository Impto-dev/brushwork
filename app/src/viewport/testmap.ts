// A small map made of blocks, for tests.
import type * as THREE from "three";
import type { Item, MapData } from "../map";

const RING = [
  [0, 0],
  [1, 0],
  [1, 1],
  [0, 1],
];

export function mapOf(boxes: THREE.Box3[]): MapData {
  const [edges, vertices, indices, faces]: number[][] = [[], [], [], []];
  const items = boxes.map((box, n) => {
    const ends = [box.min.toArray(), box.max.toArray()];
    const first = edges.length / 6;
    for (let axis = 0; axis < 3; axis++)
      for (const [a, b] of RING) {
        const at = (end: number) => {
          const p = [0, 0, 0];
          p[axis] = ends[end][axis];
          p[(axis + 1) % 3] = ends[a][(axis + 1) % 3];
          p[(axis + 2) % 3] = ends[b][(axis + 2) % 3];
          return p;
        };
        edges.push(...at(0), ...at(1));
      }
    for (let side = 0; side < 6; side++) {
      const axis = side >> 1;
      const start = vertices.length / 9;
      for (const [a, b] of RING) {
        const p = [0, 0, 0];
        p[axis] = ends[side & 1][axis];
        p[(axis + 1) % 3] = ends[a][(axis + 1) % 3];
        p[(axis + 2) % 3] = ends[b][(axis + 2) % 3];
        vertices.push(...p, ...[0, 1, 2].map((i) => (i === axis ? (side & 1 ? 1 : -1) : 0)), 0, 0, 0);
      }
      faces.push(n, indices.length, 6, side);
      // The front of a side is the outside.
      indices.push(...(side & 1 ? [0, 1, 2, 0, 2, 3] : [0, 2, 1, 0, 3, 2]).map((i) => start + i));
    }
    return { key: n + 7, kind: "brush", parent: null, hidden: false, sides: 6, edges: [first, 12], low: ends[0], high: ends[1], origin: null, materials: [0] } as unknown as Item;
  });
  return { items, materials: ["a"], edges: new Float32Array(edges), vertices: new Float32Array(vertices), indices: new Uint32Array(indices), faces: new Uint32Array(faces), batches: [{ material: 0, start: 0, count: indices.length }] } as unknown as MapData;
}
