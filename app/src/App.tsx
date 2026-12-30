import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import { BuildCard, readQuality, useBuild, type Problem, type Quality } from "./Build";
import { Ask, type Question } from "./Ask";
import { editMap, newMap, openMap, restoreWork, undoMap, type Command, type Opened } from "./commands";
import { Icon, type IconName } from "./Icon";
import { fileName, loadModel, type About, type EntityClass, type GameStatus, type MapData } from "./map";
import { Outliner } from "./Outliner";
import { clampSize, DEFAULT_SIZES, readSizes, type PanelSizes } from "./panels";
import { Properties } from "./Properties";
import { Shelf } from "./Shelf";
import type { ViewLayout } from "./viewport/layout";
import type { Viewport } from "./viewport/scene";
import { NOTHING, type Selection, type ToolName, type ToolSettings } from "./viewport/tools";
import { ViewportPanel } from "./viewport/ViewportPanel";
import type { World } from "./viewport/world";

/** Tools without a `tool` are planned but not built. They stay greyed out until they work. */
const TOOLS: { icon: IconName; name: string; tool?: ToolName; key?: string; gap?: boolean }[] = [
  { icon: "select", name: "Select", tool: "select" },
  { icon: "measure", name: "Measure", gap: true },
  { icon: "move", name: "Move", tool: "move", key: "G" },
  { icon: "rotate", name: "Rotate", tool: "rotate", key: "R" },
  { icon: "scale", name: "Resize", tool: "scale", key: "S", gap: true },
  { icon: "box", name: "Block", tool: "block", key: "B" },
  { icon: "extrude", name: "Pull face", tool: "extrude", key: "E" },
  { icon: "bevel", name: "Bevel" },
  { icon: "loop", name: "Loop cut" },
  { icon: "cut", name: "Cut", tool: "cut", key: "K", gap: true },
  { icon: "terrain", name: "Terrain" },
  { icon: "entity", name: "Entity", tool: "entity" },
];

const TIPS: Record<ToolName, string> = {
  select: "Click to select, Shift adds. In a flat view, drag to move or to draw a frame.",
  move: "Drag an arrow. Hold Shift to move a copy.",
  rotate: "Drag a ring.",
  scale: "Drag a square. The other side stays put.",
  block: "Drag a shape on the ground or a wall, then pull it out or push it in and click.",
  extrude: "Drag a face. Hold Shift for a new block.",
  cut: "Drag a line across a block to cut it in two.",
  entity: "Click where it should go.",
};

const GRIDS = [1, 2, 4, 8, 16, 32, 64, 128, 256];
const NEW_BLOCK = "dev/dev_measuregeneric01b";

export function App() {
  const [layout, setLayout] = useState<ViewLayout>(() => (localStorage.getItem("view") === "four" ? "four" : "one"));
  const [sizes, setSizes] = useState(() => readSizes(localStorage.getItem("panels")));
  const [pointer, setPointer] = useState("");
  const [version, setVersion] = useState("");
  const [shown, setShown] = useState<{ map: MapData; fresh: boolean } | null>(null);
  const [about, setAbout] = useState<About | null>(null);
  const [selection, setSelection] = useState<Selection>(NOTHING);
  const [settings, setSettings] = useState<ToolSettings>({
    tool: "select",
    grid: 16,
    snap: true,
    faces: false,
    textureLock: true,
    material: NEW_BLOCK,
    entity: { class: "info_player_start", values: [["angles", "0 0 0"]] },
  });
  const [toolSurfaces, setToolSurfaces] = useState(false);
  const [floor, setFloor] = useState(true);
  const [busy, setBusy] = useState("");
  const [message, setMessage] = useState<{ text: string; bad: boolean } | null>(null);
  const [question, setQuestion] = useState<Question | null>(null);
  const [game, setGame] = useState<GameStatus | null>(null);
  const [assets, setAssets] = useState(0);
  const [classes, setClasses] = useState<EntityClass[]>([]);
  const [missing, setMissing] = useState<ReturnType<World["missing"]> | null>(null);
  const [left, setLeft] = useState<{ folder: string; path: string | null; time: number }[]>([]);
  const [quality, setQuality] = useState<Quality>(readQuality);
  const view = useRef<Viewport | null>(null);
  const map = shown?.map ?? null;
  const building = useBuild(setQuestion);
  const startBuild = building.start;
  const change = useCallback((some: Partial<ToolSettings>) => setSettings((s) => ({ ...s, ...some })), []);

  // Jobs run one after the other, so two quick edits can never overtake each other.
  const line = useRef(Promise.resolve());
  const run = useCallback((text: string, job: () => Promise<void>): Promise<boolean> => {
    const mine = line.current.then(async () => {
      setBusy(text);
      try {
        await job();
        return true;
      } catch (e) {
        setMessage({ text: String(e), bad: true });
        return false;
      } finally {
        setBusy("");
      }
    });
    line.current = mine.then(() => {});
    return mine;
  }, []);

  const show = useCallback(({ map, about }: Opened, fresh: boolean) => {
    setShown({ map, fresh });
    setAbout(about);
    setSelection((old) => {
      if (fresh) return NOTHING;
      const here = new Map(map.items.map((i) => [i.key, i.sides]));
      if (about.select) return { keys: about.select.filter((k) => here.has(k)), faces: [] };
      return { keys: old.keys.filter((k) => here.has(k)), faces: old.faces.filter((f) => f.side < (here.get(f.key) ?? 0)) };
    });
    if (fresh) setMessage(null);
  }, []);

  const command = useCallback(
    (c: Command, fallback: Command | null = null) =>
      void run("", async () => {
        try {
          show(await editMap(c), false);
        } catch (e) {
          // The last thing you saw did work, so do that.
          if (fallback && JSON.stringify(fallback) !== JSON.stringify(c)) return show(await editMap(fallback), false);
          view.current?.dropPreview();
          throw e;
        }
        setMessage((m) => (m?.bad ? null : m));
      }),
    [run, show],
  );
  const undo = useCallback((redo: boolean) => void run("", async () => show(await undoMap(redo), false)), [run, show]);

  const save = useCallback(
    (as: boolean) =>
      run("Saving", async () => {
        const noName = !aboutNow.current?.path;
        let path = aboutNow.current?.path ?? null;
        if (as || noName) {
          path = await invoke<string | null>("save_map_as");
          if (!path) throw "The map was not saved.";
        } else await invoke("save_map");
        setAbout((a) => a && { ...a, path, changed: false });
        setMessage({ text: "Saved.", bad: false });
      }),
    [run],
  );
  const aboutNow = useRef(about);
  aboutNow.current = about;

  /** Asks about unsaved work before something that would drop it. */
  const leave = useCallback(
    (then: () => void) => {
      const a = aboutNow.current;
      if (!a?.changed) return then();
      setQuestion({
        title: `Save ${a.path ? fileName(a.path) : "the new map"} first?`,
        text: "It has changes that are not saved.",
        choices: [
          { label: "Cancel" },
          { label: "Don't save", run: then },
          { label: "Save", main: true, run: () => void save(false).then((ok) => ok && then()) },
        ],
      });
    },
    [save],
  );

  const load = useCallback(
    (job: () => Promise<Opened>, grid: boolean) =>
      run("Opening", async () => {
        const opened = await job();
        show(opened, true);
        setFloor(grid || !opened.map.items.length);
        change({ tool: "select", faces: false });
      }),
    [run, show, change],
  );
  const open = useCallback(
    (given?: string) =>
      leave(() => {
        void (async () => {
          const path = given ?? (await invoke<string | null>("ask_open"));
          if (path) void load(() => openMap(path), false);
        })();
      }),
    [leave, load],
  );
  const create = useCallback(() => leave(() => void load(newMap, true).then(() => change({ tool: "block" }))), [leave, load, change]);

  useEffect(() => localStorage.setItem("view", layout), [layout]);
  useEffect(() => localStorage.setItem("quality", quality), [quality]);
  useEffect(() => localStorage.setItem("panels", JSON.stringify(sizes)), [sizes]);
  useEffect(() => {
    if (message && !message.bad) {
      const timer = setTimeout(() => setMessage(null), 3000);
      return () => clearTimeout(timer);
    }
  }, [message]);
  useEffect(() => {
    invoke<string>("app_version").then(setVersion, () => setVersion("not connected"));
    invoke<typeof left>("found_work").then(setLeft, () => {});
    invoke<string | null>("start_file").then((p) => (p ? open(p) : undefined), () => {});
    const drops = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "drop" && e.payload.paths[0]) open(e.payload.paths[0]);
    });
    const closing = listen("close-asked", () => leave(() => void invoke("quit")));
    return () => {
      void drops.then((stop) => stop());
      void closing.then((stop) => stop());
    };
  }, [open, leave]);
  useEffect(() => {
    const heard = (g: GameStatus) => {
      setGame(g);
      setAssets((n) => n + 1);
      invoke<EntityClass[]>("entity_classes").then(setClasses, () => {});
    };
    const later = listen<GameStatus>("game", (e) => {
      heard(e.payload);
      // New places to look: the game was found, or its Workshop addons are ready.
      view.current?.assets.retryMissing();
    });
    invoke<GameStatus>("game_status").then(heard, () => {});
    return () => void later.then((stop) => stop());
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector("dialog[open]")) return;
      const on = e.target instanceof HTMLElement ? e.target : null;
      const letters = on?.closest("input, textarea, select");
      const { code } = e;
      const used = (what: void | boolean) => {
        if (what === false) return;
        e.preventDefault();
      };
      if (e.ctrlKey && !e.altKey) {
        if (code === "KeyO") return used(e.repeat ? undefined : open());
        if (code === "KeyN") return used(e.repeat ? undefined : create());
        if (code === "KeyS") return used(e.repeat || !map ? undefined : void save(e.shiftKey));
        if (letters) return;
        if (code === "KeyZ") return used(undo(e.shiftKey));
        if (code === "KeyY") return used(undo(true));
        return;
      }
      if (code === "F9") return used(e.repeat || !map ? undefined : void startBuild(quality, false));
      if (letters || e.altKey) return;
      if (map && view.current?.key(e)) return e.preventDefault();
      if (on?.closest("button, [role=separator]") && ["Space", "Enter", "Tab"].includes(code)) return;
      if (code === "BracketLeft" || code === "BracketRight") {
        const step = code === "BracketLeft" ? -1 : 1;
        setSettings((s) => ({ ...s, grid: GRIDS[Math.min(GRIDS.length - 1, Math.max(0, GRIDS.indexOf(s.grid) + step))] }));
        return;
      }
      if (e.repeat) return;
      const { keys, faces } = selection;
      if (code === "Space") return used(setLayout((l) => (l === "one" ? "four" : "one")));
      if (!map) return;
      if (code === "Escape") {
        if (keys.length || faces.length) setSelection(NOTHING);
        else change({ tool: "select" });
      } else if (code === "Home") view.current?.frame(null);
      else if ((code === "KeyF" || code === "NumpadDecimal") && (keys.length || faces.length)) view.current?.frame(keys.length ? keys : faces.map((f) => f.key));
      else if ((code === "Delete" || code === "KeyX") && keys.length) command({ do: "delete", keys });
      else if (code === "KeyB") change({ tool: "block" });
      else if (code === "KeyK") change({ tool: "cut" });
      else if (code === "KeyE") change({ tool: "extrude" });
      else if (code === "Tab" && (!on || on === document.body)) used(change({ faces: !settings.faces, tool: "select" }));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [map, selection, settings.faces, open, create, save, undo, command, change, startBuild, quality]);

  const resize = useCallback((key: keyof PanelSizes, value: number) => setSizes((s) => ({ ...s, [key]: clampSize(key, value) })), []);
  const pickOne = useCallback(
    (key: number, add: boolean) =>
      setSelection((s) => ({ faces: [], keys: !add ? [key] : s.keys.includes(key) ? s.keys.filter((k) => k !== key) : [...s.keys, key] })),
    [],
  );
  const frame = useCallback((key: number) => view.current?.frame([key]), []);
  const used = useMemo(() => map?.materials.filter((m) => !m.startsWith("tools/")) ?? [], [map]);

  const useMaterial = (material: string, apply: boolean) => {
    change({ material });
    if (apply && (selection.keys.length || selection.faces.length)) command({ do: "paint", faces: selection.faces, keys: selection.keys, material });
  };
  const useProp = async (path: string) => {
    const model = await loadModel(path, 0).catch(() => null);
    const values: [string, string][] = [["model", path], ["angles", "0 0 0"], ["skin", "0"], ...(model?.still ? ([["solid", "6"]] as [string, string][]) : [])];
    let low = 0;
    for (let i = 2; model && i < model.vertices.length; i += 8) low = Math.min(low, model.vertices[i]);
    change({ tool: "entity", faces: false, entity: { class: model?.still ? "prop_static" : "prop_physics", values, lift: -low } });
  };
  const useEntity = (c: EntityClass) => {
    if (!c.solid) {
      // Settings the game needs from the start.
      const values = c.keys.filter((k) => k.default && k.name !== "origin").map((k): [string, string] => [k.name, k.default]);
      return change({ tool: "entity", faces: false, entity: { class: c.name, values } });
    }
    if (selection.keys.length) return command({ do: "tie", keys: selection.keys, class: c.name });
    setMessage({ text: `${c.name} is made from brushes. Select them first, then click it again.`, bad: true });
  };

  const showLeak = building.result?.leak;
  useEffect(() => view.current?.showLeak(showLeak ?? []), [showLeak]);
  // Results belong to the map they are about.
  const forget = building.forget;
  useEffect(() => {
    if (shown?.fresh) forget();
  }, [shown, forget]);
  const goTo = (p: Problem) => {
    if (p.keys.length) setSelection({ keys: p.keys, faces: [] });
    if (p.leak) view.current?.frameLeak();
    else if (p.keys.length) view.current?.frame(p.keys);
  };
  const addFor = (name: string) => {
    const c = classes.find((c) => c.name === name);
    if (c) useEntity(c);
  };

  const { tool } = settings;
  const prop = settings.entity.values.find(([k]) => k === "model")?.[1] ?? "";
  return (
    <div className="app" style={{ gridTemplateColumns: `minmax(0, 1fr) 4px ${sizes.right}px` }}>
      <header className="top">
        <Icon name="box" size={18} />
        <strong>GMod Map Editor</strong>
        <div className="group">
          <button onClick={create} title="New map (Ctrl+N)">
            <Icon name="file" size={14} /> New
          </button>
          <button onClick={() => open()} title="Open a map (Ctrl+O)">
            <Icon name="open" size={14} /> Open
          </button>
          <button onClick={() => void save(false)} disabled={!map} title="Save (Ctrl+S)">
            <Icon name="save" size={14} /> Save
          </button>
          <button onClick={() => void save(true)} disabled={!map} title="Save under a new name (Ctrl+Shift+S)">
            Save as
          </button>
        </div>
        <div className="group">
          <button onClick={() => undo(false)} disabled={!about?.undo} aria-label="Undo" title={about?.undo ? `Undo: ${about.undo} (Ctrl+Z)` : "Nothing to undo"}>
            <Icon name="undo" size={14} />
          </button>
          <button onClick={() => undo(true)} disabled={!about?.redo} aria-label="Redo" title={about?.redo ? `Redo: ${about.redo} (Ctrl+Y)` : "Nothing to redo"}>
            <Icon name="redo" size={14} />
          </button>
        </div>
        <span className="muted" title={about?.path ?? ""}>
          {busy ? `${busy}…` : !map ? "No map open" : about?.path ? fileName(about.path) : "New map"}
        </span>
        {about?.changed && <span className="dirty">Not saved</span>}
        <span className="space" />
        <div className="group">
          <button className="primary" disabled={!map || !game?.gmod || !!building.step} onClick={() => void building.start(quality, false)} title="Build the map and open it in Garry's Mod (F9)">
            <Icon name="play" size={12} /> Play in GMod
          </button>
          <select value={quality} aria-label="Build quality" title="Quick is for trying things out. Best takes much longer and looks better." onChange={(e) => setQuality(e.target.value as Quality)}>
            <option value="quick">Quick</option>
            <option value="best">Best light</option>
          </select>
        </div>
      </header>

      <main className="left">
        <section className="panel view" aria-label="Map view">
          {/* A mouse click must not leave focus on a button, or Space would press it again. */}
          <div className="bar options" onMouseDown={(e) => (e.target as HTMLElement).closest("select, input") || e.preventDefault()}>
            <div className="group" role="group" aria-label="View layout">
              <button aria-pressed={layout === "one"} onClick={() => setLayout("one")} title="One 3D view (Space)">
                <Icon name="one" /> 3D
              </button>
              <button aria-pressed={layout === "four"} onClick={() => setLayout("four")} title="3D and three flat views (Space)">
                <Icon name="four" /> Four views
              </button>
            </div>
            <div className="group" role="group" aria-label="What clicks select">
              <button aria-pressed={!settings.faces} disabled={!map} onClick={() => change({ faces: false })} title="Select whole things (Tab)">
                Objects
              </button>
              <button aria-pressed={settings.faces} disabled={!map} onClick={() => change({ faces: true, tool: "select" })} title="Select single faces (Tab)">
                Faces
              </button>
            </div>
            <button aria-pressed={settings.snap} disabled={!map} onClick={() => change({ snap: !settings.snap })} title="Snap to the grid">
              Snap
            </button>
            <select value={settings.grid} disabled={!map} aria-label="Grid size" title="Grid size ( [ and ] )" onChange={(e) => change({ grid: Number(e.target.value) })}>
              {GRIDS.map((g) => (
                <option key={g} value={g}>
                  Grid {g}
                </option>
              ))}
            </select>
            {map && ["move", "rotate", "scale"].includes(tool) && (
              <button aria-pressed={settings.textureLock} onClick={() => change({ textureLock: !settings.textureLock })} title="Textures move and stretch along with the brush">
                Texture lock
              </button>
            )}
            {map && tool === "entity" && prop && (
              <select value={settings.entity.class} aria-label="Kind of prop" onChange={(e) => change({ entity: { ...settings.entity, class: e.target.value } })}>
                {["prop_static", "prop_physics", "prop_dynamic"].map((c) => (
                  <option key={c}>{c}</option>
                ))}
              </select>
            )}
            {map && <span className="tip" title={TIPS[tool]}>{tool === "entity" ? `${fileName(prop) || settings.entity.class}: ${TIPS.entity}` : TIPS[tool]}</span>}
            <span className="space" />
            <button aria-pressed={floor} onClick={() => setFloor(!floor)} title="Show the ground grid">
              Ground
            </button>
            <button aria-pressed={toolSurfaces} disabled={!map} onClick={() => setToolSurfaces(!toolSurfaces)} title="Show clips, triggers, sky and other surfaces players never see">
              Tool surfaces
            </button>
            <button disabled={!map} onClick={() => view.current?.frame(null)} title="See the whole map (Home)">
              <Icon name="fit" /> Fit map
            </button>
          </div>
          <div className="stage">
            <ViewportPanel
              layout={layout}
              shown={shown}
              selection={selection}
              settings={settings}
              toolSurfaces={toolSurfaces}
              floor={floor}
              view={view}
              onPointer={setPointer}
              onSelect={setSelection}
              onCommand={command}
              onLoad={setMissing}
            />
            <div className="tools" role="toolbar" aria-label="Tools" aria-orientation="vertical" onMouseDown={(e) => e.preventDefault()}>
              {TOOLS.map((t) => (
                <button
                  key={t.name}
                  disabled={!t.tool || !map}
                  aria-pressed={!!map && t.tool === tool}
                  className={t.gap ? "gap" : ""}
                  aria-label={t.name}
                  title={t.tool ? `${t.name}${t.key ? ` (${t.key})` : ""}` : `${t.name}: not built yet`}
                  onClick={() => change({ tool: t.tool!, faces: t.tool === "select" && settings.faces })}
                >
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
              {left.map((w) => (
                <p className="note" key={w.folder} role="status">
                  Unsaved work from {new Date(w.time).toLocaleString()}: {w.path ? fileName(w.path) : "a new map"}
                  <button
                    className="primary"
                    onClick={() =>
                      leave(() => {
                        void load(() => restoreWork(w.folder), true).then((ok) => ok && setLeft((l) => l.filter((x) => x !== w)));
                      })
                    }
                  >
                    Bring it back
                  </button>
                  <button
                    onClick={() =>
                      setQuestion({
                        title: "Throw this work away?",
                        text: "The copy is deleted for good.",
                        choices: [
                          { label: "Keep it" },
                          {
                            label: "Throw away",
                            main: true,
                            run: () =>
                              void run("", async () => {
                                await invoke("forget_work", { folder: w.folder });
                                setLeft((l) => l.filter((x) => x !== w));
                              }),
                          },
                        ],
                      })
                    }
                  >
                    Throw away
                  </button>
                </p>
              ))}
            </div>
            <BuildCard build={building} onGoTo={goTo} onAdd={addFor} onPlayAnyway={() => void building.start(quality, true)} />
            {!map && !busy && (
              <div className="welcome">
                <button onClick={create}>
                  <Icon name="file" /> Start a new map
                </button>
                <button onClick={() => open()}>
                  <Icon name="open" /> Open a map
                </button>
                <p>or drop a .vmf file here</p>
              </div>
            )}
          </div>
        </section>
        <Splitter name="asset shelf" axis="y" value={sizes.shelf} dir={-1} reset={DEFAULT_SIZES.shelf} onChange={(v) => resize("shelf", v)} />
        <section className="panel" style={{ height: sizes.shelf, flex: "none" }} aria-label="Assets">
          <Shelf
            version={assets}
            classes={classes}
            used={used}
            material={settings.material}
            entity={tool === "entity" ? settings.entity.class : ""}
            prop={tool === "entity" ? prop : ""}
            onMaterial={useMaterial}
            onProp={(p) => void useProp(p)}
            onEntity={useEntity}
          />
        </section>
      </main>

      <Splitter name="side panels" axis="x" value={sizes.right} dir={-1} reset={DEFAULT_SIZES.right} onChange={(v) => resize("right", v)} />

      <aside className="right">
        <section className="panel" style={{ height: sizes.outliner, flex: "0 1 auto" }} aria-label="Outliner">
          <div className="bar title">
            <Icon name="list" /> Outliner
          </div>
          {map ? <Outliner map={map} selected={selection.keys} onSelect={pickOne} onFrame={frame} /> : <p className="empty">Everything in the map will be listed here.</p>}
        </section>
        <Splitter name="outliner" axis="y" value={sizes.outliner} dir={1} reset={DEFAULT_SIZES.outliner} onChange={(v) => resize("outliner", v)} />
        <section className="panel grow" aria-label="Properties">
          <div className="bar title">
            <Icon name="box" /> Properties
          </div>
          {map ? (
            <Properties map={map} selection={selection} classes={classes} material={settings.material} textureLock={settings.textureLock} onCommand={command} />
          ) : (
            <p className="empty">Nothing selected.</p>
          )}
        </section>
      </aside>

      <footer className="status">
        <span><b>Hold right mouse + WASD</b> Fly</span>
        <span><b>Middle mouse</b> Turn</span>
        <span><b>G R S</b> Move, turn, resize</span>
        <span><b>X Y Z</b> Lock to an axis</span>
        <span><b>F</b> Go to selected</span>
        <span className="space" />
        <span className="pointer">{pointer}</span>
        {map && <Loading game={game} loaded={missing} />}
        {map && <Counts map={map} />}
        <span>{version && `Version ${version}`}</span>
      </footer>
      {question && <Ask question={question} onClose={() => setQuestion(null)} />}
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
