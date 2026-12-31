// Shows a model that is not in the map yet: in the import window, and as small pictures.
import * as THREE from "three";
import { loadPicture } from "../map";
import type { ModelFile, ModelParts, ModelSettings } from "../models";

const SKY = 0x4a4f57;

/** The model in metres. One mesh for each object. */
export class Shape {
  readonly group = new THREE.Group();
  readonly meshes: THREE.Mesh<THREE.BufferGeometry, THREE.MeshLambertMaterial[]>[];
  private materials: THREE.MeshLambertMaterial[];
  private own: (THREE.Texture | null)[];
  private swapped = new Map<number, string>();
  private gone = false;
  onChange = () => {};
  /** Resolves when its pictures are there. */
  readonly ready: Promise<unknown>;

  constructor(readonly file: ModelFile) {
    const loads: Promise<unknown>[] = [];
    this.own = file.paints.map((p) => {
      if (!p.picture) return null;
      const t = new THREE.Texture();
      t.colorSpace = THREE.SRGBColorSpace;
      t.wrapS = t.wrapT = THREE.RepeatWrapping;
      t.flipY = false;
      const image = new Image();
      image.src = p.picture;
      loads.push(
        image.decode().then(
          () => {
            if (this.gone) return;
            t.image = image;
            t.needsUpdate = true;
            this.onChange();
          },
          () => {},
        ),
      );
      return t;
    });
    this.ready = Promise.all(loads);
    this.materials = file.paints.map((p, i) => {
      const [r, g, b, a] = p.color;
      const m = new THREE.MeshLambertMaterial({ map: this.own[i], side: p.twoSided ? THREE.DoubleSide : THREE.FrontSide });
      m.color.setRGB(r, g, b, THREE.SRGBColorSpace);
      if (p.see === "holes") m.alphaTest = 0.5;
      if (p.see === "through") Object.assign(m, { transparent: true, opacity: a, depthWrite: false });
      return m;
    });
    const plain = new THREE.MeshLambertMaterial({ color: 0xb0b0b0 });
    const all = new THREE.InterleavedBuffer(file.numbers, 8);
    this.meshes = file.objects.map((o) => {
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.InterleavedBufferAttribute(all, 3, 0));
      g.setAttribute("normal", new THREE.InterleavedBufferAttribute(all, 3, 3));
      g.setAttribute("uv", new THREE.InterleavedBufferAttribute(all, 2, 6));
      o.groups.forEach(([, start, count], i) => g.addGroup(start, count, i));
      g.setDrawRange(o.start, o.triangles * 3);
      const box = new THREE.Box3();
      const at = new THREE.Vector3();
      for (let i = o.start; i < o.start + o.triangles * 3; i++) box.expandByPoint(at.fromArray(file.numbers, i * 8));
      g.boundingBox = box;
      g.boundingSphere = box.getBoundingSphere(new THREE.Sphere());
      const mesh = new THREE.Mesh(
        g,
        o.groups.map(([p]) => this.materials[p] ?? plain),
      );
      this.group.add(mesh);
      return mesh;
    });
  }

  /** Puts textures of the game on it. */
  swap(swaps: Record<string, string>) {
    this.file.paints.forEach((p, i) => {
      const name = swaps[p.name] ?? "";
      if ((this.swapped.get(i) ?? "") === name) return;
      this.swapped.set(i, name);
      const put = (map: THREE.Texture | null, color: THREE.Color) => {
        const m = this.materials[i];
        if (m.map && m.map !== this.own[i]) m.map.dispose();
        m.map = map;
        m.color.copy(color);
        m.needsUpdate = true;
        this.onChange();
      };
      const [r, g, b] = p.color;
      if (!name) return put(this.own[i], new THREE.Color().setRGB(r, g, b, THREE.SRGBColorSpace));
      void loadPicture(name, true).then((found) => {
        if (!found || this.gone || this.swapped.get(i) !== name) return;
        for (let n = 3; n < found.data.length; n += 4) found.data[n] = 255;
        const t = new THREE.DataTexture(found.data, found.width, found.height);
        t.colorSpace = THREE.SRGBColorSpace;
        t.wrapS = t.wrapT = THREE.RepeatWrapping;
        t.magFilter = t.minFilter = THREE.LinearFilter;
        t.needsUpdate = true;
        put(t, new THREE.Color(0xffffff));
      });
    });
  }

  dispose() {
    this.gone = true;
    for (const m of this.meshes) m.geometry.dispose();
    for (const m of this.materials) m.map?.dispose(), m.dispose();
    for (const t of this.own) t?.dispose();
  }
}

function lights(): THREE.Object3D[] {
  const sun = new THREE.DirectionalLight(0xffffff, 1.9);
  sun.position.set(0.6, -0.8, 1);
  return [sun, new THREE.HemisphereLight(0xffffff, 0x777777, 2)];
}

function camera() {
  const c = new THREE.PerspectiveCamera(30, 1, 0.01, 100000);
  c.up.set(0, 0, 1);
  return c;
}

/** Room for the whole ball, also when the picture is narrow. */
const away = (radius: number, aspect: number) => Math.max(radius, 1e-3) / Math.sin(Math.atan(Math.tan(THREE.MathUtils.degToRad(15)) * Math.min(1, aspect)));

/** Small pictures: of everything first, then of each object. */
export async function shapePictures(shape: Shape, upright: boolean): Promise<string[]> {
  await shape.ready;
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
  const scene = new THREE.Scene();
  const view = camera();
  const holder = new THREE.Group();
  if (upright) holder.rotation.x = -Math.PI / 2;
  scene.add(...lights(), holder);
  const home = shape.group.parent;
  holder.add(shape.group);
  scene.updateMatrixWorld(true);
  const take = (list: THREE.Mesh[], w: number, h: number) => {
    const box = new THREE.Box3();
    for (const m of shape.meshes) m.visible = list.includes(m as THREE.Mesh);
    for (const m of list) box.union(m.geometry.boundingBox!.clone().applyMatrix4(m.matrixWorld));
    const ball = box.getBoundingSphere(new THREE.Sphere());
    renderer.setSize(w, h, false);
    view.aspect = w / h;
    view.near = ball.radius / 100;
    view.far = ball.radius * 20;
    view.updateProjectionMatrix();
    view.position.copy(ball.center).add(new THREE.Vector3(0.75, -0.9, 0.45).normalize().multiplyScalar(away(ball.radius, w / h)));
    view.lookAt(ball.center);
    renderer.render(scene, view);
    return renderer.domElement.toDataURL();
  };
  const all = shape.meshes as THREE.Mesh[];
  const out = [take(all, 200, 240), ...all.slice(0, 60).map((m) => take([m], 124, 88))];
  for (const m of all) m.visible = true;
  shape.group.removeFromParent();
  home?.add(shape.group);
  renderer.dispose();
  renderer.forceContextLoss();
  return out;
}

export type Tab = "looks" | "bumps" | "blocks";

/** The view in the import window. Drag turns it, the wheel zooms. */
export class Stage {
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private view = camera();
  private holder = new THREE.Group();
  private hulls = new THREE.Group();
  private outline = new THREE.Box3Helper(new THREE.Box3(), 0xff9a3c);
  private turn = { yaw: -0.7, pitch: 0.38, zoom: 1 };
  private middle = new THREE.Vector3();
  private radius = 1;
  private next = 0;
  private watcher: ResizeObserver;

  constructor(
    private canvas: HTMLCanvasElement,
    private shape: Shape,
  ) {
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, preserveDrawingBuffer: true });
    this.renderer.setPixelRatio(devicePixelRatio);
    this.scene.background = new THREE.Color(SKY);
    this.holder.matrixAutoUpdate = false;
    this.holder.add(shape.group);
    this.scene.add(...lights(), this.holder, this.hulls, this.outline);
    shape.onChange = () => this.draw();
    this.watcher = new ResizeObserver(() => this.draw());
    this.watcher.observe(canvas.parentElement!);
    canvas.onpointerdown = (e) => {
      canvas.setPointerCapture(e.pointerId);
      canvas.onpointermove = (m) => {
        this.turn.yaw -= m.movementX * 0.008;
        this.turn.pitch = Math.min(1.5, Math.max(-1.5, this.turn.pitch + m.movementY * 0.008));
        this.draw();
      };
    };
    canvas.onlostpointercapture = () => (canvas.onpointermove = null);
    canvas.onwheel = (e) => {
      e.preventDefault();
      this.turn.zoom = Math.min(4, Math.max(0.1, this.turn.zoom * 1.0015 ** e.deltaY));
      this.draw();
    };
  }

  show(settings: ModelSettings, parts: ModelParts | null, tab: Tab, chosen: string) {
    const { file, meshes } = this.shape;
    this.shape.swap(settings.swaps);
    // The same as `sized` on the Rust side: turned, moved, then made larger.
    const m = new THREE.Matrix4();
    if (settings.upright) m.set(1, 0, 0, 0, 0, 0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1);
    const [x, y, z] = parts?.base ?? [0, 0, 0];
    this.holder.matrix.copy(new THREE.Matrix4().makeScale(settings.unit, settings.unit, settings.unit).multiply(new THREE.Matrix4().makeTranslation(-x, -y, -z)).multiply(m));
    this.holder.updateMatrixWorld(true);
    const all = new THREE.Box3();
    this.outline.visible = false;
    file.objects.forEach((o, i) => {
      const use = settings.uses[o.name] ?? "prop";
      meshes[i].visible = use !== "leave" && (tab === "looks" ? use !== "bump" : false);
      if (use === "leave") return;
      const box = meshes[i].geometry.boundingBox!.clone().applyMatrix4(this.holder.matrix);
      all.union(box);
      if (o.name !== chosen || tab !== "looks") return;
      this.outline.box.copy(box);
      this.outline.visible = true;
    });
    this.outline.updateMatrixWorld(true);
    if (!all.isEmpty()) {
      const ball = all.getBoundingSphere(new THREE.Sphere());
      this.middle.copy(ball.center);
      this.radius = ball.radius;
    }
    this.fillHulls(parts, tab);
    this.draw();
  }

  dispose() {
    cancelAnimationFrame(this.next);
    this.watcher.disconnect();
    this.empty();
    this.outline.dispose();
    this.shape.group.removeFromParent();
    this.shape.onChange = () => {};
    this.renderer.dispose();
  }

  private empty() {
    for (const o of [...this.hulls.children] as (THREE.Mesh | THREE.LineSegments)[]) {
      o.removeFromParent();
      o.geometry.dispose();
      (o.material as THREE.Material).dispose();
    }
  }

  private fillHulls(parts: ModelParts | null, tab: Tab) {
    this.empty();
    if (!parts || tab === "looks") return;
    // Bumps come first, then the blocks.
    const counts = tab === "bumps" ? parts.bumps : parts.blocks.map(([, n]) => n);
    let at = tab === "bumps" ? 0 : parts.bumps.reduce((a, n) => a + n, 0);
    counts.forEach((n, i) => {
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(parts.numbers.subarray(at * 3, (at + n) * 3), 3));
      g.computeVertexNormals();
      at += n;
      // Neighbours get colours far apart.
      const color = new THREE.Color().setHSL((i * 0.382) % 1, 0.45, 0.6);
      this.hulls.add(new THREE.Mesh(g, new THREE.MeshLambertMaterial({ color })));
      this.hulls.add(new THREE.LineSegments(new THREE.EdgesGeometry(g, 5), new THREE.LineBasicMaterial({ color: 0x1c1c1c })));
    });
  }

  private draw() {
    if (this.next) return;
    this.next = requestAnimationFrame(() => {
      this.next = 0;
      const box = this.canvas.parentElement;
      if (!box?.clientWidth || !box.clientHeight) return;
      this.renderer.setSize(box.clientWidth, box.clientHeight);
      const { yaw, pitch, zoom } = this.turn;
      const { view } = this;
      view.aspect = box.clientWidth / box.clientHeight;
      const far = away(this.radius, view.aspect);
      view.near = this.radius / 200;
      view.far = far * 5 + this.radius * 2;
      view.updateProjectionMatrix();
      view.position.set(Math.sin(-yaw) * Math.cos(pitch), -Math.cos(yaw) * Math.cos(pitch), Math.sin(pitch)).multiplyScalar(far * zoom).add(this.middle);
      view.lookAt(this.middle);
      this.renderer.render(this.scene, view);
    });
  }
}
