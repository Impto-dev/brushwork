// Bringing in your own models: a panel for Beginner, a window for Advanced, and what a model in
// the map says about the file it came from.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Icon } from "./Icon";
import { fileName, listAssets } from "./map";
import { ago, allAs, makeModel, metres, modelParts, needsBlender, pathOf, readModelFile, SETTINGS, shortName, SOUNDS, stopModel, tall, TRUE_SIZE, type Card, type ModelFile, type ModelParts, type ModelSettings, type Own, type Use } from "./models";
import { Check, Range } from "./PropPanels";
import { Picture } from "./Shelf";
import { Shape, shapePictures, Stage, type Tab } from "./viewport/stage";

export interface Bring {
  /** Empty when nothing is being brought in. */
  file: string;
  data: ModelFile | null;
  settings: ModelSettings;
  doing: "" | "read" | "make";
  error: string;
  /** Of everything, then of each object. */
  pictures: string[];
  shape: Shape | null;
  open: (file: string) => void;
  change: (some: Partial<ModelSettings>) => void;
  make: () => Promise<Card | null>;
  close: () => void;
}

/** `auto` makes the model right away, and again after each change. */
export function useBring(auto: boolean, onMade: (card: Card) => Promise<void> | void): Bring {
  const [file, setFile] = useState("");
  const [data, setData] = useState<ModelFile | null>(null);
  const [settings, setSettings] = useState(SETTINGS);
  const [doing, setDoing] = useState<Bring["doing"]>("");
  const [error, setError] = useState("");
  const [pictures, setPictures] = useState<string[]>([]);
  const [shape, setShape] = useState<Shape | null>(null);
  const now = useRef({ auto, onMade, settings, data });
  now.current = { auto, onMade, settings, data };
  /** Goes up with everything that is asked. Older answers are thrown away. */
  const ticket = useRef(0);
  const line = useRef<Promise<unknown>>(Promise.resolve());
  const timer = useRef(0);

  useEffect(() => () => shape?.dispose(), [shape]);
  const { upright } = settings;
  useEffect(() => {
    if (!shape) return setPictures([]);
    let here = true;
    shapePictures(shape, upright).then((p) => here && setPictures(p), () => {});
    return () => void (here = false);
  }, [shape, upright]);

  const make = useCallback(async (): Promise<Card | null> => {
    clearTimeout(timer.current);
    const { data } = now.current;
    if (!data) return null;
    const mine = ++ticket.current;
    setDoing("make");
    setError("");
    const before = line.current;
    const job = (async () => {
      // One after the other, or an old answer could be written over a new one.
      if (mine > 1) await stopModel().catch(() => {});
      await before;
      if (mine !== ticket.current) return null;
      try {
        const card = await makeModel(data.file, now.current.settings);
        if (mine !== ticket.current) return null;
        await now.current.onMade(card);
        return card;
      } catch (e) {
        if (mine === ticket.current && String(e) !== "Stopped.") setError(String(e));
        return null;
      } finally {
        if (mine === ticket.current) setDoing("");
      }
    })();
    line.current = job.catch(() => {});
    return job;
  }, []);

  const open = useCallback(
    (path: string) => {
      clearTimeout(timer.current);
      const mine = ++ticket.current;
      setFile(path);
      setData(null);
      setShape(null);
      setError("");
      setDoing("read");
      readModelFile(path).then(
        (d) => {
          if (mine !== ticket.current) return;
          const settings = { ...SETTINGS, ...d.card?.settings };
          now.current = { ...now.current, data: d, settings };
          setData(d);
          setSettings(settings);
          setShape(new Shape(d));
          setDoing("");
          if (!now.current.auto) return;
          if (d.card && d.fresh) void now.current.onMade(d.card);
          else void make();
        },
        (e) => {
          if (mine !== ticket.current) return;
          setDoing("");
          setError(String(e) === "Stopped." ? "" : String(e));
          if (String(e) === "Stopped.") setFile("");
        },
      );
    },
    [make],
  );
  const change = useCallback(
    (some: Partial<ModelSettings>) => {
      const next = { ...now.current.settings, ...some };
      now.current = { ...now.current, settings: next };
      setSettings(next);
      if (!now.current.auto) return;
      clearTimeout(timer.current);
      timer.current = window.setTimeout(() => void make(), 350);
    },
    [make],
  );
  const close = useCallback(() => {
    clearTimeout(timer.current);
    ticket.current++;
    void stopModel();
    setFile("");
    setData(null);
    setShape(null);
    setDoing("");
    setError("");
  }, []);
  return { file, data, settings, doing, error, pictures, shape, open, change, make, close };
}

const Line = ({ bad, children }: { bad?: boolean; children: ReactNode }) => (
  <p className={bad ? "mark bad" : "mark"}>
    <Icon name={bad ? "warn" : "ok"} /> <span>{children}</span>
  </p>
);

/** More than this in one prop is a lot for the game. */
const HEAVY = 20000;

function Notes({ data, settings }: { data: ModelFile; settings: ModelSettings }) {
  const used = data.objects.filter((o) => settings.uses[o.name] !== "leave");
  const paints = new Set(used.flatMap((o) => o.groups.map(([p]) => p)));
  const pictures = [...paints].filter((p) => data.paints[p]?.picture).length;
  const triangles = used.filter((o) => !["blocks", "bump"].includes(settings.uses[o.name] ?? "")).reduce((n, o) => n + o.triangles, 0);
  return (
    <>
      {triangles > 0 && (
        <Line bad={triangles > HEAVY}>
          {triangles.toLocaleString()} triangles, {triangles > HEAVY ? "a lot for one prop. The game can get slow" : "fine for a prop"}
        </Line>
      )}
      {data.notes.length ? data.notes.map((n) => <Line key={n} bad>{n}</Line>) : <Line>{pictures ? (pictures === 1 ? "Its texture was found" : `All ${pictures} textures were found`) : "It has no textures, only colours"}</Line>}
    </>
  );
}

const reading = (file: string) => (needsBlender(file) ? `Blender is opening ${fileName(file)}` : `Reading ${fileName(file)}`);

interface PanelProps {
  bring: Bring;
  own: Own;
  /** How often this file is in the map already. */
  used: number;
  onAsk: () => void;
  onPick: (card: Card) => void;
}

/** Beginner: one file, one size, a prop or blocks. */
export function MyModelPanel({ bring, own, used, onAsk, onPick }: PanelProps) {
  const { file, data, settings, doing, error, pictures } = bring;
  const size = useMemo(() => data && metres(data, settings), [data, settings.upright, settings.uses]);
  const uses = data ? data.objects.map((o) => settings.uses[o.name] ?? "prop") : [];
  const as = uses.every((u) => u === "prop") ? "prop" : uses.every((u) => u === "blocks") ? "blocks" : "";
  const high = size ? size[2] * settings.unit : 0;
  // The slider doubles with even steps, from a cup to a tower block.
  const most = size ? Math.log2(Math.max(64, Math.min(8192, (15000 * size[2]) / Math.max(...size)))) : 13;
  const other = <button onClick={onAsk}>{file ? "Other file" : "Choose a file"}</button>;
  return (
    <section className="panel grow" aria-label="My model">
      <div className="bar title">
        <Icon name="model" /> My model
        {doing === "make" && <span className="muted">Working…</span>}
      </div>
      <div className="easy my-model">
        {!file ? (
          <>
            <p className="muted">Put something you made in Blender in your map. Drop the file in this window, or choose it here.</p>
            <button className="primary" onClick={onAsk}>
              <Icon name="open" /> Choose a file
            </button>
            <p className="muted">.blend, .glb, .fbx or .obj</p>
            {own.cards.length > 0 && (
              <div className="named">
                <span>Brought in before</span>
                <div className="own-list">
                  {[...own.cards].sort((a, b) => b.time - a.time).map((c) => (
                    <button key={c.name} title={c.file} onClick={() => onPick(c)}>
                      <Picture kind="prop" name={pathOf(own.home, c.name)} />
                      <span>{shortName(c.file)}</span>
                    </button>
                  ))}
                </div>
              </div>
            )}
          </>
        ) : (
          <>
            {pictures[0] && <img className="own-shot" src={pictures[0]} alt="" />}
            <div className="own-name">
              <b title={file}>{fileName(file)}</b>
              {other}
            </div>
            {doing === "read" && (
              <>
                <p className="muted" role="status">
                  {reading(file)}…
                </p>
                <progress aria-label={reading(file)} />
                <button onClick={bring.close}>Stop</button>
              </>
            )}
            {error && (
              <div role="alert">
                <Line bad>{error}</Line>
              </div>
            )}
            {data && size && (
              <>
                {size[2] > 0 && (
                  <div>
                    <Range name="Size" text="" now={Math.min(most, Math.max(2, Math.log2(high)))} low={2} high={most} step={0.02} onChange={(n) => bring.change({ unit: 2 ** n / size[2] })} />
                    <p className="muted">
                      {Math.round(high)} high, {tall(high)}
                    </p>
                    {Math.abs(settings.unit - TRUE_SIZE) > 0.01 && (
                      <button className="quiet" onClick={() => bring.change({ unit: TRUE_SIZE })}>
                        Same size as in the file
                      </button>
                    )}
                  </div>
                )}
                <div className="named" role="radiogroup" aria-label="Use it as">
                  <span>Use it as</span>
                  <Choice name="A prop" on={as === "prop"} onPick={() => bring.change({ uses: {} })}>
                    Looks just like in Blender. Best for most things.
                  </Choice>
                  <Choice name="Blocks" on={as === "blocks"} onPick={() => bring.change({ uses: allAs(data, "blocks") })}>
                    You can change them here, and they can close off a room. Only for simple shapes.
                  </Choice>
                  {!as && <p className="muted">Now each part has a use of its own. You chose that in Advanced.</p>}
                </div>
                {as === "prop" && <Check name="Players can stand on it" on={settings.bump !== "nothing"} onChange={(on) => bring.change({ bump: on ? "shape" : "nothing" })} />}
                {used > 0 && <p className="muted">{used === 1 ? "The one in your map changes too." : `The ${used} in your map change too.`}</p>}
                <Notes data={data} settings={settings} />
              </>
            )}
          </>
        )}
      </div>
    </section>
  );
}

const Choice = ({ name, on, onPick, children }: { name: string; on: boolean; onPick: () => void; children: ReactNode }) => (
  <button className="choice" role="radio" aria-checked={on} onClick={onPick}>
    <i />
    <span>
      <b>{name}</b>
      <small>{children}</small>
    </span>
  </button>
);

const USES: [Use, string][] = [
  ["prop", "Prop"],
  ["blocks", "Blocks"],
  ["climb", "Climbable"],
  ["bump", "Only collision"],
];
const UNITS: [number, string][] = [
  [TRUE_SIZE, "39.37 units"],
  [52.4934, "52.49 units"],
  [1, "1 unit"],
];

/** Advanced: every part of the file has a use of its own. */
export function ImportWindow({ bring, used, onAsk }: { bring: Bring; used: number; onAsk: () => void }) {
  const { file, data, settings, doing, error, pictures, shape } = bring;
  const box = useRef<HTMLDialogElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const stage = useRef<Stage | null>(null);
  const [tab, setTab] = useState<Tab>("looks");
  const [chosen, setChosen] = useState("");
  const [parts, setParts] = useState<ModelParts | null>(null);
  const [picking, setPicking] = useState("");
  useEffect(() => {
    if (!box.current?.open) box.current?.showModal();
    box.current?.focus();
  }, []);
  useEffect(() => {
    if (!shape || !canvas.current) return;
    const made = new Stage(canvas.current, shape);
    stage.current = made;
    return () => {
      made.dispose();
      stage.current = null;
    };
  }, [shape]);
  const making = doing === "make";
  const { unit, upright, bump, uses } = settings;
  useEffect(() => setParts(null), [data, unit, upright]);
  useEffect(() => {
    if (!data || making) return;
    let here = true;
    const timer = setTimeout(() => {
      modelParts(data.file, { ...SETTINGS, unit, upright, bump, uses }).then((p) => here && setParts(p), () => {});
    }, 150);
    return () => {
      here = false;
      clearTimeout(timer);
    };
  }, [data, making, unit, upright, bump, uses]);
  useEffect(() => stage.current?.show(settings, parts, tab, chosen), [shape, settings, parts, tab, chosen]);

  const size = useMemo(() => data && metres(data, settings), [data, upright, uses]);
  const blocks = new Map<string, number>();
  for (const [name] of parts?.blocks ?? []) blocks.set(name, (blocks.get(name) ?? 0) + 1);
  const use = (name: string, to: Use) => {
    const { [name]: _, ...rest } = uses;
    bring.change({ uses: to === "prop" ? rest : { ...rest, [name]: to } });
  };
  /** What a part was before it was left out. */
  const last = useRef<Record<string, Use>>({});
  const paints = data?.paints.filter((_, i) => data.objects.some((o) => uses[o.name] !== "leave" && o.groups.some(([p]) => p === i))) ?? [];
  const left = data?.objects.every((o) => uses[o.name] === "leave");
  const known = UNITS.some(([n]) => Math.abs(n - unit) < 0.001);
  return (
    <dialog
      ref={box}
      className="import"
      tabIndex={-1}
      aria-labelledby="import"
      onCancel={(e) => {
        e.preventDefault();
        if (picking) setPicking("");
        else bring.close();
      }}
    >
      <div className="bar title">
        <Icon name="model" /> <h2 id="import">Import {fileName(file)}</h2>
        <span className="space" />
        <button onClick={onAsk}>Other file</button>
        <button onClick={bring.close}>Close</button>
      </div>
      {!data || !size ? (
        <div className="import-wait">
          {error ? (
            <div role="alert">
              <Line bad>{error}</Line>
            </div>
          ) : (
            <>
              <p role="status">{reading(file)}…</p>
              <progress aria-label={reading(file)} />
            </>
          )}
        </div>
      ) : (
        <div className="import-body">
          <div className="import-parts">
            <div className="own-name">
              <b>{data.objects.length === 1 ? "1 object" : `${data.objects.length} objects`}</b>
              <button disabled={!Object.keys(uses).length} onClick={() => bring.change({ uses: {} })}>
                All as one prop
              </button>
            </div>
            <ul>
              {data.objects.map((o, i) => {
                const now = uses[o.name] ?? "prop";
                const look = o.groups.map(([p]) => data.paints[p]?.name).filter(Boolean);
                return (
                  <li key={o.name} className={chosen === o.name ? "on" : ""} onClick={() => setChosen(chosen === o.name ? "" : o.name)}>
                    <input
                      type="checkbox"
                      checked={now !== "leave"}
                      aria-label={`Bring in ${o.name}`}
                      onClick={(e) => e.stopPropagation()}
                      onChange={(e) => {
                        if (!e.target.checked) last.current[o.name] = now;
                        use(o.name, e.target.checked ? (last.current[o.name] ?? "prop") : "leave");
                      }}
                    />
                    {pictures[i + 1] ? <img src={pictures[i + 1]} alt="" /> : <span />}
                    <div>
                      <b>{o.name}</b>
                      <small>
                        {o.triangles.toLocaleString()} triangles
                        {now === "blocks" ? blocks.has(o.name) && `, ${blocks.get(o.name)} ${blocks.get(o.name) === 1 ? "block" : "blocks"}` : look.length > 1 ? `, ${look.length} textures` : look.length === 1 && `, ${look[0]}`}
                      </small>
                    </div>
                    <select value={now === "leave" ? "" : now} disabled={now === "leave"} aria-label={`Use of ${o.name}`} onClick={(e) => e.stopPropagation()} onChange={(e) => use(o.name, e.target.value as Use)}>
                      {now === "leave" && <option value="">Left out</option>}
                      {USES.map(([id, name]) => (
                        <option key={id} value={id}>
                          {name}
                        </option>
                      ))}
                    </select>
                  </li>
                );
              })}
            </ul>
          </div>
          <div className="import-view">
            <canvas ref={canvas} aria-label="The model. Drag to turn it" />
            <div className="group" role="group" aria-label="What to show">
              {(
                [
                  ["looks", "Looks", "What players see"],
                  ["bumps", "Collision", "What players bump into"],
                  ["blocks", "Blocks", "What becomes blocks"],
                ] as const
              ).map(([id, name, tip]) => (
                <button key={id} aria-pressed={tab === id} title={tip} onClick={() => setTab(id)}>
                  {name}
                </button>
              ))}
            </div>
            {tab === "bumps" && parts && !parts.bumps.length && <p className="import-none">Players walk through it</p>}
            {tab === "blocks" && parts && !parts.blocks.length && <p className="import-none">Nothing is set to Blocks</p>}
            <p className="import-size">
              {tab === "bumps" && parts?.bumps.length ? `${parts.bumps.length} collision ${parts.bumps.length === 1 ? "part" : "parts"}` : `${Math.round(size[0] * unit)} wide, ${Math.round(size[1] * unit)} deep, ${Math.round(size[2] * unit)} high`}
            </p>
          </div>
          <div className="import-set">
            <label>
              <b>1 metre is</b>
              <select value={known ? UNITS.find(([n]) => Math.abs(n - unit) < 0.001)![0] : ""} title="39.37 is the true size. Buildings in the game are often drawn larger, with 52.49" onChange={(e) => bring.change({ unit: Number(e.target.value) })}>
                {!known && <option value="">{unit.toFixed(2)} units</option>}
                {UNITS.map(([n, name]) => (
                  <option key={n} value={n}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
            {size[2] > 0 && (
              <label>
                Height
                <Height now={size[2] * unit} onDone={(h) => bring.change({ unit: h / size[2] })} />
              </label>
            )}
            {!needsBlender(file) && (
              <label>
                Up in the file
                <select value={upright ? "z" : "y"} onChange={(e) => bring.change({ upright: e.target.value === "z" })}>
                  <option value="y">Y (usual)</option>
                  <option value="z">Z</option>
                </select>
              </label>
            )}
            <label>
              Collision
              <select value={bump} onChange={(e) => bring.change({ bump: e.target.value as ModelSettings["bump"] })}>
                <option value="shape">Follows the shape</option>
                <option value="simple">One simple shape</option>
                <option value="nothing">None</option>
              </select>
            </label>
            <label>
              Sounds like
              <select value={settings.sound} onChange={(e) => bring.change({ sound: e.target.value })}>
                {SOUNDS.map((s) => (
                  <option key={s} value={s}>
                    {s === "default" ? "Nothing special" : s[0].toUpperCase() + s.slice(1)}
                  </option>
                ))}
              </select>
            </label>
            {paints.length > 0 && (
              <>
                <hr />
                <b>Textures</b>
                {paints.map((p) => {
                  const swap = settings.swaps[p.name] ?? "";
                  const set = (to: string) => {
                    const { [p.name]: _, ...rest } = settings.swaps;
                    bring.change({ swaps: to ? { ...rest, [p.name]: to } : rest });
                    setPicking("");
                  };
                  return (
                    <div key={p.name}>
                      <label>
                        <span title={p.name}>{p.name}</span>
                        <select value={swap} onChange={(e) => (e.target.value === "?" ? setPicking(p.name) : set(e.target.value))}>
                          <option value="">From the file</option>
                          {swap && <option value={swap}>{swap}</option>}
                          <option value="?">From the game…</option>
                        </select>
                      </label>
                      {picking === p.name && <PickTexture onPick={set} onClose={() => setPicking("")} />}
                    </div>
                  );
                })}
              </>
            )}
            <hr />
            <Notes data={data} settings={settings} />
            {used > 0 && <Line>{used === 1 ? "The one in your map changes too" : `The ${used} in your map change too`}</Line>}
            {error && (
              <div role="alert">
                <Line bad>{error}</Line>
              </div>
            )}
            <button className="primary" disabled={!!doing || left} onClick={() => void bring.make().then((c) => c && bring.close())}>
              {making ? "Working…" : "Import"}
            </button>
          </div>
        </div>
      )}
    </dialog>
  );
}

function Height({ now, onDone }: { now: number; onDone: (n: number) => void }) {
  const shown = String(Math.round(now * 10) / 10);
  const [text, setText] = useState(shown);
  useEffect(() => setText(shown), [shown]);
  const done = () => {
    const n = Number(text);
    if (text !== shown && n > 0 && Number.isFinite(n)) onDone(n);
    else setText(shown);
  };
  return <input value={text} aria-label="Height in units" inputMode="decimal" onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => e.key === "Enter" && done()} />;
}

/** A few textures of the game that fit the words. */
function PickTexture({ onPick, onClose }: { onPick: (name: string) => void; onClose: () => void }) {
  const [all, setAll] = useState<string[]>([]);
  const [search, setSearch] = useState("");
  useEffect(() => {
    let here = true;
    listAssets(false).then((l) => here && setAll(l.names.filter((n) => n.includes("/") && !/^(models|vgui|tools|engine|effects|particle|sprites|hud|console|gui)/.test(n))), () => {});
    return () => void (here = false);
  }, []);
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const found = all.filter((n) => words.every((w) => n.includes(w))).slice(0, 9);
  return (
    <div className="pick-texture">
      <div className="own-name">
        <input autoFocus type="search" placeholder="Search textures" aria-label="Search textures" value={search} onChange={(e) => setSearch(e.target.value)} />
        <button onClick={onClose}>Cancel</button>
      </div>
      <div className="own-list">
        {found.map((n) => (
          <button key={n} title={n} onClick={() => onPick(n)}>
            <Picture kind="material" name={n} />
            <span>{fileName(n)}</span>
          </button>
        ))}
      </div>
      {!found.length && <p className="muted">Nothing fits.</p>}
    </div>
  );
}

interface FileProps {
  card: Card;
  used: number;
  /** What it looked like before, if that is still known. */
  before: ImageBitmap | null;
  onOpen: () => void;
  onFollow: (on: boolean) => void;
  onBack: () => void;
  onSettings: () => void;
}

/** A model in the map, and the file it came from. */
export function FromFilePanel({ card, used, before, onOpen, onFollow, onBack, onSettings }: FileProps) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 5000);
    return () => clearInterval(timer);
  }, [card]);
  const blender = needsBlender(card.file);
  const parts = card.made.blocks.length > 0 || card.made.ladders.length > 0;
  return (
    <section className="panel from-file" aria-label="From your file">
      <div className="bar title">
        <Icon name="model" /> {blender ? "From Blender" : "Your model"}
      </div>
      <div className="easy">
        <div className="own-name">
          <b title={card.file}>{fileName(card.file)}</b>
          <span className="muted">{ago(card.time, now)}</span>
        </div>
        <p className="muted">{used === 1 ? "Used once in this map" : `Used ${used} times in this map`}</p>
        <div className="buttons">
          {blender && (
            <button className="primary" onClick={onOpen}>
              Open in Blender
            </button>
          )}
          <button onClick={onSettings}>Import settings</button>
        </div>
        <Check name="Follow the file" on={card.follow} onChange={onFollow} />
        {card.follow && (
          <p className="muted">
            Each time you save {blender ? "in Blender" : "the file"}, {used === 1 ? "it changes" : `all ${used} change`} here. {used === 1 ? "Its" : "Their"} place, turn and size stay.
            {parts && " Blocks and ladders stay as they are: place it again for new ones."}
          </p>
        )}
        {card.older && (
          <>
            {card.changes.length > 0 && (
              <div className="named">
                <span>What changed</span>
                {card.changes.slice(0, 6).map((c) => (
                  <p key={c}>{c}</p>
                ))}
                {card.changes.length > 6 && <p className="muted">and {card.changes.length - 6} more</p>}
              </div>
            )}
            <div className="own-name">
              {before ? <Bitmap image={before} /> : <span className="muted">The one before</span>}
              <button onClick={onBack}>Go back to this</button>
            </div>
          </>
        )}
      </div>
    </section>
  );
}

function Bitmap({ image }: { image: ImageBitmap }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = canvas.current!;
    [c.width, c.height] = [image.width, image.height];
    c.getContext("2d")!.drawImage(image, 0, 0);
  }, [image]);
  return <canvas ref={canvas} className="own-before" aria-label="The one before" />;
}

