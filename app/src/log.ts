// What happened lately, for when someone reports a problem. It stays in memory and goes nowhere by itself.
const steps: string[] = [];
let message = "";
let error = "";

/** `what` is the kind of step, never what is in the map. */
export function did(what: string) {
  steps.push(what);
  if (steps.length > 5) steps.shift();
}
export const said = (text: string) => void (message = text);
export const broke = (e: unknown) => void (error = e instanceof Error ? (e.stack?.includes(e.message) ? e.stack : `${e.message}\n${e.stack ?? ""}`) : String(e));

/** Takes out folders and names of files, which can say who someone is. */
export function scrub(text: string, map: string | null): string {
  let out = text;
  const file = map?.split(/[\\/]/).pop() ?? "";
  for (const name of [map ?? "", file, file.replace(/\.\w+$/, "")]) if (name.length > 2) out = out.replaceAll(name, "(map)");
  // A folder can have spaces in it, so everything up to the end of the sentence goes.
  out = out.replace(/(?:\b[a-z]:[\\/]|\\\\).*?(?=["”'’<>|\n]|: |\. |$)/gi, "(file)");
  return out.replace(/[^\s"“'‘(]+\.(?:vmf|vmx|bsp|gma|blend1?|glb|gltf|obj|fbx|stl|lua)\b/gi, "(file)");
}

export interface Facts {
  version: string;
  windows: string;
  graphics: string;
  mode: string;
  map: string | null;
  /** Such as "18 brushes, 6 entities". */
  size: string;
  gmod: boolean | null;
}

const short = (text: string, most: number) => (text.length > most ? `${text.slice(0, most)}…` : text);

/** Everything that goes along with a report. */
export function details(f: Facts): string {
  const lines = [
    `Brushwork Editor ${f.version}, ${f.windows}${f.mode && `, ${f.mode}`}`,
    f.graphics && `Graphics: ${f.graphics}`,
    f.gmod === null ? "" : `Garry's Mod: ${f.gmod ? "found" : "not found"}`,
    f.size && `Map: ${f.size}`,
    `Last steps: ${steps.join(", ") || "none"}`,
    `Last message: ${short(scrub(message, f.map), 200) || "none"}`,
    error && `Error: ${short(scrub(error, f.map), 400)}`,
  ];
  return lines.filter(Boolean).join("\n");
}

export const whole = (what: string, along: string) => `${what.trim()}\n\n\`\`\`\n${along}\n\`\`\``;

const REST = "\n\n(The rest is copied. Paste it here.)";
/** The most that Windows opens, less the address itself. */
const MOST = 1900;

/** What is filled in on GitHub, and whether it had to be cut short. */
export function filled(what: string, along: string): { text: string; cut: boolean } {
  const first = what.trim().split("\n")[0];
  // Half a letter can't be put in an address.
  const safe = (s: string) => encodeURIComponent(s.replace(/[\ud800-\udfff]/gu, "?"));
  const text = (body: string) => `title=${safe(short(first, 70))}&body=${safe(body)}`;
  const all = text(whole(what, along));
  if (all.length <= MOST) return { text: all, cut: false };
  const letters = [...what.trim()];
  let [low, high] = [0, letters.length];
  while (low < high) {
    const mid = Math.ceil((low + high) / 2);
    if (text(letters.slice(0, mid).join("") + REST).length <= MOST) low = mid;
    else high = mid - 1;
  }
  return { text: text(letters.slice(0, low).join("") + REST), cut: true };
}

/** What Windows and the graphics card are called. */
export async function computer(): Promise<{ windows: string; graphics: string }> {
  const data = (navigator as { userAgentData?: { getHighEntropyValues(keys: string[]): Promise<{ platformVersion?: string }> } }).userAgentData;
  const seen = await data?.getHighEntropyValues(["platformVersion"]).catch(() => null);
  const number = parseInt(seen?.platformVersion ?? "");
  const gl = document.createElement("canvas").getContext("webgl");
  const card = gl?.getExtension("WEBGL_debug_renderer_info");
  const graphics = card ? cardName(String(gl!.getParameter(card.UNMASKED_RENDERER_WEBGL))) : "";
  gl?.getExtension("WEBGL_lose_context")?.loseContext();
  return { windows: !number ? "Windows" : number >= 13 ? "Windows 11" : "Windows 10", graphics };
}

/** "ANGLE (NVIDIA, NVIDIA GeForce RTX 4070 (0x2786) Direct3D11 …)" is "NVIDIA GeForce RTX 4070". */
export const cardName = (all: string) => /^ANGLE \([^,]*, (.+?) (?:\(0x|Direct3D)/.exec(all)?.[1] ?? all;
