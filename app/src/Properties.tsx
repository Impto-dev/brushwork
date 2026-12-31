import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useState } from "react";
import type { Command } from "./commands";
import { type ClassKey, type EntityClass, type Item, type MapData } from "./map";
import { PartsPanel } from "./PartsPanel";
import { fitTo, loadSheet } from "./parts";
import { Picture } from "./Shelf";
import type { Selection } from "./viewport/tools";

interface Props {
  map: MapData;
  selection: Selection;
  classes: EntityClass[];
  material: string;
  textureLock: boolean;
  onCommand: (command: Command) => void;
  /** Starts the tool that shows the parts beside the mouse. */
  onPart?: () => void;
  /** Goes to where you change what sets off what. */
  onLinks?: () => void;
}

export function Properties(p: Props) {
  const { map, selection } = p;
  const items = useMemo(() => {
    const keys = new Set(selection.keys);
    return map.items.filter((i) => keys.has(i.key));
  }, [map, selection.keys]);
  if (selection.faces.length) return <FaceProperties {...p} />;
  if (!items.length) return <p className="empty">Nothing selected.</p>;
  return <ThingProperties {...p} items={items} />;
}

function ThingProperties({ map, items, classes, material, textureLock, onCommand, onLinks }: Props & { items: Item[] }) {
  const [first] = items;
  const keys = items.map((i) => i.key);
  const places = new Set(items.map((i) => map.items.indexOf(i)));
  const parts = map.items.filter((i) => i.kind === "brush" && (places.has(map.items.indexOf(i)) || (i.parent !== null && places.has(i.parent))));
  const entities = items.filter((i) => i.kind === "entity");
  const materials = [...new Set(parts.flatMap((i) => i.materials))];
  const low = [0, 1, 2].map((n) => Math.min(...items.map((i) => i.low[n])));
  const high = [0, 1, 2].map((n) => Math.max(...items.map((i) => i.high[n])));
  const title = items.length > 1 ? `${items.length} things` : first.kind === "brush" ? "Brush" : first.label;

  const transform = (matrix: number[]) => onCommand({ do: "transform", keys, matrix, textureLock });
  const moveTo = (axis: number, to: number) => {
    const m = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
    m[axis * 4 + 3] = to - low[axis];
    transform(m);
  };
  const resize = (axis: number, to: number) => {
    const by = to / (high[axis] - low[axis]);
    if (!(by > 0) || !Number.isFinite(by)) return;
    const m = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
    m[axis * 5] = by;
    m[axis * 4 + 3] = low[axis] * (1 - by);
    transform(m);
  };

  return (
    <div className="props">
      <h2>{title}</h2>
      {parts.some((i) => i.broken) && <p className="warn">This brush is not a closed shape, so the compiler may drop it.</p>}
      {items.every((i) => i.hidden) && <p className="muted">Hidden in the map file, so the views leave it out.</p>}
      {parts.length > 0 && (
        <>
          <Three name="Position" values={low} onChange={moveTo} />
          <Three name="Size" values={high.map((h, i) => h - low[i])} onChange={resize} />
        </>
      )}
      <div className="buttons">
        {parts.length > 0 && entities.length === 0 && (
          <>
            <button onClick={() => onCommand({ do: "tie", keys, class: "func_detail" })} title="Detail does not slow down the map's visibility step">
              Make detail
            </button>
            <button onClick={() => onCommand({ do: "hollow", keys, wall: 16 })} title="Turn the block into a room with walls 16 thick">
              Make room
            </button>
          </>
        )}
        {parts.length > 0 && entities.length > 0 && <button onClick={() => onCommand({ do: "untie", keys })}>Back to brushes</button>}
        {parts.length > 0 && material && (
          <button onClick={() => onCommand({ do: "paint", faces: [], keys, material })} title={material}>
            Put on {short(material)}
          </button>
        )}
      </div>
      {entities.length === 1 && items.length === 1 && <Settings key={first.key} item={first} classes={classes} onCommand={onCommand} />}
      {materials.length > 0 && <h3>Materials</h3>}
      {materials.slice(0, 40).map((m) => (
        <p key={m} className="path">
          {map.materials[m]}
        </p>
      ))}
      {items.length === 1 && first.outputs.length > 0 && (
        <>
          <h3>Sets off</h3>
          <dl>
            {first.outputs.map(([k, v], i) => (
              // Newer maps separate the parts with an invisible character.
              <Row key={i} name={k} value={v.split(/[,\x1b]/).filter(Boolean).join(", ")} />
            ))}
          </dl>
          {onLinks && (
            <div className="buttons">
              <button onClick={onLinks}>Change these</button>
            </div>
          )}
        </>
      )}
    </div>
  );
}

const short = (path: string) => path.split("/").pop() ?? path;

function Row({ name, value }: { name: string; value: string }) {
  return (
    <>
      <dt title={name}>{name}</dt>
      <dd>{value}</dd>
    </>
  );
}

/** The settings of one entity, with the names and choices the game's own files give them. */
function Settings({ item, classes, onCommand }: { item: Item; classes: EntityClass[]; onCommand: Props["onCommand"] }) {
  const kind = classes.find((c) => c.name === item.label.toLowerCase());
  const [adding, setAdding] = useState("");
  const have = new Map(item.values.map(([k, v]) => [k.toLowerCase(), v]));
  const set = (key: string, value: string) => value !== (have.get(key) ?? "") && onCommand({ do: "setValues", keys: [item.key], values: [[key, value]] });
  const known = kind?.keys ?? [];
  const extra = [...have].filter(([k]) => k !== "id" && k !== "classname" && !known.some((d) => d.name === k));
  return (
    <>
      {kind?.about && <p className="about" title={kind.about}>{kind.about}</p>}
      <div className="field">
        <span>Kind</span>
        <Text value={item.label} label="Kind" onDone={(v) => v && set("classname", v)} />
      </div>
      {known.map((d) => (
        <Setting key={d.name} def={d} value={have.get(d.name)} onChange={(v) => set(d.name, v)} />
      ))}
      {extra.map(([k, v]) => (
        <div className="field" key={k}>
          <span>{k}</span>
          <Text value={v} label={k} onDone={(n) => set(k, n)} />
        </div>
      ))}
      <form
        className="field"
        onSubmit={(e) => {
          e.preventDefault();
          if (adding.trim()) set(adding.trim(), "1");
          setAdding("");
        }}
      >
        <span>Add setting</span>
        <input value={adding} placeholder="name, then Enter" aria-label="Name of the new setting" onChange={(e) => setAdding(e.target.value)} />
      </form>
    </>
  );
}

function Setting({ def, value, onChange }: { def: ClassKey; value: string | undefined; onChange: (value: string) => void }) {
  const now = value ?? def.default;
  const title = [def.name, def.about].filter(Boolean).join("\n");
  if (def.kind === "flags") {
    const on = Number(now) || 0;
    if (!def.choices.length) return null;
    return (
      <div className="field">
        <span title={title}>{def.label === def.name ? "Options" : def.label}</span>
        <div className="flags">
          {def.choices.map(([bit, label]) => (
            <label key={bit}>
              <input type="checkbox" checked={(on & Number(bit)) !== 0} onChange={() => onChange(String((on ^ Number(bit)) >>> 0))} />
              {label}
            </label>
          ))}
        </div>
      </div>
    );
  }
  return (
    <div className="field">
      <span title={title}>{def.label}</span>
      {def.choices.length > 0 ? (
        <select value={now} aria-label={def.label} title={title} onChange={(e) => onChange(e.target.value)}>
          {!def.choices.some(([v]) => v === now) && <option value={now}>{now || "Not set"}</option>}
          {def.choices.map(([v, label]) => (
            <option key={v} value={v}>
              {label || v}
            </option>
          ))}
        </select>
      ) : (
        <Text value={value ?? ""} hint={def.default} label={def.label} onDone={onChange} />
      )}
    </div>
  );
}

/** A text box that only changes the map when you press Enter or leave it. */
export function Text({ value, hint, label, onDone }: { value: string; hint?: string; label: string; onDone: (value: string) => void }) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  return (
    <input
      value={text}
      placeholder={hint}
      aria-label={label}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => {
        if (text !== value) onDone(text);
        // If the map refuses it, the old value comes back.
        setText(value);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
        if (e.key === "Escape") setText(value);
      }}
    />
  );
}

const tidy = (n: number) => String(Math.round(n * 1000) / 1000);

export function Three({ name, values, onChange, parts = ["X", "Y", "Z"] }: { name: string; values: number[]; parts?: string[]; onChange: (part: number, value: number) => void }) {
  return (
    <div className="field">
      <span>{name}</span>
      <div className="three">
        {values.map((v, i) => (
          <Text key={i} value={tidy(v)} label={`${name} ${parts[i]}`} onDone={(t) => t.trim() !== "" && Number.isFinite(Number(t)) && onChange(i, Number(t))} />
        ))}
      </div>
    </div>
  );
}

interface FaceTexture {
  material: string;
  shift: [number, number];
  scale: [number, number];
}

function FaceProperties({ map, selection: { faces }, material, onCommand, onPart }: Props) {
  const [now, setNow] = useState<FaceTexture | null>(null);
  const [face] = faces;
  useEffect(() => {
    let here = true;
    invoke<FaceTexture | null>("face_texture", { face }).then((t) => here && setNow(t), () => {});
    return () => void (here = false);
    // The map is a new one after every change.
  }, [map, face]);
  if (!now) return null;
  const change = (key: "shift" | "scale", part: number, value: number) => {
    const pair: [number | null, number | null] = [null, null];
    pair[part] = value;
    onCommand({ do: "texture", faces, shift: [null, null], scale: [null, null], turn: 0, [key]: pair });
  };
  const turn = (by: number) => onCommand({ do: "texture", faces, shift: [null, null], scale: [null, null], turn: by });
  const fit = async () => {
    const s = await loadSheet(now.material);
    if (s) onCommand({ ...fitTo(faces, s.whole, s, [0, 0], false), straight: false });
  };
  return (
    <div className="props">
      <h2>{faces.length > 1 ? `${faces.length} faces` : "Face"}</h2>
      <div className="look">
        <Picture kind="material" name={now.material} />
        <span className="path">{now.material}</span>
      </div>
      <Three name="Texture size" parts={["across", "down"]} values={now.scale} onChange={(i, v) => change("scale", i, v)} />
      <Three name="Shift" parts={["across", "down"]} values={now.shift} onChange={(i, v) => change("shift", i, v)} />
      <div className="buttons">
        {material && material !== now.material && (
          <button onClick={() => onCommand({ do: "paint", faces, keys: [], material })} title={material}>
            Put on {short(material)}
          </button>
        )}
        <button onClick={() => void fit()}>Fit to face</button>
        <button onClick={() => onCommand({ do: "alignTexture", faces })}>Straighten</button>
        <button onClick={() => turn(-15)}>Turn left</button>
        <button onClick={() => turn(15)}>Turn right</button>
        {!map.items.some((i) => i.key === face.key && i.land.includes(face.side)) && (
          <button onClick={() => onCommand({ do: "bend", faces })} title="Then you can shape it and paint it with the terrain tool">
            Make terrain
          </button>
        )}
      </div>
      <h3>Parts of this texture</h3>
      <PartsPanel material={now.material} map={map} faces={faces} onCommand={onCommand} />
      {onPart && (
        <div className="buttons">
          <button onClick={onPart} title="Shows the parts beside the mouse while you point at faces">
            Pick in the view
          </button>
        </div>
      )}
    </div>
  );
}
