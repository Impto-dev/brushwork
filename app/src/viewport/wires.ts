// Lines from what starts something to what it sets off, drawn over the map.
import * as THREE from "three";

export interface Wire {
  id: string;
  from: number;
  to: number;
  label: string;
  tone: "plain" | "picked" | "bad" | "went";
}

/** More words than this would cover the map. */
export const MOST_LABELS = 24;

const STEPS = 18;

/**
 * A bow from one place to another. `nth` counts the lines between the same two things, so they don't cover each other.
 * A thing that sets off itself gets a loop.
 */
export function bow(a: THREE.Vector3, b: THREE.Vector3, nth = 0): THREE.Vector3[] {
  const far = a.distanceTo(b);
  if (far < 1) {
    const size = 24 + nth * 10;
    return Array.from({ length: STEPS + 1 }, (_, i) => {
      const t = (i / STEPS) * Math.PI * 2;
      return new THREE.Vector3(a.x + Math.sin(t) * size, a.y, a.z + (1 - Math.cos(t)) * size);
    });
  }
  // Half the height of the middle point is how high the bow gets.
  const top = a.clone().lerp(b, 0.5);
  top.z += Math.min(far, 512) * (0.35 + nth * 0.3);
  return Array.from({ length: STEPS + 1 }, (_, i) => {
    const t = i / STEPS;
    return new THREE.Vector3()
      .addScaledVector(a, (1 - t) * (1 - t))
      .addScaledVector(top, 2 * t * (1 - t))
      .addScaledVector(b, t * t);
  });
}

/** Counts lines between the same two things, whichever way they go. */
export function counting() {
  const seen = new Map<string, number>();
  return ({ from, to }: Pick<Wire, "from" | "to">) => {
    const pair = from < to ? `${from} ${to}` : `${to} ${from}`;
    const n = seen.get(pair) ?? 0;
    seen.set(pair, n + 1);
    return n;
  };
}
