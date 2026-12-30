import * as THREE from "three";
import { isTool, loadMaterial, type MaterialData, type TextureData } from "../map";

const FORMATS = {
  dxt1: THREE.RGBA_S3TC_DXT1_Format,
  dxt3: THREE.RGBA_S3TC_DXT3_Format,
  dxt5: THREE.RGBA_S3TC_DXT5_Format,
};
const WAITING = 0x808080;

/** Runs jobs a few at a time, so opening a map does not freeze the window. */
export class Queue {
  private waiting: (() => Promise<void>)[] = [];
  private running = 0;
  constructor(private most: number) {}

  add(job: () => Promise<void>) {
    this.waiting.push(job);
    this.next();
  }

  private next() {
    while (this.running < this.most && this.waiting.length) {
      this.running++;
      this.waiting
        .shift()!()
        .catch((e) => console.error(e))
        .finally(() => {
          this.running--;
          this.next();
        });
    }
  }
}

interface Entry {
  name: string;
  material: THREE.MeshLambertMaterial;
  /** Brushes measure textures in pixels, models from 0 to 1. */
  pixels: boolean;
  state: "waiting" | "found" | "missing";
}

/** Loads the game's materials as they are needed. Things show grey until theirs arrives. */
export class Materials {
  onChange: () => void = () => {};
  private entries = new Map<string, Entry>();
  private queue = new Queue(6);
  private stopped = false;
  private tools = false;
  /** How often new places to look have turned up. */
  private round = 0;

  constructor(private anisotropy: number) {}

  get(name: string, pixels: boolean): THREE.MeshLambertMaterial {
    const key = `${pixels} ${name}`;
    let entry = this.entries.get(key);
    if (!entry) {
      const material = new THREE.MeshLambertMaterial({ color: WAITING, fog: false });
      // Pushed back a little, so the grid and outlines on a surface do not flicker.
      Object.assign(material, { polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
      if (isTool(name)) material.visible = this.tools;
      entry = { name, material, pixels, state: "waiting" };
      this.entries.set(key, entry);
      this.load(entry);
    }
    return entry.material;
  }

  /** Workshop addons have arrived, so look again for what was missing. */
  retryMissing() {
    this.round++;
    for (const e of this.entries.values()) if (e.state === "missing") this.load(e);
  }

  counts() {
    const all = [...this.entries.values()];
    const count = (s: Entry["state"]) => all.filter((e) => e.state === s).length;
    return { waiting: count("waiting"), found: count("found"), missing: all.filter((e) => e.state === "missing").map((e) => e.name) };
  }

  /** Resolves when nothing is loading any more. */
  async settled() {
    while (!this.stopped && [...this.entries.values()].some((e) => e.state === "waiting")) await new Promise((r) => setTimeout(r, 30));
  }

  showTools(show: boolean) {
    this.tools = show;
    for (const e of this.entries.values()) if (isTool(e.name)) e.material.visible = show;
  }

  dispose() {
    this.stopped = true;
    for (const { material } of this.entries.values()) {
      material.map?.dispose();
      (material.userData.map2 as THREE.Texture | undefined)?.dispose();
      material.dispose();
    }
  }

  private load(entry: Entry) {
    entry.state = "waiting";
    this.queue.add(async () => {
      if (this.stopped) return;
      const round = this.round;
      const data = await loadMaterial(entry.name).catch(() => null);
      if (this.stopped) return;
      entry.state = data && (data.map || data.plain) ? "found" : "missing";
      // It looked before the new places were there.
      if (entry.state === "missing" && round !== this.round) return this.load(entry);
      if (data && entry.state === "found") this.fill(entry, data);
      else if (!entry.material.map) this.checker(entry);
      entry.material.needsUpdate = true;
      this.onChange();
    });
  }

  private fill({ material: m, pixels, name }: Entry, data: MaterialData) {
    m.map?.dispose();
    m.map = data.map && this.texture(data.map, pixels);
    m.color.setRGB(...data.color, THREE.SRGBColorSpace);
    m.side = data.twoSided ? THREE.DoubleSide : THREE.FrontSide;
    m.alphaTest = data.alphaTest ? 0.5 : 0;
    m.opacity = data.alpha;
    m.transparent = (data.translucent && !data.alphaTest) || data.alpha < 1;
    if (isTool(name)) m.side = THREE.FrontSide;
    m.depthWrite = !m.transparent;
    if (data.map2) blend(m, this.texture(data.map2, pixels));
  }

  /** The pink and black squares every Source player knows. */
  private checker({ material: m, pixels }: Entry) {
    const px = new Uint8Array([255, 0, 220, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 0, 220, 255]);
    m.color.set(0xffffff);
    m.map = this.texture({ width: pixels ? 128 : 0.25, height: pixels ? 128 : 0.25, format: "rgba", mips: [{ width: 2, height: 2, data: px }] }, true);
    m.map.magFilter = m.map.minFilter = THREE.NearestFilter;
  }

  private texture(t: TextureData, pixels: boolean): THREE.Texture {
    const [{ width, height, data }] = t.mips;
    const texture =
      t.format === "rgba"
        ? new THREE.DataTexture(data, width, height)
        : new THREE.CompressedTexture(t.mips, width, height, FORMATS[t.format]);
    if (t.format === "rgba" && t.mips.length > 1) texture.mipmaps = t.mips;
    texture.colorSpace = THREE.SRGBColorSpace;
    texture.wrapS = texture.wrapT = THREE.RepeatWrapping;
    texture.magFilter = THREE.LinearFilter;
    texture.minFilter = t.mips.length > 1 ? THREE.LinearMipmapLinearFilter : THREE.LinearFilter;
    texture.anisotropy = this.anisotropy;
    if (pixels) texture.repeat.set(1 / t.width, 1 / t.height);
    texture.needsUpdate = true;
    return texture;
  }
}

/** Terrain fades between two textures. Each point says how much of the second to show. */
function blend(m: THREE.MeshLambertMaterial, map2: THREE.Texture) {
  m.userData.map2 = map2;
  m.onBeforeCompile = (shader) => {
    shader.uniforms.map2 = { value: map2 };
    shader.vertexShader = shader.vertexShader
      .replace("void main() {", "attribute float blend;\nvarying float vBlend;\nvoid main() {\n\tvBlend = blend;");
    shader.fragmentShader = shader.fragmentShader
      .replace("void main() {", "uniform sampler2D map2;\nvarying float vBlend;\nvoid main() {")
      .replace(
        "#include <map_fragment>",
        "diffuseColor *= mix( texture2D( map, vMapUv ), texture2D( map2, vMapUv ), vBlend );",
      );
  };
  m.customProgramCacheKey = () => "blend";
}
