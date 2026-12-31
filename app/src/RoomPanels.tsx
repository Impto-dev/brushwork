// How full the map is: one warning in Beginner, every limit in Advanced.
import { useEffect, useMemo, useRef, useState } from "react";
import type { Build } from "./Build";
import { Icon } from "./Icon";
import type { MapData } from "./map";
import { amount, brushesText, DONE, fixAll, fixGroup, fullestFirst, fullness, KINDS, level, levelOf, mapRoom, roomNow, shortName, usersOf, warning, type Built, type By, type Count, type Fix, type Group, type Room, type Shown, type What } from "./room";
import { Picture } from "./Shelf";
import { useAway } from "./useAway";

export interface MapRoom {
  room: Room;
  built: Built | null;
  /** The fullest first. */
  now: Count[];
}

/** Looks at the map a moment after each change, and remembers what the game counted. */
export function useRoom(shown: { map: MapData; fresh: boolean } | null, { step, result }: Build): MapRoom | null {
  const [room, setRoom] = useState<Room | null>(null);
  const [built, setBuilt] = useState<Built | null>(null);
  /** Goes up with every map that is opened. */
  const opened = useRef(0);
  const atBuild = useRef<{ opened: number; guess: Promise<Room | null> } | null>(null);
  useEffect(() => {
    if (!shown?.fresh) return;
    opened.current++;
    setRoom(null);
    setBuilt(null);
  }, [shown]);
  useEffect(() => {
    if (!shown) return;
    let here = true;
    const timer = setTimeout(() => void mapRoom().then((r) => here && setRoom(r), () => {}), 600);
    return () => {
      here = false;
      clearTimeout(timer);
    };
  }, [shown]);
  const working = !!step;
  useEffect(() => {
    if (working) atBuild.current = { opened: opened.current, guess: mapRoom().catch(() => null) };
  }, [working]);
  useEffect(() => {
    const at = atBuild.current;
    if (!result?.counted.length || at?.opened !== opened.current) return;
    const time = Date.now();
    void at.guess.then((guess) => guess && at.opened === opened.current && setBuilt({ counted: result.counted, guess, time }));
  }, [result]);
  return useMemo(() => room && { room, built, now: roomNow(room, built) }, [room, built]);
}

/** One line in the bar at the bottom, only when something is nearly full. */
export function RoomChip({ count, as, open, onOpen }: { count: Count; as: Shown; open: boolean; onOpen: () => void }) {
  return (
    <button className={`room-chip ${levelOf(count)}`} aria-pressed={open} title="See what uses the most" onClick={onOpen}>
      {warning(count, as)}
    </button>
  );
}

const Meter = ({ count }: { count: Count }) => (
  <span className="meter">
    <i className={levelOf(count)} style={{ width: `${Math.min(100, fullness(count) * 100)}%` }} />
  </span>
);

interface PanelProps extends MapRoom {
  as: Shown;
  /** A fix is being done. */
  busy: boolean;
  onShow: (keys: number[]) => void;
  onFix: (fix: Fix) => void;
  onClose: () => void;
}

function User({ group, size, most, as, at, onClick }: { group: Group; size: number; most: number; as: Shown; at: boolean; onClick: () => void }) {
  const brushes = brushesText(group.count);
  return (
    <button className="user" aria-pressed={at} onClick={onClick} title="Select it and go there">
      {group.by === "class" ? <Icon name="entity" /> : <Picture kind="material" name={group.name} />}
      <span>
        <b>{group.by === "class" ? group.name : group.by === "texture" ? shortName(group.name) : brushes}</b>
        <small title={group.name}>{group.by === "class" ? `${group.count} in the map` : group.by === "texture" ? brushes : `Mostly ${shortName(group.name)}`}</small>
      </span>
      <span className="muted">{amount(size, most, as)}</span>
    </button>
  );
}

const same = (a: Group, b: Group | null) => !!b && a.by === b.by && a.name === b.name && a.keys[0] === b.keys[0];

/** For Beginner: what is nearly full, what uses the most, and one thing to do about it. */
export function FullPanel({ room, now, as, busy, tried, onShow, onFix, onKeep, onBack, onClose }: PanelProps & { tried: Fix["do"] | null; onKeep: () => void; onBack: () => void }) {
  const [picked, setPicked] = useState<Group | null>(null);
  const count = now[0];
  const kind = KINDS[count.what];
  const users = kind.by.length ? usersOf(room, count.what, kind.by[0]).slice(0, 5) : [];
  const target = users.find((u) => same(u.group, picked))?.group ?? users.find((u) => u.group.prop)?.group ?? null;
  const all = fixAll(room, count.what);
  const one = target && fixGroup(target, count.what);
  const full = !!levelOf(count);
  return (
    <section className="panel grow" aria-label="Room in the map">
      <div className="bar title">
        <Icon name={full ? "warn" : "ok"} /> {full ? "The map is getting full" : "There is enough room"}
      </div>
      <div className="easy room">
        <div className="limit">
          <span>{kind.name}</span>
          <span className={levelOf(count) || "muted"}>{level(count, as)}</span>
          <Meter count={count} />
        </div>
        {tried ? (
          <>
            <p role="status">{DONE[tried]}</p>
            <button className="primary" onClick={onKeep}>
              Keep it
            </button>
            <button disabled={busy} onClick={onBack}>
              Put it back
            </button>
          </>
        ) : (
          <>
            <p className="muted">{kind.why} When this is full, the map can't be {count.what === "live" ? "played" : "built"}.</p>
            {!!users.length && (
              <div className="users">
                <b>These use the most</b>
                {users.map(({ group, size }) => (
                  <User key={`${group.name} ${group.keys[0]}`} {...{ group, size, as }} most={count.most} at={!!one && same(group, target)} onClick={() => (setPicked(group), onShow(group.keys))} />
                ))}
              </div>
            )}
            {one && (
              <>
                <b>Turn {brushesText(target.count)} into a prop?</b>
                <p className="muted">It looks almost the same, and players still bump into it. Light on it can look a little rougher.</p>
              </>
            )}
            {(one || all) && (
              <button className="primary" disabled={busy} onClick={() => onFix(one ?? all!.fix)}>
                {busy ? "Working on it…" : one ? "Show me first" : all!.label}
              </button>
            )}
            <button onClick={onClose}>{full ? "Not now" : "Close"}</button>
          </>
        )}
      </div>
    </section>
  );
}

const BY: Record<By, string> = { thing: "By thing", texture: "By texture", class: "By kind" };

/** For Advanced: every limit, and what uses the one you pick. */
export function RoomPanel({ room, built, now, as, busy, onShow, onFix, onClose }: PanelProps) {
  const [real, setReal] = useState(false);
  const [all, setAll] = useState(false);
  const [picked, setPicked] = useState<What | null>(null);
  const [by, setBy] = useState<By>("thing");
  const [at, setAt] = useState<Group | null>(null);
  const list = real && built ? fullestFirst(built.counted) : now;
  // The six fullest, and the rest only when there is something to see.
  const shown = all ? list : list.filter((c, i) => i < 6 || fullness(c) >= 0.15 || c.what === picked);
  const count = list.find((c) => c.what === picked) ?? list[0];
  const kind = KINDS[count.what];
  const way = kind.by.includes(by) ? by : kind.by[0];
  const users = way ? usersOf(room, count.what, way).slice(0, 12) : [];
  const whole = fixAll(room, count.what);
  return (
    <section className="panel grow" aria-label="Room left">
      <div className="bar title">
        <Icon name="measure" /> Room left
        <span className="space" />
        <div className="group" role="group" aria-label="Where the numbers come from">
          <button aria-pressed={real && !!built} disabled={!built} onClick={() => setReal(true)} title={built ? "What is really in the map you built last" : "Build the map first"}>
            Last build
          </button>
          <button aria-pressed={!real || !built} onClick={() => setReal(false)} title="An estimate of the map as it is now">
            Now
          </button>
        </div>
        <button className="quiet" onClick={onClose}>
          Close
        </button>
      </div>
      <div className="easy room">
        <div className="limits">
          {shown.map((c) => (
            <button key={c.what} className="limit" aria-pressed={c === count} onClick={() => setPicked(c.what)} title={KINDS[c.what].why}>
              <span>{KINDS[c.what].name}</span>
              <span className={levelOf(c) || "muted"}>{level(c, as)}</span>
              <Meter count={c} />
            </button>
          ))}
        </div>
        {(all || shown.length < list.length) && <button onClick={() => setAll(!all)}>{all ? "Show less" : `Show ${list.length - shown.length} more`}</button>}
        <p className="muted">
          {real && built
            ? `Counted by GMod's own tools at ${new Date(built.time).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}.`
            : built
              ? "The last build, plus what you changed since then. T-junctions and spaces to look through change only when you build."
              : "An estimate. Big open maps have more corners and faces than this. Build once for the real numbers, and for T-junctions and spaces to look through."}
        </p>
        <div className="users">
          <div className="head">
            <b>{users.length ? "What uses the most" : kind.name}</b>
            {kind.by.length > 1 && (
              <select value={way} aria-label="Group by" onChange={(e) => setBy(e.target.value as By)}>
                {kind.by.map((b) => (
                  <option key={b} value={b}>
                    {BY[b]}
                  </option>
                ))}
              </select>
            )}
          </div>
          {!users.length && <p className="muted">{kind.why}</p>}
          {users.map(({ group, size }) => {
            const fix = fixGroup(group, count.what);
            return (
              <div className="with-fix" key={`${group.by} ${group.name} ${group.keys[0]}`}>
                <User {...{ group, size, as }} most={count.most} at={same(group, at)} onClick={() => (setAt(group), onShow(group.keys))} />
                {fix && (
                  <button disabled={busy} title="Turn it into a prop. Light on it can look a little rougher." onClick={() => onFix(fix)}>
                    To prop
                  </button>
                )}
              </div>
            );
          })}
        </div>
        {whole && (
          <button className="primary" disabled={busy} onClick={() => onFix(whole.fix)}>
            {whole.label}
          </button>
        )}
      </div>
    </section>
  );
}

/** Settings that both modes share. */
export function SettingsMenu({ as, onAs, onClose }: { as: Shown; onAs: (as: Shown) => void; onClose: () => void }) {
  const box = useRef<HTMLElement>(null);
  useAway(box, ".settings", onClose);
  return (
    <section className="look-menu settings-menu" aria-label="Settings" ref={box}>
      <b>Settings</b>
      <div className="setting">
        <span>Show room left as</span>
        <div className="group" role="group" aria-label="Show room left as">
          <button aria-pressed={as === "percent"} onClick={() => onAs("percent")}>
            Percent
          </button>
          <button aria-pressed={as === "number"} onClick={() => onAs("number")}>
            Numbers
          </button>
        </div>
      </div>
      <p>{as === "percent" ? "Like “Corners 86% full”." : "Like “Corners 56,400 of 65,536”."}</p>
    </section>
  );
}
