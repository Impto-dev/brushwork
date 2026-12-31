// Which game things come from: the list to pick from, the tree with folders, and what players need.
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { Icon } from "./Icon";
import { mapNeeds, type Listed, type MapData, type Need } from "./map";

const COLORS: Record<string, string> = {
  gmod: "#8a8a8a",
  workshop: "#8a5fd0",
  own: "#4aa06a",
  maps: "#b0894a",
  server: "#4a8a98",
  "game left4dead": "#c8483c",
  "game left4dead2": "#d9772b",
  "game portal": "#3c7fc8",
  "game portal2": "#35a0b8",
  "game dod": "#8a7a3c",
  "game tf": "#a8553a",
};

export const colorOf = (id: string) => COLORS[id] ?? "#7a6a8a";

/** What part of the list is shown. An empty source is everything, "used" is what the map has. */
export interface Part {
  source: string;
  folder: string;
}

export const ALL: Part = { source: "", folder: "" };

/** The first folder, or nothing for things outside any folder. */
export const folderOf = (name: string) => (name.includes("/") ? name.slice(0, name.indexOf("/")) : "");

export const inPart = (list: Listed, part: Part) => (name: string) => {
  if (!part.source || part.source === "used") return true;
  return list.from.get(name)?.id === part.source && (!part.folder || folderOf(name) === part.folder.slice(1));
};

interface Folders {
  id: string;
  name: string;
  count: number;
  folders: [string, number][];
}

/** How much there is of everything. Folders get a dot in front, so "no folder" has a name too. */
export function count(list: Listed, names: string[]): Folders[] {
  const all = new Map(list.sources.map((s) => [s.id, { count: 0, folders: new Map<string, number>() }]));
  for (const name of names) {
    const at = all.get(list.from.get(name)?.id ?? "");
    if (!at) continue;
    at.count++;
    const folder = `.${folderOf(name)}`;
    at.folders.set(folder, (at.folders.get(folder) ?? 0) + 1);
  }
  const order = (id: string) => (id === "gmod" ? 0 : id.startsWith("game ") ? 1 : 2);
  return list.sources
    .map((s) => ({ id: s.id, name: s.name, count: all.get(s.id)!.count, folders: [...all.get(s.id)!.folders].sort(([a], [b]) => a.localeCompare(b)) }))
    .filter((s) => s.count)
    .sort((a, b) => order(a.id) - order(b.id) || a.name.localeCompare(b.name));
}

interface PickProps {
  sources: Folders[];
  total: number;
  part: Part;
  onPart: (p: Part) => void;
  idle: string[];
  broken: number;
  showBroken: boolean;
  onShowBroken: (on: boolean) => void;
}

/** What to do about a game that is installed but not ticked. */
function Idle({ idle }: { idle: string[] }) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  if (!idle.length) return null;
  const names = idle.length > 1 ? `${idle.slice(0, -1).join(", ")} and ${idle.at(-1)}` : idle[0];
  return (
    <div className="idle">
      <button className="quiet" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="warn" size={14} />
        <span>
          {names} <small>Installed, but not ticked in Garry's Mod</small>
        </span>
      </button>
      {open && (
        <div className="how">
          <p>In Garry's Mod, press the controller icon at the bottom right of the main menu and tick {idle.length > 1 ? "them" : "it"}. Close Garry's Mod, then press Look again.</p>
          <button className="primary" disabled={busy} onClick={() => (setBusy(true), void invoke("look_again").finally(() => setBusy(false)))}>
            Look again
          </button>
        </div>
      )}
    </div>
  );
}

function Broken({ broken, showBroken, onShowBroken }: Pick<PickProps, "broken" | "showBroken" | "onShowBroken">) {
  if (!broken) return null;
  return (
    <label className="check" title="Their texture is missing in the game itself, so they show purple or not at all">
      <input type="checkbox" checked={showBroken} onChange={(e) => onShowBroken(e.target.checked)} /> Show {broken.toLocaleString()} broken ones
    </label>
  );
}

/** Beginner: one button with a list of games. */
export function PickSource(p: PickProps) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => !box.current?.contains(e.target as Node) && setOpen(false);
    const key = (e: KeyboardEvent) => {
      if (e.code !== "Escape") return;
      e.stopPropagation();
      setOpen(false);
      box.current?.querySelector("button")?.focus();
    };
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("pointerdown", away, true);
      window.removeEventListener("keydown", key, true);
    };
  }, [open]);
  const now = p.sources.find((s) => s.id === p.part.source);
  const row = (id: string, name: string, n: number) => (
    <button key={id} role="menuitemradio" aria-checked={id === (now?.id ?? "")} onClick={() => (p.onPart({ source: id, folder: "" }), setOpen(false))}>
      {id && <i style={{ background: colorOf(id) }} />}
      <span>{name}</span>
      <b>{n.toLocaleString()}</b>
    </button>
  );
  return (
    <div className="from" ref={box}>
      <button aria-haspopup="menu" aria-expanded={open} aria-pressed={!!now} onClick={() => setOpen(!open)}>
        From: {now?.name ?? "Everything"} <Icon name="down" size={12} />
        {!now && p.idle.length > 0 && <Icon name="warn" size={13} />}
      </button>
      {open && (
        <div className="from-list">
          <div role="menu" aria-label="Where it comes from">
            {row("", "Everything", p.total)}
            {p.sources.map((s) => row(s.id, s.name, s.count))}
          </div>
          <Broken {...p} />
          <Idle idle={p.idle} />
        </div>
      )}
    </div>
  );
}

/** Advanced: every game with its folders. */
export function Tree({ used, ...p }: PickProps & { used: number }) {
  const [open, setOpen] = useState<string[]>([]);
  const at = (source: string, folder = "") => p.part.source === source && p.part.folder === folder;
  const line = (id: string, name: string, n: number) => (
    <button aria-pressed={at(id)} onClick={() => p.onPart({ source: id, folder: "" })}>
      {id && id !== "used" && <i style={{ background: colorOf(id) }} />}
      <span>{name}</span>
      <b>{n.toLocaleString()}</b>
    </button>
  );
  return (
    <div className="tree" role="group" aria-label="Where it comes from">
      <div className="source">{line("", "Everything", p.total)}</div>
      {used > 0 && <div className="source">{line("used", "Used in this map", used)}</div>}
      {p.sources.map((s) => (
        <div key={s.id}>
          <div className="source">
            <button className="quiet arrow" aria-label={`Folders of ${s.name}`} aria-expanded={open.includes(s.id)} onClick={() => setOpen(open.includes(s.id) ? open.filter((o) => o !== s.id) : [...open, s.id])}>
              <Icon name={open.includes(s.id) ? "down" : "right"} size={11} />
            </button>
            {line(s.id, s.name, s.count)}
          </div>
          {open.includes(s.id) &&
            s.folders.map(([f, n]) => (
              <button key={f} className="folder" aria-pressed={at(s.id, f)} title={f.slice(1)} onClick={() => p.onPart({ source: s.id, folder: f })}>
                <span>{f.slice(1) || "Without a folder"}</span>
                <b>{n.toLocaleString()}</b>
              </button>
            ))}
        </div>
      ))}
      <Broken {...p} />
      <Idle idle={p.idle} />
    </div>
  );
}

/** Which other games the map uses. Asked again a moment after the last change. */
export function useNeeds(map: MapData | null, assets: number): Need[] {
  const [needs, setNeeds] = useState<Need[]>([]);
  useEffect(() => {
    if (!map) return setNeeds([]);
    let here = true;
    const timer = setTimeout(() => void mapNeeds().then((n) => here && setNeeds(n), () => {}), 800);
    return () => {
      here = false;
      clearTimeout(timer);
    };
  }, [map, assets]);
  return needs;
}

/** The button in the bottom bar, with the list above it. */
export function Needs({ needs, onShow }: { needs: Need[]; onShow: (keys: number[]) => void }) {
  const [open, setOpen] = useState(false);
  if (!needs.length) return null;
  return (
    <>
      <button className="needs" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="warn" size={13} /> Needs {needs.length === 1 ? needs[0].name : `${needs.length} games`}
      </button>
      {open && (
        <section className="needs-list" aria-label="Players of this map need">
          <h3>Players of this map need</h3>
          {needs.map((n) => (
            <div key={n.id}>
              <i style={{ background: colorOf(n.id.replace(":", " ")) }} />
              <span>
                {n.name}
                <small>{n.what}</small>
              </span>
              <button onClick={() => onShow(n.keys)}>Show</button>
            </div>
          ))}
          <p>Without {needs.length > 1 ? "these games" : "this game"} they see red ERROR signs and purple squares. Brushwork can't pack the files: the Workshop rules forbid it.</p>
          <button onClick={() => setOpen(false)}>Close</button>
        </section>
      )}
    </>
  );
}
