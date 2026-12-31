// Everything for putting props in place: how they stand, how they fall, and the brush.
import { useEffect, useRef, useState } from "react";
import type { Fall, Falling, Toward } from "./fall";
import { Icon } from "./Icon";
import { fileName, gameOf } from "./map";
import { percents, type Mixes } from "./mixes";
import { useAway } from "./useAway";
import { SIZES, type Brush, type PropPlacing } from "./viewport/props";

const plain = (path: string) => fileName(path).replace(/\.mdl$/, "").replaceAll("_", " ");

export function Check({ name, on, onChange }: { name: string; on: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="check">
      <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} /> {name}
    </label>
  );
}

export function Range(p: { name: string; now: number; low: number; high: number; step?: number; text: string; onChange: (n: number) => void }) {
  return (
    <label>
      <span>
        {p.name} <b>{p.text}</b>
      </span>
      <input type="range" min={p.low} max={p.high} step={p.step ?? 1} value={p.now} onChange={(e) => p.onChange(Number(e.target.value))} />
    </label>
  );
}

/** How a new prop stands. */
export function PlacingPanel({ prop, placing, onChange }: { prop: string; placing: PropPlacing; onChange: (some: Partial<PropPlacing>) => void }) {
  const game = gameOf(prop);
  return (
    <section className="panel grow" aria-label="Prop">
      <div className="bar title">
        <Icon name="prop" /> New prop
      </div>
      <div className="easy">
        <p className="path">{fileName(prop)}</p>
        {game && (
          <p className="needs-note">
            <Icon name="warn" /> <span>From {game}. Players without that game see a red ERROR sign.</span>
          </p>
        )}
        <div className="named">
          <span>Put it on</span>
          <div className="group" role="group" aria-label="Put it on">
            <button aria-pressed={placing.on === "point"} onClick={() => onChange({ on: "point" })}>
              What I point at
            </button>
            <button aria-pressed={placing.on === "floor"} onClick={() => onChange({ on: "floor" })}>
              Floor only
            </button>
          </div>
        </div>
        <Check name="Back against walls" on={placing.walls} onChange={(walls) => onChange({ walls })} />
        <Check name="Lean with slopes" on={placing.lean} onChange={(lean) => onChange({ lean })} />
        <Check name="Turn each one a bit differently" on={placing.vary} onChange={(vary) => onChange({ vary })} />
        <p className="muted">Scroll to turn it. Keep clicking to place more. Esc stops.</p>
      </div>
    </section>
  );
}

interface RestProps {
  lean: boolean;
  keys: Record<Toward | "fall", string>;
  onLean: (lean: boolean) => void;
  onRest: (way: Toward) => void;
  onFall: () => void;
  onClose: () => void;
}

export function RestMenu({ lean, keys, onLean, onRest, onFall, onClose }: RestProps) {
  const box = useRef<HTMLElement>(null);
  useAway(box, ".drops", onClose);
  const ways: [Toward, string][] = [
    ["down", "Floor below"],
    ["up", "Ceiling above"],
    ["wall", "Nearest wall"],
  ];
  return (
    <section className="look-menu rest-menu" aria-label="Rest against" ref={box} onMouseDown={(e) => (e.target as HTMLElement).closest("input") || e.preventDefault()}>
      <h3>Rest against</h3>
      {ways.map(([way, name]) => (
        <button key={way} onClick={() => onRest(way)}>
          {name} <kbd>{keys[way]}</kbd>
        </button>
      ))}
      <Check name="Lean with slopes" on={lean} onChange={onLean} />
      <h3>Or like in the game</h3>
      <button onClick={onFall}>
        Let them fall <kbd>{keys.fall}</kbd>
      </button>
    </section>
  );
}

interface CardProps {
  fall: Fall;
  onShow: (moment: number) => void;
  onBack: () => void;
  onAgain: () => void;
  onKeep: (moment: number) => void;
}

/** Plays a fall. The slider stops it halfway. */
export function DropCard({ fall, onShow, onBack, onAgain, onKeep }: CardProps) {
  const last = fall.moments - 1;
  const [moment, setAt] = useState(0);
  // A new fall can be shorter than the one before.
  const at = Math.min(moment, last);
  const [playing, setPlaying] = useState(true);
  const now = useRef({ at, onShow, onBack, onKeep });
  now.current = { at, onShow, onBack, onKeep };
  useEffect(() => {
    setAt(0);
    // Someone who does not like movement sees the result right away.
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return setAt(fall.moments - 1), setPlaying(false);
    setPlaying(true);
  }, [fall]);
  useEffect(() => {
    if (!playing) return;
    const start = performance.now();
    let next = 0;
    const tick = () => {
      const moment = Math.min(last, Math.round(((performance.now() - start) / 1000) * 60));
      setAt(moment);
      if (moment < last) next = requestAnimationFrame(tick);
      else setPlaying(false);
    };
    next = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(next);
  }, [playing, last, fall]);
  useEffect(() => now.current.onShow(at), [at, fall]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const enter = e.code === "Enter" || e.code === "NumpadEnter";
      if (document.querySelector("dialog[open]") || (!enter && e.code !== "Escape") || e.repeat) return;
      if (enter && e.target instanceof HTMLElement && e.target.closest("button")) return;
      e.preventDefault();
      e.stopPropagation();
      if (enter) now.current.onKeep(now.current.at);
      else now.current.onBack();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
  const n = fall.asked.length;
  return (
    <section className="place-card drop-card" aria-label="Drop" onMouseDown={(e) => (e.target as HTMLElement).closest("input") || e.preventDefault()}>
      <span>
        Dropping {n === 1 ? "1 prop" : `${n} props`}
        {fall.lost > 0 && <b> {fall.lost === 1 ? "1 falls out of the map, so it stays where it was" : `${fall.lost} fall out of the map, so they stay where they were`}</b>}
      </span>
      <div>
        <button onClick={onBack}>
          <Icon name="undo" size={14} /> Put back
        </button>
        <button onClick={onAgain}>
          <Icon name="play" size={12} /> Drop again
        </button>
        <input type="range" aria-label="Moment" min={0} max={last} value={at} onChange={(e) => (setPlaying(false), setAt(Number(e.target.value)))} />
        <button className="primary" onClick={() => onKeep(at)}>
          Keep
        </button>
      </div>
    </section>
  );
}

const BOUNCES: [number, string][] = [
  [0, "None"],
  [0.35, "Low"],
  [0.7, "Medium"],
  [1, "High"],
];

export function DropPanel({ fall, how, onChange }: { fall: Fall; how: Falling; onChange: (some: Partial<Falling>) => void }) {
  return (
    <section className="panel grow" aria-label="Drop">
      <div className="bar title">
        <Icon name="prop" /> Drop
      </div>
      <div className="easy">
        <p className="muted">They fall, bump into each other and come to rest like in the game.</p>
        <Range name="Bounce" now={how.bounce} low={0} high={1} step={0.05} text={BOUNCES.find(([most]) => how.bounce <= most)![1]} onChange={(bounce) => onChange({ bounce })} />
        <Range name="Push sideways" now={how.push} low={0} high={400} step={10} text={how.push ? String(how.push) : "None"} onChange={(push) => onChange({ push })} />
        <Check name="Let props already there move too" on={how.others} onChange={(others) => onChange({ others })} />
        <div className="named">
          <span>Afterwards</span>
          <div className="group" role="group" aria-label="Afterwards">
            <button aria-pressed={!how.pushed} onClick={() => onChange({ pushed: false })}>
              Stay put
            </button>
            <button aria-pressed={how.pushed} onClick={() => onChange({ pushed: true })}>
              Can be pushed
            </button>
          </div>
        </div>
        {how.pushed && fall.heavy > 0 && <p className="muted">{fall.heavy === fall.asked.length ? "The game never lets players push these." : `The game never lets players push ${fall.heavy} of these.`}</p>}
      </div>
    </section>
  );
}

interface BrushProps {
  brush: Brush;
  mixes: Mixes;
  onChange: (some: Partial<Brush>) => void;
  onMixes: (mixes: Mixes) => void;
  /** Puts the cursor where you search for props. */
  onAdd: () => void;
}

export function BrushPanel({ brush, mixes, onChange, onMixes, onAdd }: BrushProps) {
  const { mix } = brush;
  const shares = percents(mix);
  const [name, setName] = useState<string | null>(null);
  const names = Object.keys(mixes);
  const now = names.find((n) => JSON.stringify(mixes[n].map((m) => [m.model, m.share])) === JSON.stringify(mix.map((m) => [m.model, m.share]))) ?? "";
  const save = () => {
    const as = name?.trim();
    if (as) onMixes({ ...mixes, [as]: mix });
    setName(null);
  };
  return (
    <section className="panel grow" aria-label="Prop brush">
      <div className="bar title">
        <Icon name="scatter" /> Prop brush
        <span className="space" />
        {name === null && (
          <button disabled={!mix.length || !!now} onClick={() => setName(`Mix ${names.length + 1}`)} title="Keep this list of props under a name">
            Save mix
          </button>
        )}
      </div>
      <div className="easy">
        {name !== null && (
          <form className="mix-name" onSubmit={(e) => (e.preventDefault(), save())} onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), setName(null))}>
            <input autoFocus value={name} aria-label="Name of the mix" onChange={(e) => setName(e.target.value)} onFocus={(e) => e.target.select()} />
            <button className="primary">Save</button>
          </form>
        )}
        {names.length > 0 && (
          <div className="mix-name">
            <select value={now} aria-label="Saved mixes" onChange={(e) => e.target.value && onChange({ mix: mixes[e.target.value] })}>
              <option value="">Your mixes</option>
              {names.map((n) => (
                <option key={n}>{n}</option>
              ))}
            </select>
            {now && (
              <button onClick={() => onMixes(Object.fromEntries(Object.entries(mixes).filter(([n]) => n !== now)))} title="Forget this saved mix. The props stay in the list below">
                Forget
              </button>
            )}
          </div>
        )}
        <div className="mix">
          <span className="muted">Paint with</span>
          {mix.map((m, i) => (
            <div key={m.model} title={m.model}>
              <span>{plain(m.model)}</span>
              <input
                type="range"
                min={0}
                max={100}
                value={m.share}
                aria-label={`How often ${plain(m.model)} comes up`}
                onChange={(e) => onChange({ mix: mix.map((x) => (x === m ? { ...m, share: Number(e.target.value) } : x)) })}
              />
              <i>{shares[i]}%</i>
              <button className="quiet" aria-label={`Leave out ${plain(m.model)}`} onClick={() => onChange({ mix: mix.filter((x) => x !== m) })}>
                <Icon name="close" size={11} />
              </button>
            </div>
          ))}
          {!mix.length && <p>Click props below to put them in this list.</p>}
          <button onClick={onAdd}>+ Add a prop</button>
        </div>
        {/* Even steps for the eye: doubling is always the same distance. */}
        <Range name="Brush size" now={Math.log2(brush.size)} low={Math.log2(SIZES[0])} high={Math.log2(SIZES[1])} step={0.05} text={String(brush.size)} onChange={(n) => onChange({ size: Math.round(2 ** n) })} />
        <Range name="Room between them" now={brush.gap} low={0} high={256} step={2} text={String(brush.gap)} onChange={(gap) => onChange({ gap })} />
        <Check name="Turn them" on={brush.turn} onChange={(turn) => onChange({ turn })} />
        <Check name="Lean with the ground" on={brush.lean} onChange={(lean) => onChange({ lean })} />
        <Check name="Only on this surface" on={brush.same} onChange={(same) => onChange({ same })} />
      </div>
    </section>
  );
}
