import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { ALL, colorOf, count, inPart, PickSource, Tree, type Part } from "./Games";
import { Icon, iconOr } from "./Icon";
import { brokenAssets, listAssets, type EntityClass, type Listed } from "./map";
import type { Script } from "./scripts";
import { forgetMissing, picture, type PictureKind } from "./pictures";

const TILE = [104, 98] as const;
export type Tab = "Materials" | "Props" | "Entities" | "Scripts" | "Logic";

/** Materials that are not made for walls. They only show up when you search. */
const ODD = /^(models|vgui|engine|effects|particle|particles|sprites|hud|console|debug|editor|decals|overlays|shadertest|voice|hlmv|pp|gui|icon16|flags16|backpack|logo|overviews|skybox)\//;

interface Props {
  /** Goes up when the game has more to offer, such as Workshop addons. */
  version: number;
  classes: EntityClass[];
  used: string[];
  /** Props in the map. */
  usedProps: string[];
  /** Beginner has one button for where things come from, Advanced a tree. */
  easy: boolean;
  /** Games that are installed, but not ticked in Garry's Mod. */
  idle: string[];
  material: string;
  entity: string;
  prop: string;
  /** Shows just this kind, without tabs. */
  only?: Tab;
  onMaterial: (name: string, apply: boolean) => void;
  onProp: (path: string) => void;
  onEntity: (c: EntityClass) => void;
  scripts: Script[];
  script: string;
  onScript: (s: Script) => void;
  onNewScript: () => void;
  onBringScript: () => void;
  onScriptFolder: () => void;
  /** What is being picked for a script, if anything. */
  picking: string;
  onStopPicking: () => void;
  /** The node board, when you want one. */
  logic?: (head: ReactNode) => ReactNode;
  onTab: (tab: Tab) => void;
  /** You are linking things, so the board comes up. */
  linking: boolean;
}

const NOTHING: Listed = { names: [], from: new Map(), sources: [] };
const NONE: ReadonlySet<string> = new Set();

export function Shelf(p: Props) {
  const [open, setTab] = useState<Tab>("Materials");
  const tab = p.only ?? (open === "Logic" && !p.logic ? "Materials" : open);
  const { linking } = p;
  useEffect(() => {
    if (linking) setTab("Logic");
  }, [linking]);
  const { onTab } = p;
  useEffect(() => onTab(tab), [onTab, tab]);
  const [search, setSearch] = useState("");
  const [materials, setMaterials] = useState(NOTHING);
  const [models, setModels] = useState(NOTHING);
  const [parts, setParts] = useState({ Materials: ALL, Props: ALL });
  const [broken, setBroken] = useState<{ Materials?: ReadonlySet<string>; Props?: ReadonlySet<string> }>({});
  const [showBroken, setShowBroken] = useState(false);

  useEffect(() => {
    let here = true;
    void forgetMissing();
    listAssets(false).then((l) => here && setMaterials(l), () => {});
    listAssets(true).then((l) => here && setModels(l), () => {});
    return () => void (here = false);
  }, [p.version]);

  // Finding the broken ones takes some seconds, so it is only done for what you look at.
  const kind = tab === "Props" || tab === "Materials" ? tab : null;
  useEffect(() => {
    if (!kind) return;
    let here = true;
    brokenAssets(kind === "Props").then((l) => here && setBroken((b) => ({ ...b, [kind]: new Set(l) })), () => {});
    return () => void (here = false);
  }, [kind, p.version]);

  // What you searched for before has nothing to do with this.
  useEffect(() => setSearch(""), [p.picking]);

  const list = kind === "Props" ? models : materials;
  const bad = (kind && broken[kind]) ?? NONE;
  const usual = useMemo(() => (kind === "Props" ? models.names : materials.names.filter((n) => !ODD.test(n))), [kind, materials, models]);
  const whole = useMemo(() => (showBroken ? usual : usual.filter((n) => !bad.has(n))), [usual, bad, showBroken]);
  const sources = useMemo(() => count(list, whole), [list, whole]);
  const mapHas = useMemo(() => (kind === "Props" ? p.usedProps : p.used.filter((n) => !ODD.test(n))), [kind, p.used, p.usedProps]);
  const wanted = kind ? parts[kind] : ALL;
  // A game or folder can go away, and Beginner has no folders and no list of what is used.
  const there = wanted.source === "used" ? !p.easy && mapHas.length > 0 : sources.some((s) => s.id === wanted.source && (!wanted.folder || s.folders.some(([f]) => f === wanted.folder)));
  const part = useMemo(() => (!there ? ALL : p.easy ? { source: wanted.source, folder: "" } : wanted), [there, p.easy, wanted]);

  const shown = useMemo(() => {
    const words = search.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = (n: string) => words.every((w) => n.includes(w));
    if (tab === "Logic") return [];
    if (tab === "Entities") return p.classes.filter((c) => fits(c.name)).map((c) => c.name);
    if (tab === "Scripts") return p.scripts.filter((s) => fits((s.tool?.name ?? s.id).toLowerCase())).map((s) => s.id);
    if (part.source === "used") return mapHas.filter(fits);
    const inside = inPart(list, part);
    if (tab === "Props") return whole.filter((n) => fits(n) && inside(n));
    if (words.length) return list.names.filter((n) => fits(n) && inside(n) && (showBroken || !bad.has(n)));
    if (part.source) return whole.filter(inside);
    // What the map already uses comes first.
    const used = new Set(mapHas);
    const rest = whole.filter((n) => !used.has(n));
    // Loose materials outside any folder are mostly leftovers from addons.
    return [...mapHas, ...rest.filter((n) => n.includes("/")), ...rest.filter((n) => !n.includes("/"))];
  }, [tab, search, list, whole, bad, showBroken, part, mapHas, p.classes, p.scripts]);

  const picks = { sources, total: whole.length, part, onPart: (now: Part) => kind && setParts({ ...parts, [kind]: now }), idle: p.idle, broken: bad.size, showBroken, onShowBroken: setShowBroken };
  const place = part.folder.slice(1) || (part.source === "used" ? "this map" : sources.find((s) => s.id === part.source)?.name);
  const hint = `Search ${kind && place ? `in ${place}` : tab.toLowerCase()}`;
  const mark = (n: string) => {
    const s = list.from.get(n);
    return s?.short ? { text: s.short, color: colorOf(s.id), about: `From ${s.name}. Players need that game too.` } : null;
  };
  const from = `${part.source} ${part.folder}`;

  const head = (
    <>
        <Icon name={tab === "Logic" ? "nodes" : "palette"} />
        <strong>{p.picking ? `Pick for ${p.picking}` : p.only === "Materials" ? "Textures" : (p.only ?? "Assets")}</strong>
        <div className="tabs" role="group" aria-label="Kind of asset" hidden={!!p.only}>
          {(["Materials", "Props", "Entities", "Scripts", ...(p.logic ? (["Logic"] as const) : [])] as const).map((t) => (
            <button key={t} aria-pressed={t === tab} onClick={() => setTab(t)}>
              {t}
            </button>
          ))}
        </div>
    </>
  );
  if (tab === "Logic") return p.logic!(head);
  return (
    <>
      <div className="bar">
        {head}
        {p.easy && kind && <PickSource {...picks} />}
        {p.picking && <button onClick={p.onStopPicking}>Stop picking</button>}
        <span className="muted">{shown.length.toLocaleString()}</span>
        {tab === "Scripts" && (
          <>
            <button onClick={p.onBringScript} title="A script from somebody else. You can also drop the file in the window, or paste its text">
              Bring in a script
            </button>
            <button onClick={p.onScriptFolder}>Open scripts folder</button>
          </>
        )}
        <input className="shelf-search" type="search" placeholder={hint} aria-label={hint} value={search} onChange={(e) => setSearch(e.target.value)} />
      </div>
      {tab === "Scripts" ? (
        <div className="cards">
          {shown.map((id) => {
            const s = p.scripts.find((s) => s.id === id)!;
            return (
              <button key={id} className="card" aria-pressed={id === p.script} title={s.problem ? `This script has a mistake. ${s.problem.text}` : s.tool?.about} onClick={() => p.onScript(s)}>
                {(s.own || s.other) && <em className={s.own ? "" : "other"}>{s.own ? "Yours" : "Not yours"}</em>}
                <Icon name={s.problem ? "warn" : iconOr(s.tool?.icon ?? "", "script")} size={34} />
                <span>{s.tool?.name ?? s.id}</span>
              </button>
            );
          })}
          <button className="card new" onClick={p.onNewScript}>
            <Icon name="plus" size={34} />
            <span>New script</span>
          </button>
        </div>
      ) : tab === "Entities" ? (
        <Tiles key={`e ${search}`} names={shown} chosen={p.entity} label={(n) => n} title={(n) => p.classes.find((c) => c.name === n)?.about ?? n} onPick={(n) => p.onEntity(p.classes.find((c) => c.name === n)!)} />
      ) : (
        <div className="shelf">
          {!p.easy && <Tree {...picks} used={mapHas.length} />}
          {tab === "Props" ? (
            <Tiles key={`p ${search} ${from}`} mark={mark} kind="prop" names={shown} chosen={p.prop.replace(/^models\//, "").replace(/\.mdl$/, "")} onPick={(n) => p.onProp(`models/${n}.mdl`)} />
          ) : (
            <Tiles key={`m ${search} ${from}`} mark={mark} kind="material" names={shown} chosen={p.material} onPick={p.onMaterial} hint={p.only ? undefined : "Double-click to put it on what is selected"} />
          )}
        </div>
      )}
    </>
  );
}

interface TilesProps {
  names: string[];
  chosen: string;
  kind?: PictureKind;
  hint?: string;
  label?: (name: string) => string;
  title?: (name: string) => string;
  /** A few letters in the corner. */
  mark?: (name: string) => { text: string; color: string; about: string } | null;
  onPick: (name: string, apply: boolean) => void;
}

/** A wall of tiles. Only the ones on screen exist. */
function Tiles({ names, chosen, kind, hint, label, title, mark, onPick }: TilesProps) {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState([800, 120]);
  const [top, setTop] = useState(0);
  useEffect(() => {
    const watcher = new ResizeObserver(() => box.current && setSize([box.current.clientWidth, box.current.clientHeight]));
    watcher.observe(box.current!);
    return () => watcher.disconnect();
  }, []);
  const tall = kind ? TILE[1] : 28;
  const wide = kind ? TILE[0] : 210;
  const across = Math.max(1, Math.floor((size[0] - 8) / wide));
  const first = Math.max(0, Math.floor(top / tall) - 1) * across;
  const shown = names.slice(first, first + (Math.ceil(size[1] / tall) + 2) * across);
  return (
    <div className="tiles" ref={box} onScroll={(e) => setTop(e.currentTarget.scrollTop)}>
      <div style={{ height: Math.ceil(names.length / across) * tall + 4 }} />
      {shown.map((n, i) => {
        const at = first + i;
        const style = { left: 8 + (at % across) * wide, top: Math.floor(at / across) * tall };
        const text = label?.(n) ?? n.split("/").pop();
        const m = mark?.(n);
        return (
          <button
            key={n}
            className={kind ? `tile ${kind}` : "row"}
            style={kind ? style : { ...style, right: "auto", width: wide - 6 }}
            aria-pressed={n === chosen}
            title={[title?.(n) ?? n, m?.about, hint].filter(Boolean).join("\n")}
            onClick={(e) => e.detail < 2 && onPick(n, false)}
            onDoubleClick={() => onPick(n, true)}
          >
            {kind && <Picture kind={kind} name={kind === "prop" ? `models/${n}.mdl` : n} />}
            <span>{text}</span>
            {m && <em style={{ background: m.color }}>{m.text}</em>}
          </button>
        );
      })}
      {names.length === 0 && <p className="empty">Nothing here.</p>}
    </div>
  );
}

export function Picture({ kind, name }: { kind: PictureKind; name: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [state, setState] = useState<"wait" | "show" | "none">("wait");
  useEffect(() => {
    let here = true;
    setState("wait");
    void picture(kind, name, () => here).then((image) => {
      const c = canvas.current;
      if (!here || !c) return;
      if (!image) return setState("none");
      [c.width, c.height] = [image.width, image.height];
      c.getContext("2d")!.drawImage(image, 0, 0);
      setState("show");
    });
    return () => void (here = false);
  }, [kind, name]);
  return (
    <span className="pic">
      <canvas ref={canvas} hidden={state !== "show"} />
      {state === "none" && "no picture"}
    </span>
  );
}
