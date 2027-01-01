// A few things with links between them, for tests.
import type { EntityClass, Item, MapData, Signal } from "./map";

export function thing(key: number, label: string, name = "", outputs: [string, string][] = [], values: Record<string, string | number> = {}, size: Item["high"] = [64, 8, 100]): Item {
  const all = Object.entries(values).map(([k, v]): [string, string] => [k, String(v)]);
  return { key, kind: "entity", id: String(key), label, name, parent: null, hidden: false, skipped: false, groups: [], broken: false, origin: null, angles: [0, 0, 0], model: "", skin: 0, scale: 1, low: [0, 0, 0], high: size, sides: 0, land: [], materials: [], values: all, outputs, edges: [0, 0] };
}

export const mapOf = (...items: Item[]): MapData => ({ items, materials: [], batches: [], vertices: new Float32Array(), indices: new Uint32Array(), faces: new Uint32Array(), edges: new Float32Array() });

const signals = (list: string): Signal[] => list.split(" ").filter(Boolean).map((n) => ({ name: n.replace("=", ""), kind: n.endsWith("=") ? "float" : "void", about: "" }));
const kind = (name: string, inputs: string, outputs: string): EntityClass => ({ name, solid: false, about: "", keys: [], inputs: signals(`Kill ${inputs}`), outputs: signals(`OnUser1 ${outputs}`) });

export const classes = [
  kind("func_button", "Lock Unlock Press", "OnPressed OnIn OnOut OnUseLocked"),
  kind("func_door", "Close Open Toggle Lock Unlock", "OnOpen OnClose OnFullyOpen OnFullyClosed"),
  kind("light", "TurnOff TurnOn Toggle", ""),
  kind("ambient_generic", "PlaySound StopSound", ""),
  kind("trigger_multiple", "Enable Disable", "OnStartTouch OnEndTouch OnTrigger"),
  kind("logic_relay", "Trigger Enable Disable", "OnTrigger"),
  kind("logic_timer", "Enable Disable FireTimer", "OnTimer"),
  kind("math_counter", "Add= Subtract= SetValue=", "OutValue= OnHitMax OnHitMin"),
  kind("logic_auto", "", "OnMapSpawn"),
  kind("env_steam", "TurnOn", ""),
];
