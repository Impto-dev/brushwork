// The panel of the terrain tool: new land, shaping, painting and paths.
import { useEffect, useRef, useState } from "react";
import type { Command, Form } from "./commands";
import { Icon } from "./Icon";
import { fileName, terrainMaterials, type MapData } from "./map";
import { Check, Range } from "./PropPanels";
import { Picture } from "./Shelf";
import { LAND_SIZES, PATHS, shadesOf, texturesOf, WIDTHS, type LandGroup, type LandPart, type LandSettings, type PathKind, type Shaping } from "./viewport/land";

const PARTS: [LandPart, string][] = [
  ["new", "New land"],
  ["shape", "Shape"],
  ["paint", "Paint"],
  ["path", "Path"],
];
const SHAPES: [Shaping, string, string][] = [
  ["raise", "Raise", "M2 17c8 0 9-13 15-13s7 13 15 13"],
  ["lower", "Lower", "M2 4c8 0 9 13 15 13s7-13 15-13"],
  ["smooth", "Smooth", "M2 13c6-5 9-5 15-1s10 3 15-1"],
  ["flatten", "Flatten", "M2 17l7-8h16l7 8"],
  ["rough", "Rough", "M2 15l4-6 4 5 5-9 5 9 4-6 3 5 5-4"],
];
const FORMS: [Form, string, string][] = [
  ["hills", "Hills", "M2 15c5 0 6-8 11-8s5 5 9 5 5-5 10-5"],
  ["peaks", "Peaks", "M2 17l8-13 5 7 5-9 12 15"],
  ["valley", "Valley", "M2 5c7 0 7 11 15 11s8-11 15-11"],
  ["island", "Island", "M1 16h6c4 0 5-9 10-9s6 9 10 9h6"],
  ["crater", "Crater", "M2 16l7-9 3 6h10l3-6 7 9"],
];
const KINDS: [PathKind, string][] = [
  ["footpath", "Footpath"],
  ["road", "Road"],
  ["riverbed", "Riverbed"],
];

function Kinds<T extends string>({ name, all, now, onPick }: { name: string; all: [T, string, string][]; now: T; onPick: (kind: T) => void }) {
  return (
    <div className="kinds" role="group" aria-label={name}>
      {all.map(([kind, text, line]) => (
        <button key={kind} aria-pressed={kind === now} onClick={() => onPick(kind)}>
          <svg width="34" height="20" viewBox="0 0 34 20" aria-hidden="true">
            <path d={line} />
          </svg>
          {text}
        </button>
      ))}
    </div>
  );
}

const ofThree = (n: number) => (n < 0.35 ? "Low" : n < 0.7 ? "Medium" : "High");

interface Props {
  map: MapData;
  land: LandSettings;
  /** The terrain you are working on. */
  group: LandGroup | null;
  /** Points in the path you are drawing. */
  line: number;
  /** Goes up when the game has more to offer. */
  version: number;
  onChange: (some: Partial<LandSettings>) => void;
  onCommand: (command: Command) => void;
  /** Makes the land or path that is shown. */
  onMake: () => void;
  onDrop: () => void;
}

export function LandPanel(p: Props) {
  const { land, group, onChange } = p;
  const { part } = land;
  const isNew = part === "new";
  return (
    <section className="panel grow" aria-label="Terrain">
      <div className="bar title">
        <Icon name="terrain" /> Terrain
      </div>
      <div className="easy land">
        <div className="group" role="group" aria-label="What to do">
          {PARTS.map(([id, name]) => (
            <button key={id} aria-pressed={part === id} onClick={() => onChange({ part: id })}>
              {name}
            </button>
          ))}
        </div>
        {isNew ? (
          <NewLand {...p} />
        ) : !group ? (
          <>
            <p className="muted">There is no terrain in this map yet.</p>
            <button className="primary" onClick={() => onChange({ part: "new" })}>
              Make new land
            </button>
          </>
        ) : part === "shape" ? (
          <>
            <Kinds name="Brush" all={SHAPES} now={land.how} onPick={(how) => onChange({ how })} />
            <BrushSettings {...p} />
            <Check name="Keep the edges where they are" on={land.edges} onChange={(edges) => onChange({ edges })} />
            <p className="muted">Hold Shift to do the opposite, Ctrl to smooth.</p>
          </>
        ) : part === "paint" ? (
          <PaintLand {...p} group={group} />
        ) : (
          <PathSettings {...p} />
        )}
      </div>
    </section>
  );
}

function BrushSettings({ land, onChange }: Props) {
  return (
    <>
      {/* Even steps for the eye: doubling is always the same distance. */}
      <Range name="Brush size" now={Math.log2(land.size)} low={Math.log2(LAND_SIZES[0])} high={Math.log2(LAND_SIZES[1])} step={0.05} text={String(land.size)} onChange={(n) => onChange({ size: Math.round(2 ** n) })} />
      <Range name="Strength" now={land.strength} low={0.05} high={1} step={0.05} text={ofThree(land.strength)} onChange={(strength) => onChange({ strength })} />
    </>
  );
}

function NewLand({ map, land, version, onChange, onMake }: Props) {
  const { fresh } = land;
  const [first, second] = texturesOf(fresh.material);
  const [problem, setProblem] = useState("");
  const [from, setFrom] = useState("");
  const file = useRef<HTMLInputElement>(null);
  const set = (some: Partial<LandSettings["fresh"]>) => onChange({ fresh: { ...fresh, ...some } });
  const usePicture = async (picked: File | undefined) => {
    if (!picked) return;
    setProblem("");
    try {
      const picture = await shadesOf(picked);
      setFrom(picked.name);
      set({ form: "picture", picture });
    } catch {
      setProblem("That file is not a picture Brushwork can read.");
    }
  };
  const isPicture = fresh.form === "picture";
  return (
    <>
      <Kinds name="Kind of land" all={FORMS} now={fresh.form} onPick={(form) => set({ form, picture: null })} />
      <Range name="Width" now={WIDTHS.indexOf(fresh.width)} low={0} high={WIDTHS.length - 1} text={String(fresh.width)} onChange={(n) => set({ width: WIDTHS[n] })} />
      <Range name="Height" now={fresh.height} low={0} high={2048} step={32} text={fresh.height ? String(fresh.height) : "Flat"} onChange={(height) => set({ height })} />
      <Range name="Roughness" now={fresh.rough} low={0} high={1} step={0.05} text={fresh.rough ? ofThree(fresh.rough) : "None"} onChange={(rough) => set({ rough })} />
      <Textures material={fresh.material} version={version} onPick={(material) => set({ material })} />
      <Check name="Flat along the edges" on={fresh.edges} onChange={(edges) => set({ edges })} />
      <Check name={`${second} where it is steep`} on={fresh.steep} onChange={(steep) => set({ steep })} />
      <Check name="Add sky, sun and a player start" on={fresh.ready} onChange={(ready) => set({ ready })} />
      {fresh.ready && map.items.length > 0 && <p className="muted">The sky goes around the new land only.</p>}
      <div className="two">
        <button disabled={isPicture && !fresh.rough} onClick={() => set({ seed: (fresh.seed + 1) % 1e6 })} title="Another shape with the same settings">
          <Icon name="rotate" size={14} /> Try another
        </button>
        <button aria-pressed={isPicture} onClick={() => file.current?.click()}>
          <Icon name="open" size={14} /> From a picture
        </button>
      </div>
      <input
        ref={file}
        hidden
        type="file"
        accept="image/*"
        aria-label="Picture"
        onChange={(e) => {
          void usePicture(e.target.files?.[0]);
          // Or picking the same file again would do nothing.
          e.target.value = "";
        }}
      />
      <p className={problem ? "warn" : "muted"}>{problem || (isPicture ? `From ${from || "your picture"}.` : `From a picture: light parts become high, dark parts low.`)}</p>
      <button className="primary" onClick={onMake} title={`${first} land, ${fresh.width} wide`}>
        Make it
      </button>
    </>
  );
}

function PaintLand(p: Props & { group: LandGroup }) {
  const { land, group, version, onChange, onCommand } = p;
  const names = texturesOf(group.material);
  const [steep, setSteep] = useState(true);
  const [low, setLow] = useState(false);
  return (
    <>
      <div className="pair" role="group" aria-label="Paint with">
        {names.map((name, i) => (
          <button key={i} aria-pressed={land.second === (i === 1)} onClick={() => onChange({ second: i === 1 })}>
            <Picture kind={i ? "second" : "material"} name={group.material} />
            {name}
          </button>
        ))}
      </div>
      <Textures material={group.material} version={version} onPick={(material) => onCommand({ do: "paint", faces: group.faces, keys: [], material })} />
      <BrushSettings {...p} />
      <div className="all">
        <span className="muted">Paint the whole land at once</span>
        <Check name={`${names[1]} where it is steep`} on={steep} onChange={setSteep} />
        <Check name={`${names[1]} down in the low parts`} on={low} onChange={setLow} />
        <button onClick={() => onCommand({ do: "paintLand", keys: group.keys, steep, low })} title="Replaces what you painted by hand">
          {steep || low ? "Paint it" : `All ${names[0].toLowerCase()}`}
        </button>
      </div>
    </>
  );
}

function PathSettings({ land, group, line, onChange, onMake, onDrop }: Props) {
  const { path } = land;
  const set = (some: Partial<LandSettings["path"]>) => onChange({ path: { ...path, ...some } });
  return (
    <>
      <div className="named">
        <span>What is it</span>
        <div className="group" role="group" aria-label="What is it">
          {KINDS.map(([kind, name]) => (
            <button key={kind} aria-pressed={path.kind === kind} onClick={() => set({ kind, ...PATHS[kind] })}>
              {name}
            </button>
          ))}
        </div>
      </div>
      <Range name="Width" now={path.width} low={32} high={1024} step={16} text={String(path.width)} onChange={(width) => set({ width })} />
      <Range name="Soft sides" now={path.soft} low={0} high={1024} step={16} text={path.soft ? String(path.soft) : "None"} onChange={(soft) => set({ soft })} />
      {path.kind === "riverbed" && <Range name="Depth" now={path.dig} low={8} high={512} step={8} text={String(path.dig)} onChange={(dig) => set({ dig })} />}
      <Check name="Make the ground level along it" on={path.level} onChange={(level) => set({ level })} />
      <Check name={`Paint it with ${texturesOf(group?.material ?? "")[1].toLowerCase()}`} on={path.paint} onChange={(paint) => set({ paint })} />
      <p className="muted">{line > 1 ? "Drag a point to bend the path. Hold Shift and drag to lift it." : "Click along the ground where the path should go."}</p>
      <div className="two">
        <button disabled={!line} onClick={onDrop}>
          Start over
        </button>
        <button className="primary" disabled={line < 2} onClick={onMake}>
          Done
        </button>
      </div>
    </>
  );
}

/** Which two textures the land has. */
function Textures({ material, version, onPick }: { material: string; version: number; onPick: (material: string) => void }) {
  const [open, setOpen] = useState(false);
  const [all, setAll] = useState<string[] | null>(null);
  const [search, setSearch] = useState("");
  useEffect(() => {
    if (!open) return;
    let here = true;
    terrainMaterials().then((l) => here && setAll(l), () => here && setAll([]));
    return () => void (here = false);
  }, [open, version]);
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const shown = all?.filter((n) => words.every((w) => n.includes(w))) ?? [];
  return (
    <div className="textures">
      <button aria-expanded={open} title={material} onClick={() => setOpen(!open)}>
        <Icon name="palette" size={14} /> {open ? "Close" : `Other textures (now ${texturesOf(material).join(" and ").toLowerCase()})`}
      </button>
      {open && (
        <>
          <input type="search" placeholder="Search, such as sand" aria-label="Search terrain textures" value={search} onChange={(e) => setSearch(e.target.value)} />
          <div className="list">
            {shown.map((n) => (
              <button key={n} aria-pressed={n === material} title={n} onClick={() => onPick(n)}>
                <Lazy name={n} />
                <span>{fileName(n)}</span>
              </button>
            ))}
            {all && !shown.length && <p className="muted">{all.length ? "Nothing with that name." : "Your game has none."}</p>}
          </div>
        </>
      )}
    </div>
  );
}

/** Both textures side by side, once they scroll into view. */
function Lazy({ name }: { name: string }) {
  const box = useRef<HTMLSpanElement>(null);
  const [near, setNear] = useState(false);
  useEffect(() => {
    const watcher = new IntersectionObserver(([e]) => e.isIntersecting && (setNear(true), watcher.disconnect()));
    watcher.observe(box.current!);
    return () => watcher.disconnect();
  }, []);
  return (
    <span className="both" ref={box}>
      {near && (
        <>
          <Picture kind="material" name={name} />
          <Picture kind="second" name={name} />
        </>
      )}
    </span>
  );
}
