import * as THREE from "three";
import { loadModel } from "../map";
import { Light } from "./light";
import { Materials, Queue } from "./materials";

export interface Model {
  geometry: THREE.BufferGeometry;
  materials: THREE.Material[];
  still: boolean;
}

/** The game's materials and models. They outlive single versions of a map, so edits do not reload them. */
export class Assets {
  readonly light = new Light();
  readonly materials: Materials;
  onChange: () => void = () => {};
  /** `null` when the game does not have it. */
  private models = new Map<string, Model | null>();
  private asked = new Set<string>();
  private queue = new Queue(4);
  private stopped = false;
  private round = 0;

  constructor(anisotropy: number) {
    this.materials = new Materials(anisotropy, this.light);
    this.materials.onChange = () => this.onChange();
  }

  /** The model, `null` if it is missing, or `undefined` while it loads. */
  model(path: string, skin: number): Model | null | undefined {
    const key = `${skin} ${path}`;
    if (!this.asked.has(key)) {
      this.asked.add(key);
      this.queue.add(() => this.load(key, path, skin));
    }
    return this.models.get(key);
  }

  /** New places to look have turned up. */
  retryMissing() {
    this.round++;
    this.materials.retryMissing();
    for (const [key, model] of this.models) if (!model) this.forget(key);
    this.onChange();
  }

  /** Loads these again because they are different now. The old ones stay until the new ones are here. */
  async renew(paths: string[], materials: string[]) {
    const wanted = new Set(paths.map((p) => p.toLowerCase()));
    await this.materials.renew(materials);
    for (const [key, old] of [...this.models]) {
      const [skin, path] = [key.slice(0, key.indexOf(" ")), key.slice(key.indexOf(" ") + 1)];
      if (!wanted.has(path.toLowerCase())) continue;
      const data = await loadModel(path, Number(skin)).catch(() => null);
      if (this.stopped) return;
      this.models.set(key, data && { ...this.build(data), still: data.still });
      old?.geometry.dispose();
    }
    await this.materials.settled();
  }

  dispose() {
    this.stopped = true;
    this.materials.dispose();
    this.light.dispose();
    for (const m of this.models.values()) m?.geometry.dispose();
  }

  private forget(key: string) {
    this.models.delete(key);
    this.asked.delete(key);
  }

  private async load(key: string, path: string, skin: number) {
    if (this.stopped) return;
    const round = this.round;
    const data = await loadModel(path, skin).catch(() => null);
    if (this.stopped) return;
    // It looked before the new places were there.
    if (!data && round !== this.round) this.forget(key);
    else this.models.set(key, data && { ...this.build(data), still: data.still });
    this.onChange();
  }

  private build(data: NonNullable<Awaited<ReturnType<typeof loadModel>>>) {
    const geometry = new THREE.BufferGeometry();
    const buffer = new THREE.InterleavedBuffer(data.vertices, 8);
    geometry.setAttribute("position", new THREE.InterleavedBufferAttribute(buffer, 3, 0));
    geometry.setAttribute("normal", new THREE.InterleavedBufferAttribute(buffer, 3, 3));
    geometry.setAttribute("uv", new THREE.InterleavedBufferAttribute(buffer, 2, 6));
    geometry.setIndex(new THREE.BufferAttribute(data.indices, 1));
    data.meshes.forEach((m, i) => geometry.addGroup(m.start, m.count, i));
    geometry.computeBoundingBox();
    return { geometry, materials: data.meshes.map((m) => this.materials.get(m.material, false)) };
  }
}
