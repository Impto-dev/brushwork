import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useCallback, useEffect, useRef, useState, type PointerEvent } from "react";
import { Icon, type IconName } from "./Icon";
import { fileName, openMap, type GameStatus, type MapData } from "./map";
import { Outliner } from "./Outliner";
import { clampSize, DEFAULT_SIZES, readSizes, type PanelSizes } from "./panels";
import { Properties } from "./Properties";
import type { ViewLayout } from "./viewport/layout";
import type { Viewport } from "./viewport/scene";
import { ViewportPanel } from "./viewport/ViewportPanel";
import type { World } from "./viewport/world";

/** Tools that are planned but not built. They stay greyed out until they work. */
const TOOLS: { icon: IconName; name: string; gap?: boolean }[] = [
  { icon: "measure", name: "Measure", gap: true },
  { icon: "move", name: "Move" },
  { icon: "rotate", name: "Rotate" },
  { icon: "scale", name: "Scale", gap: true },
  { icon: "box", name: "Block" },
  { icon: "extrude", name: "Extrude" },
  { icon: "bevel", name: "Bevel" },
  { icon: "loop", name: "Loop cut" },
  { icon: "cut", name: "Cut", gap: true },
  { icon: "terrain", name: "Terrain" },
  { icon: "entity", name: "Entity" },
];

export function App() {
  const [layout, setLayout] = useState<ViewLayout>(() => (localStorage.getItem("view") === "four" ? "four" : "one"));
  const [sizes, setSizes] = useState(() => readSizes(localStorage.getItem("panels")));
  const [pointer, setPointer] = useState("");
  const [version, setVersion] = useState("");
  const [map, setMap] = useState<MapData | null>(null);
  const [path, setPath] = useState("");
  const [selected, setSelected] = useState<number | null>(null);
  const [tools, setTools] = useState(false);
  const [busy, setBusy] = useState("");
  const [message, setMessage] = useState<{ text: string; bad: boolean } | null>(null);
  const [game, setGame] = useState<GameStatus | null>(null);
  const [loaded, setLoaded] = useState<ReturnType<World["missing"]> | null>(null);
  const view = useRef<Viewport | null>(null);
  const onLoad = useCallback((world: World) => setLoaded(world.missing()), []);

  /** Runs one job at a time and shows what went wrong. */
  const working = useRef(false);
  const run = useCallback(async (text: string, job: () => Promise<void>) => {
    if (working.current) return;
    working.current = true;
    setBusy(text);
    setMessage(null);
    try {
      await job();
    } catch (e) {
      setMessage({ text: String(e), bad: true });
    } finally {
      working.current = false;
      setBusy("");
    }
  }, []);
  const open = useCallback(
    (given?: string) =>
      run("Opening", async () => {
        const picked = given ?? (await invoke<string | null>("ask_open"));
        if (!picked) return;
        const next = await openMap(picked);
        setSelected(null);
        setMap(next);
        setPath(next.path);
      }),
    [run],
  );
  const save = useCallback(
    (as: boolean) =>
      run("Saving", async () => {
        const saved = as ? await invoke<string | null>("save_map_as") : await invoke("save_map").then(() => "");
        if (saved === null) return;
        if (saved) setPath(saved);
        setMessage({ text: "Saved.", bad: false });
      }),
    [run],
  );

  useEffect(() => {
    if (message && !message.bad) {
      const timer = setTimeout(() => setMessage(null), 3000);
      return () => clearTimeout(timer);
    }
  }, [message]);
  useEffect(() => {
    invoke<string | null>("start_file").then((p) => (p ? open(p) : undefined), () => {});
    const drops = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "drop" && e.payload.paths[0]) void open(e.payload.paths[0]);
    });
    return () => void drops.then((stop) => stop());
  }, [open]);
  useEffect(() => {
    const heard = listen<GameStatus>("game", (e) => {
      setGame(e.payload);
      // New places to look: the game was found, or its Workshop addons are ready.
      view.current?.world?.retryMissing();
    });
    invoke<GameStatus>("game_status").then(setGame, () => {});
    return () => void heard.then((stop) => stop());
  }, []);

  useEffect(() => localStorage.setItem("view", layout), [layout]);
  useEffect(() => localStorage.setItem("panels", JSON.stringify(sizes)), [sizes]);
  useEffect(() => {
    invoke<string>("app_version").then(setVersion, () => setVersion("not connected"));
  }, []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.altKey && (e.code === "KeyO" || e.code === "KeyS")) {
        e.preventDefault();
        if (e.repeat) return;
        if (e.code === "KeyO") void open();
        else if (map) void save(e.shiftKey);
        return;
      }
      const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, button, [role=separator]");
      if (e.repeat || e.ctrlKey || e.altKey || typing) return;
      if (e.code === "Escape") setSelected(null);
      if (e.code === "Home") view.current?.frame(null);
      if ((e.code === "KeyF" || e.code === "NumpadDecimal") && selected !== null) view.current?.frame(selected);
      if (e.code !== "Space") return;
      e.preventDefault();
      setLayout((l) => (l === "one" ? "four" : "one"));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [map, selected, open, save]);

  const resize = useCallback(
    (key: keyof PanelSizes, value: number) => setSizes((s) => ({ ...s, [key]: clampSize(key, value) })),
    [],
  );

  return (
    <div className="app" style={{ gridTemplateColumns: `minmax(0, 1fr) 4px ${sizes.right}px` }}>
      <header className="top">
        <Icon name="box" size={18} />
        <strong>GMod Map Editor</strong>
        <div className="group">
          <button onClick={() => void open()} disabled={!!busy} title="Open a map (Ctrl+O)">
            <Icon name="open" size={14} /> Open
          </button>
          <button onClick={() => void save(false)} disabled={!map || !!busy} title="Save (Ctrl+S)">
            <Icon name="save" size={14} /> Save
          </button>
          <button onClick={() => void save(true)} disabled={!map || !!busy} title="Save under a new name (Ctrl+Shift+S)">
            Save as
          </button>
        </div>
        <span className="muted" title={path}>
          {busy ? `${busy}…` : map ? fileName(path) : "No map open"}
        </span>
        <span className="space" />
        <button disabled title="Not built yet">
          <Icon name="play" size={12} /> Play in GMod
        </button>
      </header>

      <main className="left">
        <section className="panel view" aria-label="Map view">
          <div className="bar">
            {/* A mouse click must not leave focus on a button, or Space would press it again. */}
            <div className="group" role="group" aria-label="View layout" onMouseDown={(e) => e.preventDefault()}>
              <button aria-pressed={layout === "one"} onClick={() => setLayout("one")} title="One 3D view (Space)">
                <Icon name="one" /> 3D
              </button>
              <button aria-pressed={layout === "four"} onClick={() => setLayout("four")} title="3D and three flat views (Space)">
                <Icon name="four" /> Four views
              </button>
            </div>
            <span className="space" />
            <button aria-pressed={tools} disabled={!map} onClick={() => setTools(!tools)} title="Show clips, triggers, sky and other surfaces players never see">
              Tool surfaces
            </button>
            <button disabled={!map} onClick={() => view.current?.frame(null)} title="See the whole map (Home)">
              <Icon name="fit" /> Fit map
            </button>
          </div>
          <div className="stage">
            <ViewportPanel layout={layout} map={map} selected={selected} tools={tools} view={view} onPointer={setPointer} onPick={setSelected} onLoad={onLoad} />
            <div className="tools" role="toolbar" aria-label="Tools" aria-orientation="vertical">
              <button aria-pressed="true" aria-label="Select" title="Select: click something in a view">
                <Icon name="select" />
              </button>
              {TOOLS.map((t) => (
                <button key={t.name} disabled className={t.gap ? "gap" : ""} aria-label={t.name} title={`${t.name}: not built yet`}>
                  <Icon name={t.icon} />
                </button>
              ))}
            </div>
            <div className="notes">
              {message && (
                <p className={message.bad ? "note bad" : "note"} role={message.bad ? "alert" : "status"}>
                  {message.text}
                  <button aria-label="Close message" onClick={() => setMessage(null)}>
                    <Icon name="close" size={11} />
                  </button>
                </p>
              )}
              {game && !game.gmod && (
                <p className="note bad" role="alert">
                  Garry's Mod was not found, so textures and props are missing.
                  <button onClick={() => void run("Looking", async () => void (await invoke("choose_gmod")))}>Choose its folder</button>
                </p>
              )}
            </div>
            {!map && !busy && (
              <div className="welcome">
                <button onClick={() => void open()}>
                  <Icon name="open" /> Open a map
                </button>
                <p>or drop a .vmf file here</p>
              </div>
            )}
          </div>
        </section>
        <Splitter name="asset shelf" axis="y" value={sizes.shelf} dir={-1} reset={DEFAULT_SIZES.shelf} onChange={(v) => resize("shelf", v)} />
        <section className="panel" style={{ height: sizes.shelf, flex: "none" }} aria-label="Assets">
          <div className="bar title">
            <Icon name="palette" /> Assets
          </div>
          <p className="empty">Materials and props from your GMod will show here.</p>
        </section>
      </main>

      <Splitter name="side panels" axis="x" value={sizes.right} dir={-1} reset={DEFAULT_SIZES.right} onChange={(v) => resize("right", v)} />

      <aside className="right">
        <section className="panel" style={{ height: sizes.outliner, flex: "0 1 auto" }} aria-label="Outliner">
          <div className="bar title">
            <Icon name="list" /> Outliner
          </div>
          {map ? (
            <Outliner key={map.path} map={map} selected={selected} onSelect={setSelected} onFrame={(i) => view.current?.frame(i)} />
          ) : (
            <p className="empty">Everything in the map will be listed here.</p>
          )}
        </section>
        <Splitter name="outliner" axis="y" value={sizes.outliner} dir={1} reset={DEFAULT_SIZES.outliner} onChange={(v) => resize("outliner", v)} />
        <section className="panel grow" aria-label="Properties">
          <div className="bar title">
            <Icon name="box" /> Properties
          </div>
          {map && selected !== null ? <Properties map={map} item={selected} /> : <p className="empty">Nothing selected.</p>}
        </section>
      </aside>

      <footer className="status">
        <span><b>Click</b> Select</span>
        <span><b>Hold right mouse + WASD</b> Fly</span>
        <span><b>Middle mouse</b> Turn</span>
        <span><b>Shift + middle</b> Slide</span>
        <span><b>Wheel</b> Zoom</span>
        <span><b>Space</b> Switch views</span>
        <span><b>F</b> Go to selected</span>
        <span className="space" />
        <span className="pointer">{pointer}</span>
        {map && <Loading game={game} loaded={loaded} />}
        {map && <Counts map={map} />}
        <span>{version && `Version ${version}`}</span>
      </footer>
    </div>
  );
}

/** A bar you drag to resize a panel. Arrow keys work too, and a double click resets it. */
function Splitter(p: { name: string; axis: "x" | "y"; value: number; dir: 1 | -1; reset: number; onChange: (v: number) => void }) {
  const at = (e: PointerEvent) => (p.axis === "x" ? e.clientX : e.clientY);
  const start = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const bar = e.currentTarget;
    const from = at(e);
    const value = p.value;
    bar.setPointerCapture(e.pointerId);
    bar.onpointermove = (m) => p.onChange(value + ((p.axis === "x" ? m.clientX : m.clientY) - from) * p.dir);
    bar.onlostpointercapture = () => (bar.onpointermove = null);
  };
  return (
    <div
      className={`splitter ${p.axis}`}
      role="separator"
      tabIndex={0}
      aria-label={`Resize ${p.name}`}
      aria-orientation={p.axis === "x" ? "vertical" : "horizontal"}
      aria-valuenow={p.value}
      onPointerDown={start}
      onDoubleClick={() => p.onChange(p.reset)}
      onKeyDown={(e) => {
        const step = { ArrowLeft: -16, ArrowUp: -16, ArrowRight: 16, ArrowDown: 16 }[e.key];
        if (!step) return;
        e.preventDefault();
        p.onChange(p.value + step * p.dir);
      }}
    />
  );
}

/** What is still loading, or what the game does not have. */
function Loading({ game, loaded }: { game: GameStatus | null; loaded: ReturnType<World["missing"]> | null }) {
  if (!loaded || !game?.gmod) return null;
  if (loaded.waiting) return <span>Loading textures: {loaded.waiting} left</span>;
  const missing = [...new Set([...loaded.missing, ...loaded.models])];
  if (!missing.length) return null;
  if (game.workshop_loading) return <span>Reading Workshop addons</span>;
  return (
    <span className="warn" title={missing.join("\n")}>
      {missing.length} missing from your game
    </span>
  );
}

function Counts({ map }: { map: MapData }) {
  const brushes = map.items.filter((i) => i.kind === "brush").length;
  return (
    <span>
      {brushes} brushes, {map.items.length - brushes} entities
    </span>
  );
}
