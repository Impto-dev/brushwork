// Holes in the map: a short panel, a list with every way out, and a note when a change opens the map.
import { useCallback, useEffect, useRef, useState } from "react";
import { Icon } from "./Icon";
import type { MapData } from "./map";
import { countText, justOpened, mapLeaks, pointOn, wordsFor, type Hole, type Leaks } from "./leaks";
import type { Prefs } from "./prefs";
import type { Shown } from "./room";
import type { Vec3 } from "./map";
import { useAway } from "./useAway";

export interface Holes {
  leaks: Leaks | null;
  /** Looking right now. */
  busy: boolean;
  /** A change opened the map: the version it was found in, and the last one that was closed. */
  opened: { version: number; closed: number } | null;
  /** This map was closed at some moment. */
  wasClosed: boolean;
  look: () => void;
  forget: () => void;
}

/** Looks for holes a moment after each change. */
export function useHoles(shown: { map: MapData; fresh: boolean } | null, version: number, on: boolean): Holes {
  const [leaks, setLeaks] = useState<Leaks | null>(null);
  const [busy, setBusy] = useState(false);
  const [opened, setOpened] = useState<Holes["opened"]>(null);
  const [wasClosed, setWasClosed] = useState(false);
  const last = useRef<{ leaks: Leaks; version: number } | null>(null);
  const now = useRef(version);
  now.current = version;
  const look = useCallback(() => {
    const mine = now.current;
    setBusy(true);
    mapLeaks()
      .then((l) => {
        // Another look is on its way, or the map changed in the meantime.
        if (!l || mine !== now.current) return;
        if (last.current && justOpened(last.current.leaks, l)) setOpened({ version: mine, closed: last.current.version });
        else if (!l.holes.length) setOpened(null);
        if (l.ready && !l.holes.length) setWasClosed(true);
        last.current = { leaks: l, version: mine };
        setLeaks(l);
        setBusy(false);
      })
      .catch(() => setBusy(false));
  }, []);
  useEffect(() => {
    if (!shown?.fresh) return;
    last.current = null;
    setLeaks(null);
    setOpened(null);
    setWasClosed(false);
    setBusy(false);
  }, [shown]);
  useEffect(() => {
    if (!shown || !on) return;
    const timer = setTimeout(look, 500);
    return () => clearTimeout(timer);
  }, [shown, on, look]);
  // When nobody looks, what was found is soon about an older map.
  useEffect(() => {
    if (on) return;
    last.current = null;
    setLeaks(null);
    setOpened(null);
    setBusy(false);
  }, [on]);
  const forget = useCallback(() => setOpened(null), []);
  return { leaks, busy, opened, wasClosed, look, forget };
}

export function HoleChip({ leaks, on, open, onOpen }: { leaks: Leaks | null; on: boolean; open: boolean; onOpen: () => void }) {
  const bad = !!leaks?.holes.length;
  return (
    <button className={`room-chip ${bad ? "hot" : ""}`} aria-pressed={open} title="Holes let the outside in, and then Garry's Mod can't light the map" onClick={onOpen}>
      {!on ? "Look for holes" : !leaks ? "Looking for holes…" : leaks.ready || bad ? countText(leaks) : "No walls to check yet"}
    </button>
  );
}

/** Tells you right after the change that did it. */
export function OpenedNote({ hole, onFix, onShow, onUndo, onClose }: { hole: Hole; onFix: () => void; onShow: () => void; onUndo: (() => void) | null; onClose: () => void }) {
  const { title, fix } = wordsFor(hole);
  return (
    <p className="note" role="status">
      <Icon name="warn" />
      <span>That opened the map. {title}.</span>
      <button className="primary" onClick={fix ? onFix : onShow}>
        {fix ?? "Show me"}
      </button>
      {onUndo && <button onClick={onUndo}>Undo</button>}
      <button aria-label="Close message" onClick={onClose}>
        <Icon name="close" size={11} />
      </button>
    </p>
  );
}

interface PanelProps {
  holes: Holes;
  /** Whether it looks by itself. */
  on: boolean;
  picked: number;
  onPick: (n: number) => void;
  onFix: (h: Hole) => void;
  onClose: () => void;
}

/** One hole and the button that closes it. */
export function HolePanel({ holes: { leaks }, picked, onPick, onFix, onClose }: PanelProps) {
  const list = leaks?.holes ?? [];
  const hole = list[picked];
  const words = hole && wordsFor(hole);
  return (
    <section className="panel grow" aria-label="Holes in the map">
      <div className="bar title">
        <Icon name={hole ? "warn" : "ok"} /> {hole ? "The map has a hole" : "Holes in the map"}
        <span className="space" />
        {list.length > 1 && (
          <span className="muted">
            {picked + 1} of {list.length}
          </span>
        )}
      </div>
      <div className="easy holes">
        {hole && words ? (
          <>
            <b className="big">{words.title}</b>
            <p className="muted">{words.help}</p>
            {words.fix && (
              <button className="primary" onClick={() => onFix(hole)}>
                {words.fix}
              </button>
            )}
            <button className={words.fix ? "" : "primary"} onClick={() => onPick(picked)}>
              Go there
            </button>
            {list.length > 1 && <button onClick={() => onPick((picked + 1) % list.length)}>Next one</button>}
          </>
        ) : (
          <State leaks={leaks} />
        )}
        <button onClick={onClose}>{hole ? "Not now" : "Close"}</button>
      </div>
    </section>
  );
}

function State({ leaks }: { leaks: Leaks | null }) {
  if (!leaks) return <p className="muted">Looking…</p>;
  if (!leaks.ready) return <p className="muted">There is nothing to check yet. Build a room and put a light or a player start in it.</p>;
  return (
    <p className="good" role="status">
      <Icon name="ok" /> The map is closed all around.
    </p>
  );
}

/** Every way out, each with what solves it. */
export function HolesPanel({ holes: { leaks, busy, look }, on, picked, onPick, onFix, onClose }: PanelProps) {
  const list = leaks?.holes ?? [];
  const hole = list[picked];
  return (
    <section className="panel grow" aria-label="Holes in the map">
      <div className="bar title">
        <Icon name="find" /> Holes
        <span className="space" />
        <button disabled={busy} onClick={look}>
          {busy ? "Looking…" : "Look again"}
        </button>
        <button className="quiet" onClick={onClose}>
          Close
        </button>
      </div>
      <div className="easy holes">
        {!list.length && <State leaks={leaks} />}
        {list.map((h, i) => {
          const words = wordsFor(h);
          return (
            <div className="with-fix" key={i}>
              <button className="hole" aria-pressed={i === picked} title="Go there" onClick={() => onPick(i)}>
                <Icon name="warn" />
                <span>
                  <b>{words.short}</b>
                  {h.fill && <small>{h.fill.material}</small>}
                </span>
              </button>
              {words.fix && <button onClick={() => onFix(h)}>{h.kind === "gap" ? "Close it" : words.fix}</button>}
            </div>
          );
        })}
        {hole && <p className="muted">{wordsFor(hole).help}</p>}
        {leaks?.more && <p className="muted">There may be more. Solve these first.</p>}
        <p className="muted">{on ? "Brushwork looks after every change." : "Brushwork looks only while this is open. You can change that in Settings."} A build checks it again with the game's own tools.</p>
      </div>
    </section>
  );
}

/** A slider along the way out. */
export function FollowBar({ hole, onAt }: { hole: Hole; onAt: (p: Vec3, go: boolean) => void }) {
  const [part, setPart] = useState(0);
  const [playing, setPlaying] = useState(false);
  const say = useRef(onAt);
  say.current = onAt;
  useEffect(() => {
    setPart(0);
    setPlaying(false);
  }, [hole]);
  useEffect(() => {
    if (!playing) return;
    const start = performance.now() - part * 5000;
    let frame = 0;
    const step = (t: number) => {
      const now = Math.min(1, (t - start) / 5000);
      setPart(now);
      say.current(pointOn(hole.way, now), true);
      if (now < 1) frame = requestAnimationFrame(step);
      else setPlaying(false);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
    // Starting again from the slider is what play is for.
  }, [playing, hole]);
  return (
    <div className="follow" role="group" aria-label="Follow the way out">
      <button onClick={() => (part >= 1 && setPart(0), setPlaying(!playing))}>
        <Icon name={playing ? "stop" : "play"} size={12} /> {playing ? "Stop" : "Follow the way out"}
      </button>
      <span>Inside</span>
      <input
        type="range"
        min={0}
        max={1}
        step={0.005}
        value={part}
        aria-label="Place on the way out"
        onChange={(e) => {
          const now = Number(e.target.value);
          setPlaying(false);
          setPart(now);
          onAt(pointOn(hole.way, now), true);
        }}
      />
      <span>Outside</span>
    </div>
  );
}

/** What each person wants to see, in both modes. */
export function SettingsMenu({ as, onAs, prefs, onPrefs, onClose }: { as: Shown; onAs: (as: Shown) => void; prefs: Prefs; onPrefs: (p: Prefs) => void; onClose: () => void }) {
  const box = useRef<HTMLElement>(null);
  useAway(box, ".settings", onClose);
  const tick = (key: "look" | "tell" | "warn", text: string, off = false) => (
    <label className="check">
      <input type="checkbox" checked={prefs[key] && !off} disabled={off} onChange={(e) => onPrefs({ ...prefs, [key]: e.target.checked })} /> {text}
    </label>
  );
  return (
    <section className="look-menu settings-menu" aria-label="Settings" ref={box}>
      <b>Settings</b>
      <h3>Holes in the map</h3>
      {tick("look", "Look for holes while I work")}
      {tick("tell", "Tell me when a change opens the map", !prefs.look)}
      <h3>Room left in the map</h3>
      {tick("warn", "Warn me when it is nearly full")}
      <div className="setting">
        <span>Show it as</span>
        <div className="group" role="group" aria-label="Show room left as">
          <button aria-pressed={as === "percent"} onClick={() => onAs("percent")}>
            Percent
          </button>
          <button aria-pressed={as === "number"} onClick={() => onAs("number")}>
            Numbers
          </button>
        </div>
      </div>
      <h3>How much the panels show</h3>
      <div className="setting">
        <div className="group" role="group" aria-label="Panels">
          {(
            [
              ["mode", "Fits the mode"],
              ["short", "Short"],
              ["full", "Everything"],
            ] as const
          ).map(([id, name]) => (
            <button key={id} aria-pressed={prefs.panels === id} onClick={() => onPrefs({ ...prefs, panels: id })}>
              {name}
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}

