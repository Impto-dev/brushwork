// Small pictures for the asset shelf. Made when they come into view, then kept.
import * as THREE from "three";
import { loadModel, loadPicture } from "./map";
import { Assets } from "./viewport/assets";
import { Queue } from "./viewport/materials";

/** `second` is the other texture of a material that blends two. */
export type PictureKind = "material" | "second" | "prop";

const kept = new Map<string, Promise<ImageBitmap | null>>();
const pictures = new Queue(6);
const queues = { material: pictures, second: pictures, prop: new Queue(1) };

/** The picture, or nothing when the game does not have it. `wanted` lets it skip what scrolled away. */
export function picture(kind: PictureKind, name: string, wanted: () => boolean): Promise<ImageBitmap | null> {
  const key = `${kind} ${name}`;
  const have = kept.get(key);
  if (have) return have;
  const made = new Promise<ImageBitmap | null>((resolve) =>
    queues[kind].add(async () => {
      if (!wanted()) {
        kept.delete(key);
        return resolve(null);
      }
      resolve(await (kind === "prop" ? ofProp(name) : ofMaterial(name, kind === "second")).catch(() => null));
    }),
  );
  kept.set(key, made);
  return made;
}

/** These look different now. */
export function forgetPictures(names: (name: string) => boolean) {
  for (const key of [...kept.keys()]) if (names(key.slice(key.indexOf(" ") + 1))) kept.delete(key);
}

/** The game has more to offer now, so forget what was missing. */
export async function forgetMissing() {
  for (const [key, p] of [...kept]) if (!(await p)) kept.delete(key);
}

async function ofMaterial(name: string, second: boolean) {
  const p = await loadPicture(name, false, second);
  if (!p) return null;
  // Many textures keep something else than transparency in their alpha.
  for (let i = 3; i < p.data.length; i += 4) p.data[i] = 255;
  return createImageBitmap(new ImageData(p.data, p.width, p.height));
}

let studio: { renderer: THREE.WebGLRenderer; scene: THREE.Scene; camera: THREE.PerspectiveCamera } | null = null;

function makeStudio() {
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
  renderer.setSize(128, 128, false);
  const scene = new THREE.Scene();
  const sun = new THREE.DirectionalLight(0xffffff, 2);
  sun.position.set(0.6, -0.8, 1);
  scene.add(sun, new THREE.HemisphereLight(0xffffff, 0x888888, 2));
  const camera = new THREE.PerspectiveCamera(30, 1, 0.1, 100000);
  camera.up.set(0, 0, 1);
  return { renderer, scene, camera };
}

async function ofProp(path: string) {
  if (!(await loadModel(path, 0))) return null;
  const { renderer, scene, camera } = (studio ??= makeStudio());
  const assets = new Assets(1);
  const model = await new Promise<ReturnType<Assets["model"]>>((resolve) => {
    const look = () => {
      const m = assets.model(path, 0);
      if (m !== undefined) resolve(m);
    };
    assets.onChange = look;
    look();
  });
  await assets.materials.settled();
  if (!model?.materials.length) {
    assets.dispose();
    return null;
  }
  const mesh = new THREE.Mesh(model.geometry, model.materials);
  const ball = model.geometry.boundingBox!.getBoundingSphere(new THREE.Sphere());
  const away = Math.max(ball.radius, 1) / Math.sin(THREE.MathUtils.degToRad(15));
  camera.position.copy(ball.center).add(new THREE.Vector3(0.75, -0.55, 0.4).normalize().multiplyScalar(away));
  camera.lookAt(ball.center);
  scene.add(mesh);
  renderer.render(scene, camera);
  scene.remove(mesh);
  assets.dispose();
  return createImageBitmap(renderer.domElement);
}
