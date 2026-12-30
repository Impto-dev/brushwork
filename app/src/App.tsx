import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState, type PointerEvent } from "react";
import { Icon, type IconName } from "./Icon";
import { clampSize, DEFAULT_SIZES, readSizes, type PanelSizes } from "./panels";
import type { ViewLayout } from "./viewport/layout";
import { ViewportPanel } from "./viewport/ViewportPanel";

/** Tools that are planned but not built. They stay greyed out until they work. */
const TOOLS: { icon: IconName; name: string; gap?: boolean }[] = [
  { icon: "select", name: "Select" },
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

  useEffect(() => localStorage.setItem("view", layout), [layout]);
  useEffect(() => localStorage.setItem("panels", JSON.stringify(sizes)), [sizes]);
  useEffect(() => {
    invoke<string>("app_version").then(setVersion, () => setVersion("not connected"));
  }, []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, button, [role=separator]");
      if (e.code !== "Space" || e.repeat || e.ctrlKey || e.altKey || typing) return;
      e.preventDefault();
      setLayout((l) => (l === "one" ? "four" : "one"));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const resize = useCallback(
    (key: keyof PanelSizes, value: number) => setSizes((s) => ({ ...s, [key]: clampSize(key, value) })),
    [],
  );

  return (
    <div className="app" style={{ gridTemplateColumns: `minmax(0, 1fr) 4px ${sizes.right}px` }}>
      <header className="top">
        <Icon name="box" size={18} />
        <strong>GMod Map Editor</strong>
        <span className="muted">No map open</span>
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
          </div>
          <div className="stage">
            <ViewportPanel layout={layout} onPointer={setPointer} />
            <div className="tools" role="toolbar" aria-label="Tools" aria-orientation="vertical">
              {TOOLS.map((t) => (
                <button key={t.name} disabled className={t.gap ? "gap" : ""} aria-label={t.name} title={`${t.name}: not built yet`}>
                  <Icon name={t.icon} />
                </button>
              ))}
            </div>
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
          <p className="empty">Everything in the map will be listed here.</p>
        </section>
        <Splitter name="outliner" axis="y" value={sizes.outliner} dir={1} reset={DEFAULT_SIZES.outliner} onChange={(v) => resize("outliner", v)} />
        <section className="panel grow" aria-label="Properties">
          <div className="bar title">
            <Icon name="box" /> Properties
          </div>
          <p className="empty">Nothing selected.</p>
        </section>
      </aside>

      <footer className="status">
        <span><b>Middle mouse</b> Turn</span>
        <span><b>Shift + middle</b> Slide</span>
        <span><b>Wheel</b> Zoom</span>
        <span><b>Space</b> Switch views</span>
        <span className="space" />
        <span className="pointer">{pointer}</span>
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
