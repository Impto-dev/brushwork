// Props that fall and come to rest. The Rust side works out the whole fall, and the window plays it.
import { invoke } from "@tauri-apps/api/core";
import * as THREE from "three";
import type { Step } from "./commands";
import { unpack } from "./map";

/** How props fall. */
export interface Falling {
  bounce: number;
  push: number;
  /** Props that were there already move too. */
  others: boolean;
  /** Players can push them afterwards. */
  pushed: boolean;
}
export const FALLING: Falling = { bounce: 0.15, push: 0, others: false, pushed: false };

export interface Fall {
  /** What was dropped, and which try this is. */
  asked: number[];
  seed: number;
  /** Everything that moves. */
  keys: number[];
  /** Pictures, 60 for each second. */
  moments: number;
  /** How many fell out of the map. */
  lost: number;
  /** How many can never be pushed. */
  heavy: number;
  /** What each has to become to stay put or to be pushed. */
  stays: (string | null)[];
  pushed: (string | null)[];
  /** Place and turn of each thing at every moment, 7 numbers each. */
  poses: Float32Array;
}

export async function dropProps(keys: number[], how: Falling, seed: number): Promise<Fall> {
  const { bounce, push, others } = how;
  const reply = await invoke<ArrayBuffer>("drop_props", { ask: { keys, bounce, push, others, seed } });
  return readFall(reply, keys, seed);
}

export function readFall(reply: ArrayBuffer, asked: number[], seed: number): Fall {
  const { head, at } = unpack(reply);
  const fall = head as Omit<Fall, "asked" | "seed" | "poses">;
  return { ...fall, asked, seed, poses: new Float32Array(reply, at, fall.keys.length * fall.moments * 7) };
}

export type Toward = "down" | "up" | "wall";
export const restThings = (keys: number[], way: Toward, lean: boolean) => invoke<{ list: Step[]; lost: number }>("rest_things", { keys, way, lean });

/** Where one thing is at a moment. */
export function poseAt({ poses, keys }: Pick<Fall, "poses" | "keys">, thing: number, moment: number): { place: THREE.Vector3; turn: THREE.Quaternion } {
  const i = (moment * keys.length + thing) * 7;
  return { place: new THREE.Vector3().fromArray(poses, i), turn: new THREE.Quaternion().fromArray(poses, i + 3).normalize() };
}

/** What to change in the map to keep everything as it is at a moment. */
export function stepsAt(fall: Fall, moment: number, pushed: boolean): Step[] {
  const one = new THREE.Vector3(1, 1, 1);
  return fall.keys.map((key, i) => {
    const [from, to] = [poseAt(fall, i, 0), poseAt(fall, i, moment)];
    const back = new THREE.Matrix4().compose(from.place, from.turn, one).invert();
    const m = new THREE.Matrix4().compose(to.place, to.turn, one).multiply(back).transpose().elements;
    return { key, matrix: m.slice(0, 12), class: (pushed ? fall.pushed : fall.stays)[i] };
  });
}
