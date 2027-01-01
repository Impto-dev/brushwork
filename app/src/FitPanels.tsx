// A map that is too big to build: one button in Beginner, a list to choose from in Advanced.
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { after, countedIn, doingText, fewest, fitToProps, isBig, isTried, mapFit, stopFit, tooMuch, type Doing, type Fit, type Piece } from "./fit";
import { Icon } from "./Icon";
import type { Opened } from "./commands";
import type { MapData } from "./map";
import { brushesText, mapRoom, percent, shortName, type Built, type Room, type Shown } from "./room";

/** Without a message when it can't be counted, or for a map that was just made to fit. */
type How = "quiet" | "likely";

export interface Fitting {
  /** What was found for the map as it is now, or for the one before the last changes. */
  fit: Fit | null;
  /** The same, to add later changes to. */
  counted: Built | null;
  doing: Doing | null;
  /** The version of the map that was made to fit, and the one before. */
  made: number | null;
  count: (how?: How) => Promise<void>;
  make: (pieces: Piece[]) => Promise<void>;
  /** Counts the next map that is opened, if it is big. */
  expect: () => void;
  stop: () => void;
}

interface Uses {
  shown: { map: MapData; fresh: boolean } | null;
  version: number;
  onShow: (map: Opened) => void;
  onSay: (text: string, bad: boolean) => void;
}

/** Has the game's compiler count the map, and remembers the answer for each version of it. */
export function useFit({ shown, version, onShow, onSay }: Uses): Fitting {
  const [all, setAll] = useState<Map<number, { fit: Fit; counted: Built }>>(new Map());
  const [last, setLast] = useState<number | null>(null);
  const [doing, setDoing] = useState<Doing | null>(null);
  const [made, setMade] = useState<number | null>(null);
  const now = useRef({ version, onShow, onSay, doing });
  now.current = { version, onShow, onSay, doing };
  /** Goes up with every map that is opened, and with every new job. */
  const job = useRef(0);
  const expected = useRef(false);

  useEffect(() => {
    const heard = listen<Doing>("fitting", (e) => setDoing((d) => d && e.payload));
    return () => void heard.then((stop) => stop());
  }, []);

  const count = useCallback(async (how?: How) => {
    const mine = ++job.current;
    const at = now.current.version;
    setDoing({ step: "count", tries: null });
    try {
      const [fit, guess] = await Promise.all([mapFit(how === "likely"), mapRoom()]);
      if (mine !== job.current || !fit) return;
      setAll((a) => new Map(a).set(at, { fit, counted: countedIn(fit, guess, Date.now()) }));
      setLast(at);
    } catch (e) {
      // A build says the same with more words.
      if (mine === job.current && how !== "quiet") now.current.onSay(String(e), true);
    } finally {
      if (mine === job.current) setDoing(null);
    }
  }, []);

  const make = useCallback(
    async (pieces: Piece[]) => {
      const mine = ++job.current;
      setDoing({ step: "props", done: 0, of: 0 });
      try {
        const opened = await fitToProps(pieces);
        if (mine !== job.current) return;
        now.current.onShow(opened);
        const next = opened.about.versions.at(-1)?.[0] ?? 0;
        now.current.version = next;
        setMade(next);
        await count("likely");
      } catch (e) {
        if (mine === job.current && String(e) !== "Stopped.") now.current.onSay(String(e), true);
      } finally {
        if (mine === job.current) setDoing(null);
      }
    },
    [count],
  );

  useEffect(() => {
    if (!shown?.fresh) return;
    job.current++;
    if (now.current.doing) void stopFit(now.current.doing);
    setAll(new Map());
    setLast(null);
    setDoing(null);
    setMade(null);
    if (!expected.current) return;
    expected.current = false;
    let here = true;
    void mapRoom().then((room: Room) => here && isBig(room) && void count("quiet"), () => {});
    return () => {
      here = false;
    };
  }, [shown, count]);

  const found = all.get(version) ?? (last === null ? undefined : all.get(last));
  return {
    fit: found?.fit ?? null,
    counted: found?.counted ?? null,
    doing,
    made: made !== null && made === version ? made : null,
    count,
    make,
    expect: useCallback(() => void (expected.current = true), []),
    stop: useCallback(() => {
      const doing = now.current.doing;
      if (!doing) return;
      void stopFit(doing);
      // A count leaves nothing behind, so nobody has to wait for it. Props have to be cleaned up first.
      if (doing.step === "count") {
        job.current++;
        setDoing(null);
      }
    }, []),
  };
}

/** At the top of the view. */
export function FitNote({ fitting: { fit, doing, stop }, onFix, onLater }: { fitting: Fitting; onFix: () => void; onLater: () => void }) {
  if (doing)
    return (
      <p className="note" role="status">
        {doingText(doing)}…<button onClick={stop}>Stop</button>
      </p>
    );
  if (!fit || fit.fits) return null;
  return (
    <p className="note too-big" role="alert">
      <Icon name="warn" />
      <span>
        <b>This map is too big to build.</b> It needs {tooMuch(fit)} more corners than the game allows.
      </span>
      <button className="primary" onClick={onFix}>
        {fit.enough === null ? "See why" : "Make it fit"}
      </button>
      <button onClick={onLater}>Later</button>
    </p>
  );
}

interface PanelProps {
  fitting: Fitting;
  /** Something else is being done, such as a build. */
  busy: boolean;
  onShow: (keys: number[]) => void;
  onBack: () => void;
  onClose: () => void;
}

const number = (n: number) => n.toLocaleString("en");
const groups = (n: number) => (n === 1 ? "1 group" : `${number(n)} groups`);
const keysOf = (pieces: Piece[]) => pieces.flatMap((p) => p.keys);
const level = (used: number, most: number) => (used > most ? "hot" : used > most * 0.8 ? "mid" : "");

const Meter = ({ used, most }: { used: number; most: number }) => (
  <span className="meter">
    <i className={level(used, most)} style={{ width: `${Math.min(100, (used / most) * 100)}%` }} />
  </span>
);

/** What is being done, with a way to stop it. */
function Working({ doing, stop }: { doing: Doing; stop: () => void }) {
  return (
    <div className="working" role="status">
      <span>{doingText(doing)}…</span>
      {doing.step === "props" && doing.of > 0 ? <progress max={doing.of} value={doing.done} aria-label="Props" /> : <progress aria-label="Counting" />}
      <small className="muted">{doing.step === "props" ? "A model is made for each." : "This can take a minute or two. You can look around meanwhile."}</small>
      <button onClick={stop}>Stop</button>
    </div>
  );
}

function Done({ fit, onBack, onClose }: { fit: Fit; onBack: (() => void) | null; onClose: () => void }) {
  return (
    <>
      <div className="limit">
        <span>Corners</span>
        <span className={level(fit.corners, fit.most) || "muted"}>{percent(fit.corners, fit.most)}</span>
        <Meter used={fit.corners} most={fit.most} />
      </div>
      <p role="status">{onBack ? "It fits now. GMod's own tool counted it. You can press Play." : "It fits. GMod's own tool counted it."}</p>
      <button className="primary" onClick={onClose}>
        {onBack ? "Keep it" : "Close"}
      </button>
      {onBack && <button onClick={onBack}>Put it back</button>}
    </>
  );
}

const CANT = "Turning small shapes into props is not enough for this map. Delete a part you don't need, such as a building or some rooms, and count again.";

/** For Beginner. */
export function TooBigPanel({ fitting, busy, onShow, onBack, onClose }: PanelProps) {
  const { fit, doing, made, count, make, stop } = fitting;
  const pick = fit?.enough ? fit.pieces.slice(0, fit.enough) : [];
  const then = fit ? after(fit, fewest(fit)) : 0;
  return (
    <section className="panel grow" aria-label="Make the map fit">
      <div className="bar title">
        <Icon name={fit?.fits ? "ok" : "warn"} /> {fit?.fits ? "The map fits" : doing?.step === "count" ? "Does it fit?" : fit ? "Too big to build" : "Does it fit?"}
      </div>
      <div className="easy room">
        {doing ? (
          <Working {...{ doing, stop }} />
        ) : !fit ? (
          <>
            <p className="muted">The map has not been counted yet.</p>
            <button className="primary" disabled={busy} onClick={() => void count()}>
              Count it
            </button>
            <button onClick={onClose}>Close</button>
          </>
        ) : fit.fits ? (
          <Done fit={fit} onBack={made === null ? null : onBack} onClose={onClose} />
        ) : (
          <>
            <div className="limit">
              <span>Corners</span>
              <span className="hot">{percent(fit.corners, fit.most)}</span>
              <Meter used={fit.corners} most={fit.most} />
            </div>
            <p className="muted">You can look around and change things, but Play won't work until it fits.</p>
            {pick.length ? (
              <div className="users">
                <b>Brushwork can fix this</b>
                <p className="muted">It turns {groups(pick.length)} of small shapes into props. They look almost the same, and players still bump into them. When you try the map out with a quick build, they look flat and darker. With the best light, which sharing always uses, they match.</p>
                <div className="limit">
                  <span>Corners</span>
                  <span className={level(then, fit.most)}>
                    {percent(fit.corners, fit.most)} → {percent(then, fit.most)}
                  </span>
                  <Meter used={then} most={fit.most} />
                </div>
                <small className="muted">Tried with GMod's own tool: this is enough.</small>
                <button className="primary" disabled={busy} onClick={() => void make(pick)}>
                  Make it fit
                </button>
                <button onClick={() => onShow(keysOf(pick))}>Show me what changes</button>
                <small className="muted">Takes a few minutes. One undo puts everything back.</small>
              </div>
            ) : (
              <>
                <p>{CANT}</p>
                <button className="primary" disabled={busy} onClick={() => void count()}>
                  Count again
                </button>
              </>
            )}
            <button onClick={onClose}>Not now</button>
          </>
        )}
      </div>
    </section>
  );
}

/** How many of the picked ones, and of the others, get a line of their own. */
const LINES = 4;

interface Row {
  title: string;
  about: string;
  /** Places in the list of pieces. */
  all: number[];
}

/** For Advanced: which shapes become props. */
export function FitPanel({ fitting, busy, as, onShow, onBack, onClose }: PanelProps & { as: Shown }) {
  const { fit, doing, made, count, make, stop } = fitting;
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [each, setEach] = useState(false);
  useEffect(() => setPicked(fit ? fewest(fit) : new Set()), [fit]);
  const then = fit ? after(fit, picked) : 0;
  const some = fit ? fit.pieces.filter((_, i) => picked.has(i)) : [];
  const range = (from: number, to: number) => Array.from({ length: Math.max(0, to - from) }, (_, i) => from + i);
  const rows = (): Row[] => {
    if (!fit) return [];
    const one = (i: number): Row => ({ title: brushesText(fit.pieces[i].count), about: `Mostly ${shortName(fit.pieces[i].name)}`, all: [i] });
    const total = fit.pieces.length;
    if (each || total <= LINES + 2) return range(0, total).map(one);
    const end = fit.enough ?? total;
    const out = range(0, Math.min(LINES, end)).map(one);
    const more = (from: number, to: number, kind: string, about: string) => to > from && out.push({ title: `${groups(to - from).replace(" ", ` ${kind} `)}`, about, all: range(from, to) });
    more(LINES, end, "more", "Also needed to make it fit");
    more(Math.max(LINES, end), total, "smaller", "Only if you want more room to build");
    return out;
  };
  const saves = (r: Row) => r.all.reduce((sum, i) => sum + fit!.pieces[i].corners, 0);
  const toggle = (r: Row, on: boolean) =>
    setPicked((p) => {
      const next = new Set(p);
      for (const i of r.all) next[on ? "add" : "delete"](i);
      return next;
    });
  const show = (n: number, most: number) => (as === "number" ? number(n) : percent(n, most));
  return (
    <section className="panel grow" aria-label="Make the map fit">
      <div className="bar title">
        <Icon name="measure" /> Make it fit
        <span className="space" />
        <button className="quiet" onClick={onClose}>
          Close
        </button>
      </div>
      <div className="easy room">
        {doing ? (
          <Working {...{ doing, stop }} />
        ) : !fit ? (
          <>
            <p className="muted">GMod's own tool can count the map before you build it.</p>
            <button className="primary" disabled={busy} onClick={() => void count()}>
              Count it
            </button>
          </>
        ) : fit.fits ? (
          <Done fit={fit} onBack={made === null ? null : onBack} onClose={onClose} />
        ) : (
          <>
            <div className="limit">
              <span>Corners</span>
              <span className={level(then, fit.most)}>
                {show(fit.corners, fit.most)} → {show(then, fit.most)}
                {as === "number" && ` of ${number(fit.most)}`}
              </span>
              <Meter used={then} most={fit.most} />
            </div>
            <p className="muted">
              About {number(fit.corners)} now, and about {number(then)} after these changes. {isTried(fit, picked) ? "GMod's own tool says that is enough." : fit.enough === null ? CANT : "This choice was not tried yet."}
            </p>
            {!!fit.pieces.length && (
              <div className="users">
                <div className="head">
                  <b>Turn into props</b>
                  <span className="muted">Corners saved, about</span>
                </div>
                {rows().map((r) => {
                  const on = r.all.filter((i) => picked.has(i)).length;
                  return (
                    <div className="fit-row" key={r.all[0]} data-on={on === r.all.length || undefined}>
                      <input
                        type="checkbox"
                        aria-label={`${r.title}, ${r.about}`}
                        checked={on === r.all.length}
                        ref={(box) => {
                          if (box) box.indeterminate = on > 0 && on < r.all.length;
                        }}
                        onChange={(e) => toggle(r, e.target.checked)}
                      />
                      <button title="Select it and go there" onClick={() => onShow(keysOf(r.all.map((i) => fit.pieces[i])))}>
                        <b>{r.title}</b>
                        <small>{r.about}</small>
                      </button>
                      <span className="saves">{number(saves(r))}</span>
                    </div>
                  );
                })}
                <div className="fit-pick">
                  {fit.enough !== null && <button onClick={() => setPicked(fewest(fit))}>Pick the fewest that fit</button>}
                  <button onClick={() => setPicked(new Set(range(0, fit.pieces.length)))}>All</button>
                  {fit.pieces.length > LINES + 2 && <button onClick={() => setEach(!each)}>{each ? "Show less" : "Show each"}</button>}
                </div>
              </div>
            )}
            <button className="primary" disabled={busy || !some.length} onClick={() => void make(some)}>
              Change these, then count again
            </button>
            <button disabled={busy} onClick={() => void count()}>
              Count again
            </button>
            <small className="muted">One undo puts everything back.</small>
          </>
        )}
      </div>
    </section>
  );
}
