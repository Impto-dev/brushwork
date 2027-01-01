// The light in the map, worked out by the Rust side, on the surfaces and props of the 3D view.
import * as THREE from "three";
import type { LightData, MapData } from "../map";

/** How the 3D view shows the map. */
export interface Look {
  lit: boolean;
  /** Steps brighter or darker than the game. Each step doubles. */
  brightness: number;
  shadows: boolean;
  /** Lamps that start switched off shine too. */
  off: boolean;
}

export const LOOK: Look = { lit: false, brightness: 0, shadows: true, off: false };

/** Numbers for each side and each prop. The Rust side has the same. */
const FACE = 10;
const PROP = 19;
const TERRAIN = 3;
/** Never quite black, or you could not see what you are doing. */
const DARKEST = 0.012;
/** Props in one row of their texture. */
const ROW = 256;

const faceId = (key: number, side: number) => key * 1024 + side;

const black = () => new THREE.DataTexture(new Uint8Array(4), 1, 1);

export class Light {
  /** Shared by every material, so switching costs nothing. */
  readonly uniforms = { lit: { value: 0 }, glowSheet: { value: black() }, glowProps: { value: black() }, exposure: { value: 1 } };
  private data: LightData | null = null;
  private starts: Float32Array = new Float32Array();
  private faces = new Map<number, number>();
  private props = new Map<number, number>();

  /** Lamps found, or nothing while it is not known. */
  get lamps(): number | null {
    return this.data?.lamps ?? null;
  }

  show(on: boolean) {
    // A map without lamps is fully bright in the game too.
    this.uniforms.lit.value = on && this.data?.lamps ? 1 : 0;
  }

  get shown() {
    return this.uniforms.lit.value === 1;
  }

  set(data: LightData | null) {
    const { glowSheet, glowProps } = this.uniforms;
    glowSheet.value.dispose();
    glowProps.value.dispose();
    this.faces.clear();
    this.props.clear();
    this.data = data;
    if (!data?.lamps) {
      glowSheet.value = black();
      glowProps.value = black();
      return;
    }
    const { faces, props, sheet, size } = data;
    this.starts = new Float32Array(faces.buffer, faces.byteOffset, faces.length);
    for (let f = 0; f < faces.length; f += FACE) this.faces.set(faceId(faces[f], faces[f + 1]), f);
    const map = new THREE.DataTexture(sheet, size[0], size[1], THREE.RGBFormat, THREE.UnsignedInt5999Type);
    map.minFilter = map.magFilter = THREE.LinearFilter;
    map.needsUpdate = true;
    glowSheet.value = map;
    const count = props.length / PROP;
    const cubes = new Float32Array(ROW * 6 * 4 * Math.max(1, Math.ceil(count / ROW)));
    const from = new Float32Array(props.buffer, props.byteOffset, props.length);
    for (let p = 0; p < count; p++) {
      this.props.set(props[p * PROP], p);
      for (let n = 0; n < 6; n++) cubes.set(from.subarray(p * PROP + 1 + n * 3, p * PROP + 4 + n * 3), (p * 6 + n) * 4);
    }
    const table = new THREE.DataTexture(cubes, ROW * 6, cubes.length / (ROW * 6 * 4), THREE.RGBAFormat, THREE.FloatType);
    table.needsUpdate = true;
    glowProps.value = table;
  }

  /** Where every point of a map is in the sheet of light, from 0 to 1, or -1 for no light. */
  places({ items, faces, indices, vertices }: MapData, out: Float32Array) {
    out.fill(-1);
    if (!this.data?.lamps) return;
    const { faces: known, size } = this.data;
    for (let f = 0; f < faces.length; f += 4) {
      const at = this.faces.get(faceId(items[faces[f]].key, faces[f + 3]));
      if (at === undefined) continue;
      const [start, end] = [faces[f + 1], faces[f + 1] + faces[f + 2]];
      const [how, left, top, width, height] = known.subarray(at + 2, at + 7);
      const [x0, y0, step] = this.starts.subarray(at + 7, at + 10);
      let first = Infinity;
      let last = 0;
      if (how === TERRAIN)
        for (let i = start; i < end; i++) {
          first = Math.min(first, indices[i]);
          last = Math.max(last, indices[i]);
        }
      const row = Math.round(Math.sqrt(last - first + 1));
      for (let i = start; i < end; i++) {
        const v = indices[i];
        const x = how === TERRAIN ? ((v - first) % row) * step : (vertices[v * 9 + ((how + 1) % 3)] - x0) / step;
        const y = how === TERRAIN ? Math.floor((v - first) / row) * step : (vertices[v * 9 + ((how + 2) % 3)] - y0) / step;
        // Older light on a side that has grown: its edge goes on.
        out[v * 2] = (left + 0.5 + Math.min(width - 1, Math.max(0, x))) / size[0];
        out[v * 2 + 1] = (top + 0.5 + Math.min(height - 1, Math.max(0, y))) / size[1];
      }
    }
  }

  /** Which light a prop gets, or -1. */
  prop(key: number): number {
    return this.props.get(key) ?? -1;
  }

  dispose() {
    this.uniforms.glowSheet.value.dispose();
    this.uniforms.glowProps.value.dispose();
  }
}

/** Teaches a material to show the light. Terrain also fades to a second texture. */
export function dress(m: THREE.MeshLambertMaterial, brush: boolean, light: Light, map2: THREE.Texture | null) {
  const prop = `
#ifdef USE_INSTANCING_COLOR
	vGlow = vec3( -1.0 );
	if ( lit > 0.5 && instanceColor.x >= 0.0 ) {
		int n = int( instanceColor.x + 0.5 );
		ivec2 at = ivec2( ( n % ${ROW} ) * 6, n / ${ROW} );
		vec3 way = normalize( mat3( instanceMatrix ) * normal );
		vec3 part = way * way;
		vGlow = part.x * texelFetch( glowProps, at + ivec2( way.x > 0.0 ? 0 : 1, 0 ), 0 ).rgb
			+ part.y * texelFetch( glowProps, at + ivec2( way.y > 0.0 ? 2 : 3, 0 ), 0 ).rgb
			+ part.z * texelFetch( glowProps, at + ivec2( way.z > 0.0 ? 4 : 5, 0 ), 0 ).rgb;
	}
#else
	vGlow = vec3( -1.0 );
#endif`;
  m.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, light.uniforms, map2 && { map2: { value: map2 } });
    const both = "varying vec3 vGlow;\nvarying float vBlend;\nuniform float lit;\n";
    shader.vertexShader = shader.vertexShader.replace(
      "void main() {",
      `${both}${brush ? "attribute vec2 glow;\nattribute float blend;" : "uniform sampler2D glowProps;"}
void main() {
	vBlend = ${brush ? "blend" : "0.0"};
	${brush ? "vGlow = vec3( glow, 0.0 );" : prop}`,
    );
    let { fragmentShader } = shader;
    fragmentShader = fragmentShader
      .replace("void main() {", `${both}uniform float exposure;\nuniform sampler2D glowSheet;\n${map2 ? "uniform sampler2D map2;\n" : ""}void main() {`)
      // Props use the place of a colour to say which light is theirs.
      .replace("#include <color_fragment>", "")
      .replace(
        "#include <opaque_fragment>",
        `if ( lit > 0.5 && vGlow.x >= 0.0 ) outgoingLight = diffuseColor.rgb * exposure * max( vec3( ${DARKEST} ), ${brush ? "texture2D( glowSheet, vGlow.xy ).rgb" : "vGlow"} );
	#include <opaque_fragment>`,
      );
    if (map2) fragmentShader = fragmentShader.replace("#include <map_fragment>", "diffuseColor *= mix( texture2D( map, vMapUv ), texture2D( map2, vMapUv ), vBlend );");
    shader.fragmentShader = fragmentShader;
  };
  m.customProgramCacheKey = () => `${brush ? "brush" : "prop"} ${map2 ? "blend" : ""}`;
}

/** A light bulb, for lamps in the lit view. */
export function bulb(): THREE.Texture {
  const c = document.createElement("canvas");
  c.width = c.height = 64;
  const p = c.getContext("2d")!;
  p.fillStyle = "#1d1d1dd9";
  p.strokeStyle = "#f5d04c";
  p.lineWidth = 4;
  p.beginPath();
  p.arc(32, 32, 29, 0, Math.PI * 2);
  p.fill();
  p.stroke();
  p.translate(12, 12);
  p.scale(2.5, 2.5);
  p.lineWidth = 1.5;
  p.stroke(new Path2D("M5.5 11a4.5 4.5 0 1 1 5 0v1.5h-5zM6.5 14.5h3"));
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

/** How a ball looks that shows a sky, a horizon and a floor. */
export function mirror(): THREE.Texture {
  const c = document.createElement("canvas");
  c.width = c.height = 64;
  const p = c.getContext("2d")!;
  const all = p.createRadialGradient(22, 18, 0, 30, 30, 36);
  for (const [at, color] of [[0, "#ffffff"], [0.18, "#c8def5"], [0.55, "#7d90a3"], [0.72, "#5f4a42"], [1, "#2a2220"]] as const) all.addColorStop(at, color);
  p.fillStyle = all;
  p.fillRect(0, 0, 64, 64);
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}
