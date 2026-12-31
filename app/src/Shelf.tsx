import { useEffect, useMemo, useRef, useState } from "react";
import { Icon, iconOr } from "./Icon";
import { listAssets, type EntityClass } from "./map";
import type { Script } from "./scripts";
import { forgetMissing, picture, type PictureKind } from "./pictures";

const TILE = [104, 98] as const;
export type Tab = "Materials" | "Props" | "Entities" | "Scripts";

/** Materials that are not made for walls. They only show up when you search. */
const ODD = /^(models|vgui|engine|effects|particle|particles|sprites|hud|console|debug|editor|decals|overlays|shadertest|voice|hlmv|pp|gui|icon16|flags16|backpack|logo|overviews|skybox)\//;

interface Props {
  /** Goes up when the game has more to offer, such as Workshop addons. */
  version: number;
  classes: EntityClass[];
  used: string[];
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
  onScriptFolder: () => void;
  /** What is being picked for a script, if anything. */
  picking: string;
  onStopPicking: () => void;
}

export function Shelf(p: Props) {
  const [open, setTab] = useState<Tab>("Materials");
  const tab = p.only ?? open;
  const [search, setSearch] = useState("");
  const [materials, setMaterials] = useState<string[]>([]);
  const [models, setModels] = useState<string[]>([]);

  useEffect(() => {
    let here = true;
    void forgetMissing();
    listAssets(false).then((l) => here && setMaterials(l), () => {});
    listAssets(true).then((l) => here && setModels(l), () => {});
    return () => void (here = false);
  }, [p.version]);

  // What you searched for before has nothing to do with this.
  useEffect(() => setSearch(""), [p.picking]);

  const shown = useMemo(() => {
    const words = search.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = (n: string) => words.every((w) => n.includes(w));
    if (tab === "Entities") return p.classes.filter((c) => fits(c.name)).map((c) => c.name);
    if (tab === "Scripts") return p.scripts.filter((s) => fits((s.tool?.name ?? s.id).toLowerCase())).map((s) => s.id);
    if (tab === "Props") return models.filter(fits);
    if (words.length) return materials.filter(fits);
    // What the map already uses comes first.
    const used = new Set(p.used);
    const rest = materials.filter((n) => !used.has(n) && !ODD.test(n));
    // Loose materials outside any folder are mostly leftovers from addons.
    return [...p.used.filter((n) => !ODD.test(n)), ...rest.filter((n) => n.includes("/")), ...rest.filter((n) => !n.includes("/"))];
  }, [tab, search, materials, models, p.classes, p.used, p.scripts]);

  return (
    <>
      <div className="bar">
        <Icon name="palette" />
        <strong>{p.picking ? `Pick for ${p.picking}` : p.only === "Materials" ? "Textures" : (p.only ?? "Assets")}</strong>
        <div className="tabs" role="group" aria-label="Kind of asset" hidden={!!p.only}>
          {(["Materials", "Props", "Entities", "Scripts"] as const).map((t) => (
            <button key={t} aria-pressed={t === tab} onClick={() => setTab(t)}>
              {t}
            </button>
          ))}
        </div>
        {p.picking && <button onClick={p.onStopPicking}>Stop picking</button>}
        <span className="muted">{shown.length.toLocaleString()}</span>
        {tab === "Scripts" && <button onClick={p.onScriptFolder}>Open scripts folder</button>}
        <input className="shelf-search" type="search" placeholder={`Search ${tab.toLowerCase()}`} aria-label={`Search ${tab.toLowerCase()}`} value={search} onChange={(e) => setSearch(e.target.value)} />
      </div>
      {tab === "Scripts" ? (
        <div className="cards">
          {shown.map((id) => {
            const s = p.scripts.find((s) => s.id === id)!;
            return (
              <button key={id} className="card" aria-pressed={id === p.script} title={s.problem ? `This script has a mistake. ${s.problem.text}` : s.tool?.about} onClick={() => p.onScript(s)}>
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
      ) : tab === "Props" ? (
        <Tiles key={`p ${search}`} kind="prop" names={shown} chosen={p.prop.replace(/^models\//, "").replace(/\.mdl$/, "")} onPick={(n) => p.onProp(`models/${n}.mdl`)} />
      ) : (
        <Tiles key={`m ${search}`} kind="material" names={shown} chosen={p.material} onPick={p.onMaterial} hint={p.only ? undefined : "Double-click to put it on what is selected"} />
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
  onPick: (name: string, apply: boolean) => void;
}

/** A wall of tiles. Only the ones on screen exist. */
function Tiles({ names, chosen, kind, hint, label, title, onPick }: TilesProps) {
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
        return (
          <button
            key={n}
            className={kind ? `tile ${kind}` : "row"}
            style={kind ? style : { ...style, right: "auto", width: wide - 6 }}
            aria-pressed={n === chosen}
            title={[title?.(n) ?? n, hint].filter(Boolean).join("\n")}
            onClick={(e) => e.detail < 2 && onPick(n, false)}
            onDoubleClick={() => onPick(n, true)}
          >
            {kind && <Picture kind={kind} name={kind === "prop" ? `models/${n}.mdl` : n} />}
            <span>{text}</span>
          </button>
        );
      })}
      {names.length === 0 && <p className="empty">Nothing here yet.</p>}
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
