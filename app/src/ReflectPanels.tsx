// Reflections: an offer after a build, what the game is doing, and a panel with every point.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Build, Quality } from "./Build";
import type { Command } from "./commands";
import { Icon } from "./Icon";
import type { MapData } from "./map";
import { kinds, nameOf, placeAll, reflections, resize, SIZES, sizeOf, whyNone, worthIt, type For, type Reflections } from "./reflect";

const STEPS = [
  ["start", "Start the game"],
  ["pictures", "Take pictures"],
  ["put", "Put in the map"],
] as const;
interface Progress {
  step: (typeof STEPS)[number][0];
  tenths: number;
}

export interface Choice {
  for: For;
  /** Close the game when it is done, if it was not open before. */
  close: boolean;
  /** Put points where there are none. */
  fill: boolean;
}

export interface Reflecting {
  state: Reflections | null;
  doing: Progress | null;
  /** It went well. Says whether the game is still open. */
  done: { open: boolean; added: number } | null;
  error: string;
  make: (choice: Choice) => Promise<void>;
  forget: () => void;
}

interface Uses {
  shown: { map: MapData; fresh: boolean } | null;
  building: Build;
  quality: Quality;
  /** Somebody is looking at them. */
  on: boolean;
  /** Changes the map, and says whether that went well. */
  edit: (c: Command) => Promise<boolean>;
}

export function useReflections({ shown, building, quality, on, edit }: Uses): Reflecting {
  const [state, setState] = useState<Reflections | null>(null);
  const [doing, setDoing] = useState<Progress | null>(null);
  const [done, setDone] = useState<Reflecting["done"]>(null);
  const [error, setError] = useState("");
  const busy = useRef(false);

  useEffect(() => {
    const heard = listen<Progress>("reflecting", (e) => busy.current && setDoing(e.payload));
    return () => void heard.then((stop) => stop());
  }, []);

  const look = useCallback(async () => {
    const r = await reflections();
    if (r) setState(r);
    return r;
  }, []);
  const forget = useCallback(() => {
    setDone(null);
    setError("");
  }, []);

  const { result, step, stay, allow } = building;
  useEffect(() => {
    if (!shown?.fresh) return;
    setState(null);
    forget();
  }, [shown, forget]);
  useEffect(() => {
    if (step) forget();
  }, [step, forget]);
  // It takes a while in a big map, so only when somebody wants to know.
  useEffect(() => {
    if (!shown || !on) return;
    const timer = setTimeout(() => void look().catch(() => {}), 500);
    return () => clearTimeout(timer);
  }, [shown, on, look]);
  useEffect(() => {
    if (result?.name) void look().catch(() => {});
  }, [result, look]);

  const make = useCallback(
    async (choice: Choice) => {
      if (busy.current || !(await allow())) return;
      busy.current = true;
      forget();
      let added = 0;
      try {
        let now = await look();
        const why = now && whyNone(now);
        if (!now || why) throw why ?? "The map changed in the meantime. Try again.";
        if (choice.fill && now.missing.length) {
          if (!(await edit(placeAll(now.missing, sizeOf(now.points))))) return;
          added = now.missing.length;
          now = await look();
        } else if (!now.points.length) throw "Place a point first, or fill in the missing ones.";
        // Its problems are on the card when it stops here.
        if (!now?.built && !(await stay(quality))) return;
        setDoing({ step: "start", tenths: 0 });
        const open = await invoke<boolean>("make_reflections", { ...kinds(choice.for), close: choice.close });
        setDone({ open, added });
        await look();
      } catch (e) {
        if (String(e) !== "Stopped.") setError(String(e));
      } finally {
        busy.current = false;
        setDoing(null);
      }
    },
    [allow, edit, forget, look, quality, stay],
  );
  return { state, doing, done, error, make, forget };
}

/** What the game is doing for it, and how it went. */
export function ReflectCard({ reflecting: { doing, done, error, forget }, name, onPlay }: { reflecting: Reflecting; name: string; onPlay: () => void }) {
  if (doing) {
    const at = STEPS.findIndex(([id]) => id === doing.step);
    return (
      <section className="build" aria-label="Reflections">
        <header>
          <strong>Making reflections</strong>
          <button onClick={() => void invoke("stop_build")}>Stop</button>
        </header>
        <div className="steps">
          {STEPS.map(([id, text], i) => (
            <div key={id} aria-current={i === at ? "step" : undefined}>
              {text}
              <progress max={10} value={i < at ? 10 : i > at ? 0 : doing.tenths} aria-label={text} />
            </div>
          ))}
        </div>
        <ul>
          <li>
            <p>Garry's Mod loads the map a few times. Leave its window alone until this is done.</p>
          </li>
        </ul>
      </section>
    );
  }
  return (
    <section className="build" aria-label="Reflections">
      <header className={error ? "stop" : "done"} role={error ? "alert" : "status"}>
        <Icon name={error ? "warn" : "ok"} />
        <strong>{error || `${name || "The map"} now has reflections`}</strong>
        <button aria-label="Close" onClick={forget}>
          <Icon name="close" size={11} />
        </button>
      </header>
      {done && (
        <ul>
          <li>
            <p>{done.open ? "You can walk around in Garry's Mod now. " : ""}They stay in the map when you build or share it again.{done.added > 0 && ` Brushwork put ${done.added === 1 ? "1 point" : `${done.added} points`} in the map for the pictures.`}</p>
          </li>
        </ul>
      )}
      {done && !done.open && (
        <footer>
          <button className="primary" onClick={onPlay}>
            Play
          </button>
        </footer>
      )}
    </section>
  );
}

/** One line on the card of a finished build. */
export function ReflectOffer({ state, onMake }: { state: Reflections | null; onMake: () => void }) {
  if (!state || !worthIt(state)) return null;
  const some = state.points.some((p) => p.made);
  return (
    <ul>
      <li>
        <div>
          <Icon name="mirror" />
          <strong>{some ? "Some places have no reflections yet" : "Shiny things don't reflect your map yet"}</strong>
          <button onClick={onMake}>Make reflections</button>
        </div>
        <p>Garry's Mod has to take pictures for that. It loads the map a few times, which takes about half a minute.</p>
      </li>
    </ul>
  );
}

interface PanelProps {
  reflecting: Reflecting;
  selected: number[];
  /** Something else is being built. */
  busy: boolean;
  onShow: (key: number) => void;
  onPlace: () => void;
  onCommand: (c: Command) => void;
  onClose: () => void;
}

const savedFor = (): For => {
  const f = localStorage.getItem("reflect-for");
  return f === "hdr" || f === "plain" ? f : "both";
};

/** Every point, and how the pictures are made. */
export function ReflectPanel({ reflecting: { state, doing, make }, selected, busy, onShow, onPlace, onCommand, onClose }: PanelProps) {
  const [who, setWho] = useState(savedFor);
  const [close, setClose] = useState(() => localStorage.getItem("reflect-close") !== "no");
  useEffect(() => localStorage.setItem("reflect-for", who), [who]);
  useEffect(() => localStorage.setItem("reflect-close", close ? "yes" : "no"), [close]);
  const points = state?.points ?? [];
  const missing = state?.missing ?? [];
  const size = sizeOf(points);
  const old = points.some((p) => p.made) && state?.changed;
  return (
    <section className="panel grow" aria-label="Reflections">
      <div className="bar title">
        <Icon name="mirror" /> Reflections
        <span className="space" />
        <button className="quiet" aria-label="Close" onClick={onClose}>
          <Icon name="close" size={12} />
        </button>
      </div>
      <div className="easy holes reflect">
        {!state ? (
          <p className="muted">Looking…</p>
        ) : (
          <>
            {old && (
              <p className="old">
                <Icon name="warn" /> The map changed since these were made.
              </p>
            )}
            {!state.shiny && <p className="muted">Nothing in this map is shiny yet. Glass, water and polished floors are.</p>}
            <div className="row-of">
              <b>Where pictures are taken</b>
              <span className="space" />
              <span className="muted">{points.length === 1 ? "1 point" : `${points.length} points`}</span>
            </div>
            {points.length > 0 && (
              <div className="points">
                {points.map((p, i) => (
                  <button key={p.key} className="hole" aria-pressed={selected.includes(p.key)} onClick={() => onShow(p.key)}>
                    <i aria-hidden="true" />
                    <span>{nameOf(p, i)}</span>
                    <small>{p.made ? "Made" : "Not made yet"}</small>
                  </button>
                ))}
              </div>
            )}
            <div className="buttons">
              <button onClick={onPlace}>
                <Icon name="plus" size={13} /> Place one
              </button>
              <button disabled={!missing.length} onClick={() => onCommand(placeAll(missing, size))}>
                Fill in the missing ones{missing.length > 0 && ` (${missing.length})`}
              </button>
            </div>
            <p className="muted">{state.open ? "The map has a hole, so Brushwork can't tell where points are missing." : missing.length ? "One in each room or open place is enough." : "Every room and open place has one."}</p>
            <hr />
            <div className="field">
              <span>Picture size</span>
              <select aria-label="Picture size" value={size} disabled={!points.length} onChange={(e) => onCommand(resize(points, e.target.value))}>
                {!size && <option value="">Different</option>}
                {SIZES.map(([id, text]) => (
                  <option key={id} value={id}>
                    {text}
                  </option>
                ))}
                {size && !SIZES.some(([id]) => id === size) && <option value={size}>{2 ** (Number(size) - 1)}</option>}
              </select>
            </div>
            <div className="field">
              <span>Make them for</span>
              <select aria-label="Make them for" value={who} onChange={(e) => setWho(e.target.value as For)}>
                <option value="both">HDR on and off</option>
                <option value="hdr">Only HDR on</option>
                <option value="plain">Only HDR off</option>
              </select>
            </div>
            <div className="field">
              <span>When it's done</span>
              <select aria-label="When it's done" value={close ? "close" : "play"} onChange={(e) => setClose(e.target.value === "close")}>
                <option value="close">Close the game</option>
                <option value="play">Play the map</option>
              </select>
            </div>
            <button className="primary" disabled={busy || !!doing || !points.length} onClick={() => void make({ for: who, close, fill: false })}>
              Make reflections
            </button>
            <p className="muted">This builds the map when it changed, and starts Garry's Mod. A game that is open already stays open.</p>
          </>
        )}
      </div>
    </section>
  );
}
