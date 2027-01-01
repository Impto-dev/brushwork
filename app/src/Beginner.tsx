// The parts of the screen only Beginner mode has: named tools, a guide, and the settings people change most.
import { useEffect, useState, type ReactNode } from "react";
import type { Command, FaceId } from "./commands";
import type { Step } from "./guide";
import { Icon, iconOr, type IconName } from "./Icon";
import { fileName, loadModel, type EntityClass, type Item, type MapData } from "./map";
import { PartsPanel } from "./PartsPanel";
import { Three, Properties } from "./Properties";
import type { Script } from "./scripts";
import { Picture } from "./Shelf";
import { LAMP, type Selection, type ToolName } from "./viewport/tools";

/** Props have no tool of their own: they are placed with the entity tool. */
export const EASY: { title?: string; tools: { tool: ToolName; mine?: boolean; icon: IconName; name: string; tip: string }[] }[] = [
  {
    tools: [
      { tool: "select", icon: "select", name: "Select", tip: "Click something to change it" },
      { tool: "move", icon: "move", name: "Move", tip: "Click something, then drag it or one of its arrows" },
      { tool: "rotate", icon: "rotate", name: "Turn", tip: "Click something, then drag a ring" },
      { tool: "scale", icon: "scale", name: "Resize", tip: "Click something, then drag a square" },
    ],
  },
  {
    title: "Build",
    tools: [
      { tool: "room", icon: "room", name: "Room", tip: "Drag on the ground to draw a room" },
      { tool: "wall", icon: "wall", name: "Wall", tip: "Drag along the floor to draw a wall" },
      { tool: "door", icon: "door", name: "Doorway", tip: "Click a wall where the doorway should go" },
      { tool: "window", icon: "window", name: "Window", tip: "Click a wall where the window should go" },
      { tool: "stairs", icon: "stairs", name: "Stairs", tip: "Drag from the bottom step to the top step" },
      { tool: "ramp", icon: "ramp", name: "Ramp", tip: "Drag from the low end to the high end" },
      { tool: "terrain", icon: "terrain", name: "Terrain", tip: "Hills, valleys and paths" },
    ],
  },
  {
    title: "Fill",
    tools: [
      { tool: "paint", icon: "paint", name: "Texture", tip: "Pick a texture below, then click walls and floors" },
      { tool: "entity", icon: "prop", name: "Prop", tip: "Pick a prop below, then click where it should go" },
      { tool: "entity", mine: true, icon: "model", name: "My model", tip: "Something you made in Blender" },
      { tool: "light", icon: "light", name: "Light", tip: "Click the floor. The light hangs above it" },
      { tool: "player", icon: "player", name: "Player start", tip: "Click the floor where players should appear" },
      { tool: "link", icon: "nodes", name: "Make it work", tip: "Click a button or a door, or drag from one thing to another" },
    ],
  },
];
export const easyTool = (tool: ToolName) => EASY.flatMap((g) => g.tools).find((t) => t.tool === tool);

interface RailProps {
  tool: ToolName;
  disabled: boolean;
  /** The one for making things work is there, unless you switched all of it off. */
  links: boolean;
  /** The one the guide is pointing at. */
  pulse: string;
  /** The prop tool has one of your own models. */
  mine: boolean;
  onPick: (tool: ToolName, mine: boolean) => void;
  /** Ready-made scripts, as tools. */
  scripts: Script[];
  script: string;
  onScript: (s: Script) => void;
}

export function Rail({ tool, disabled, links, pulse, mine, onPick, scripts, script, onScript }: RailProps) {
  return (
    <section className="panel" aria-label="Tools">
      <div className="lab" onMouseDown={(e) => e.preventDefault()}>
        {EASY.map((g) => (
          <div key={g.title ?? ""} role="group" aria-label={g.title ?? "Change"}>
            {g.title && <h3>{g.title}</h3>}
            {g.tools.filter((t) => links || t.tool !== "link").map((t) => (
              <button key={t.name} disabled={disabled} aria-pressed={!disabled && t.tool === tool && (tool !== "entity" || !!t.mine === mine)} className={pulse === t.tool && !t.mine ? "pulse" : ""} title={t.tip} onClick={() => onPick(t.tool, !!t.mine)}>
                <Icon name={t.icon} size={18} /> {t.name}
              </button>
            ))}
          </div>
        ))}
        {scripts.length > 0 && (
          <div role="group" aria-label="More">
            <h3>More</h3>
            {scripts.map((s) => (
              <button key={s.id} disabled={disabled} aria-pressed={!disabled && tool === "script" && s.id === script} title={s.tool!.about} onClick={() => onScript(s)}>
                <Icon name={iconOr(s.tool!.icon, "script")} size={18} /> {s.tool!.name.replace(" along a line", "")}
              </button>
            ))}
          </div>
        )}
      </div>
    </section>
  );
}

export function Guide({ steps, onShow, onHide }: { steps: Step[]; onShow: (step: Step) => void; onHide: () => void }) {
  const now = steps.find((s) => !s.done);
  return (
    <section className="panel" style={{ flex: "none" }} aria-label="Guide">
      <div className="bar title">
        <Icon name="help" /> {now ? "Your first map" : "Your first map works"}
        <span className="space" />
        <button className="quiet" onClick={onHide}>
          Hide
        </button>
      </div>
      <ol className="guide">
        {steps.map((s, i) => (
          <li key={s.id} className={s.done ? "done" : s === now ? "now" : ""} aria-current={s === now ? "step" : undefined}>
            <i>{s.done ? <Icon name="ok" size={13} /> : i + 1}</i>
            <div>
              {s.title}
              {s === now && (
                <>
                  <p>{s.help}</p>
                  <button onClick={() => onShow(s)}>Show me</button>
                </>
              )}
            </div>
          </li>
        ))}
      </ol>
      {!now && <p className="empty">Keep building. Advanced, at the top, has every tool there is.</p>}
    </section>
  );
}

interface EasyProps {
  map: MapData;
  selection: Selection;
  classes: EntityClass[];
  material: string;
  onCommand: (command: Command) => void;
  onTexture: () => void;
  tool: ToolName;
  /** The texture whose parts you last looked at. */
  fitted: string;
  onPart: () => void;
  /** Lets the selected props fall. */
  onFall: () => void;
  /** Lets it set off something else, or be set off. */
  onWork?: () => void;
  onHide: () => void;
  onHideRest: () => void;
}

const NO_FACES: FaceId[] = [];
const NAMES: [RegExp, string, IconName][] = [
  [/^light/, "Light", "light"],
  [/^info_player/, "Player start", "player"],
  [/^prop_/, "Prop", "prop"],
  [/^func_detail$/, "Block", "box"],
];

export function EasyPanel(p: EasyProps) {
  const { map, selection, onCommand, onTexture, tool, fitted, material, onPart, onFall, onWork, onHide, onHideRest } = p;
  const [all, setAll] = useState(false);
  const { keys } = selection;
  const chosen = new Set(keys);
  const items = map.items.filter((i) => chosen.has(i.key));
  const [first] = items;
  const [, name, icon] = (first && NAMES.find(([fits]) => first.kind === "entity" && fits.test(first.label))) ?? [null, first?.kind === "brush" ? "Block" : (first?.label ?? ""), "box" as const];
  const places = new Set(items.map((i) => map.items.indexOf(i)));
  const parts = map.items.filter((i, at) => i.kind === "brush" && (places.has(at) || (i.parent !== null && places.has(i.parent))));
  const materials = [...new Set(parts.flatMap((i) => i.materials))].map((m) => map.materials[m]);
  const set = (...values: [string, string][]) => onCommand({ do: "setValues", keys: [first.key], values });
  let body: ReactNode = null;
  if (tool === "paint" || tool === "part") {
    const name = tool === "part" && fitted ? fitted : material;
    return (
      <section className="panel grow" aria-label="Texture">
        <div className="bar title">
          <Icon name="paint" /> Texture
        </div>
        <div className="easy">
          {tool === "part" && !fitted ? <p className="muted">Point at a side in the map to see the parts of its texture.</p> : <span className="path">{fileName(name)}</span>}
          {tool === "part" ? (
            fitted && <PartsPanel material={name} map={map} faces={NO_FACES} onCommand={onCommand} />
          ) : (
            <>
              <Picture kind="material" name={name} />
              <button className="primary" onClick={onPart}>
                <Icon name="fit" /> Fit a part
              </button>
              <p className="muted">Many textures show a whole wall with windows. This puts just one window or door on a side.</p>
            </>
          )}
        </div>
      </section>
    );
  }
  if (all) body = <Properties {...p} textureLock />;
  else if (first) {
    const one = items.length === 1 && first.kind === "entity";
    body = (
      <div className="easy" key={first.key}>
        {/* Easy mode leaves settings out, but never a problem. */}
        {parts.some((i) => i.broken) && <p className="warn">This block is not a closed shape, so it may go missing in the game.</p>}
        {one && first.label.startsWith("light") && <LightSettings item={first} set={set} />}
        {one && first.label.startsWith("prop_") && <PropSettings item={first} set={set} />}
        {one && first.origin && !first.label.startsWith("light") && <Facing item={first} set={set} />}
        {parts.length > 0 && <Three name="Size" values={[0, 1, 2].map((i) => Math.max(...items.map((x) => x.high[i])) - Math.min(...items.map((x) => x.low[i])))} onChange={(axis, to) => resize(items, axis, to, onCommand)} />}
        {materials.length > 0 && (
          <div className="look">
            <Picture kind="material" name={materials[0]} />
            <span className="path">{materials.length > 1 ? `${materials.length} textures` : fileName(materials[0])}</span>
            <button onClick={onTexture}>Change</button>
          </div>
        )}
        <div className="buttons">
          {items.some((i) => i.label.startsWith("prop_") && i.model) && (
            <button className="primary" onClick={onFall} title="Lets it fall until it lies still, like in the game">
              Drop
            </button>
          )}
          {onWork && items.length === 1 && (
            <button onClick={onWork} title="Let it open a door, turn on a lamp, and more">
              <Icon name="nodes" /> Make it work
            </button>
          )}
          <button onClick={() => onCommand({ do: "duplicate", keys, by: [64, 0, 0] })}>Copy</button>
          <button onClick={onHide} title="Only out of your sight. It stays in the game">
            Hide
          </button>
          <button onClick={onHideRest} title="Leaves only this in sight. The rest stays in the game">
            Hide the rest
          </button>
          <button onClick={() => onCommand({ do: "delete", keys })}>Delete</button>
        </div>
      </div>
    );
  }
  return (
    <section className="panel grow" aria-label="Settings">
      <div className="bar title">
        <Icon name={icon} /> {!first ? "Settings" : items.length > 1 ? `${items.length} things` : name}
        <span className="space" />
        {first && (
          <button className="quiet" onClick={() => setAll(!all)}>
            {all ? "Fewer settings" : "All settings"}
          </button>
        )}
      </div>
      {body ?? <p className="empty">Click something in the map to change it here.</p>}
    </section>
  );
}

function resize(items: Item[], axis: number, to: number, onCommand: EasyProps["onCommand"]) {
  const low = Math.min(...items.map((i) => i.low[axis]));
  const by = to / (Math.max(...items.map((i) => i.high[axis])) - low);
  if (!(by > 0) || !Number.isFinite(by)) return;
  const m = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
  m[axis * 5] = by;
  m[axis * 4 + 3] = low * (1 - by);
  onCommand({ do: "transform", keys: items.map((i) => i.key), matrix: m, textureLock: true });
}

type SetValues = (...values: [string, string][]) => void;
const value = (item: Item, key: string) => item.values.find(([k]) => k.toLowerCase() === key)?.[1];

/** Changes the map when you let go, so one drag is one step to undo. */
function Slider({ name, now, low, high, step = 1, text, onDone }: { name: string; now: number; low: number; high: number; step?: number; text: (n: number) => string; onDone: (n: number) => void }) {
  const [at, setAt] = useState(now);
  useEffect(() => setAt(now), [now]);
  const done = () => at !== now && onDone(at);
  return (
    <label>
      <span>
        {name} <b>{text(at)}</b>
      </span>
      <input type="range" min={low} max={high} step={step} value={Math.min(high, Math.max(low, at))} onChange={(e) => setAt(Number(e.target.value))} onPointerUp={done} onKeyUp={done} onBlur={done} />
    </label>
  );
}

const SWATCHES: [string, string][] = [
  ["255 255 255", "White"],
  ["255 217 160", "Warm"],
  ["255 179 92", "Orange"],
  ["168 208 255", "Cool"],
  ["255 110 96", "Red"],
  ["130 224 120", "Green"],
];
const FLICKER = "10";

function LightSettings({ item, set }: { item: Item; set: SetValues }) {
  const parts = (value(item, "_light") ?? LAMP[0][1]).split(/\s+/).map(Number);
  const [r = 255, g = 255, b = 255, bright = 200] = parts.map((n) => (Number.isFinite(n) ? n : 255));
  const color = `${r} ${g} ${b}`;
  const hex = `#${[r, g, b].map((n) => Math.min(255, Math.max(0, Math.round(n))).toString(16).padStart(2, "0")).join("")}`;
  const far = Number(value(item, "_zero_percent_distance") ?? 0);
  const [picked, setPicked] = useState(hex);
  useEffect(() => setPicked(hex), [hex]);
  return (
    <>
      <Slider name="Brightness" now={bright} low={20} high={1000} step={10} text={String} onDone={(n) => set(["_light", `${color} ${n}`])} />
      <div className="named">
        <span>Colour</span>
        <div className="swatches">
          {SWATCHES.map(([c, name]) => (
            <button key={c} aria-label={name} title={name} aria-pressed={c === color} style={{ background: `rgb(${c})` }} onClick={() => set(["_light", `${c} ${bright}`])} />
          ))}
          <input
            type="color"
            aria-label="Another colour"
            title="Another colour"
            value={picked}
            onChange={(e) => setPicked(e.target.value)}
            onBlur={() => picked !== hex && set(["_light", `${[1, 3, 5].map((i) => parseInt(picked.slice(i, i + 2), 16)).join(" ")} ${bright}`])}
          />
        </div>
      </div>
      <Slider
        name="Reaches"
        now={far}
        low={128}
        high={2048}
        step={32}
        text={(n) => (n ? `${n} units` : "as far as it is bright")}
        onDone={(n) => set(["_fifty_percent_distance", String(Math.round(n / 4))], ["_zero_percent_distance", String(n)])}
      />
      <label className="check">
        <input type="checkbox" checked={value(item, "style") === FLICKER} onChange={(e) => set(["style", e.target.checked ? FLICKER : "0"])} /> Flickers
      </label>
    </>
  );
}

function PropSettings({ item, set }: { item: Item; set: SetValues }) {
  const [stuck, setStuck] = useState(false);
  useEffect(() => {
    let here = true;
    loadModel(item.model, 0).then((m) => here && setStuck(!!m && !m.moves), () => {});
    return () => void (here = false);
  }, [item.model]);
  const pushed = item.label.startsWith("prop_physics");
  return (
    <>
      <p className="path">{fileName(item.model)}</p>
      {stuck ? (
        <p className="muted">This prop is made to stay where it is.</p>
      ) : (
        <label className="check">
          <input type="checkbox" checked={pushed} onChange={(e) => set(["classname", e.target.checked ? "prop_physics" : "prop_dynamic_override"], ["solid", "6"])} /> Can be pushed around
        </label>
      )}
    </>
  );
}

function Facing({ item, set }: { item: Item; set: SetValues }) {
  const [pitch, yaw, roll] = item.angles;
  const now = ((Math.round(yaw) % 360) + 360) % 360;
  return <Slider name="Facing" now={now} low={0} high={345} step={15} text={(n) => `${n}°`} onDone={(n) => set(["angles", `${pitch} ${n} ${roll}`])} />;
}
