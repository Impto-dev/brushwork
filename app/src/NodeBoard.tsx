// What sets off what, as boxes with lines between them.
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { allLinked, board, HEAD, linkedWith, MOST, strandPath, WIDE, type Box, type Places } from "./board";
import { Icon, type IconName } from "./Icon";
import { called, idOf, SOUNDS, type Wiring } from "./links";
import type { EntityClass } from "./map";
import { useAway } from "./useAway";
import type { Logic } from "./useLogic";
import type { Selection } from "./viewport/tools";

/** Things that only make sense together with others, so you add them here. */
const ADDS: [string, IconName, string, string, [string, string][]][] = [
  ["ambient_generic", "sound", "Sound", "Plays when it is told to", [["message", SOUNDS[0][0]], ["health", "10"], ["radius", "1250"], ["pitch", "100"], ["spawnflags", "48"]]],
  ["game_text", "text", "Text", "Shows words on the screen", [["message", "Hello!"], ["x", "-1"], ["y", "0.4"], ["color", "255 255 255"], ["fadein", "0.2"], ["fadeout", "0.5"], ["holdtime", "3"], ["channel", "1"], ["spawnflags", "1"]]],
  ["logic_timer", "clock", "Timer", "Goes off again and again", [["RefireTime", "5"], ["StartDisabled", "0"]]],
  ["logic_relay", "nodes", "Relay", "Sets off many things at once", [["StartDisabled", "0"], ["spawnflags", "2"]]],
  ["math_counter", "nodes", "Counter", "Goes off after a number of times", [["startvalue", "0"], ["min", "0"], ["max", "3"], ["StartDisabled", "0"]]],
  ["logic_branch", "nodes", "Yes or no", "Remembers one of two, and tells you when asked", [["InitialValue", "0"]]],
  ["logic_auto", "play", "Map start", "Goes off when the map begins", [["spawnflags", "0"]]],
];

interface Props {
  logic: Logic;
  wiring: Wiring;
  classes: EntityClass[];
  selection: Selection;
  /** Which map this is, to remember where you put the boxes. */
  name: string;
  /** The tabs, in front of the buttons. */
  head: ReactNode;
  onFrame: (key: number) => void;
  onAdd: (name: string, values: [string, string][]) => void;
}

const readPlaces = (name: string): Places => {
  try {
    const all = JSON.parse(localStorage.getItem(`board ${name}`) ?? "{}") as Record<string, unknown>;
    return Object.fromEntries(Object.entries(all).filter((e): e is [string, [number, number]] => Array.isArray(e[1]) && e[1].length === 2 && e[1].every(Number.isFinite)));
  } catch {
    return {};
  }
};

type Drag = { does: "pan"; x: number; y: number } | { does: "move"; id: string; x: number; y: number } | { does: "link"; from: Box; when: string; y1: number; x: number; y: number };

export function NodeBoard({ logic, wiring: w, classes, selection, name, head, onFrame, onAdd }: Props) {
  const area = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const [whole, setWhole] = useState(false);
  const [places, setPlaces] = useState(() => readPlaces(name));
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [adding, setAdding] = useState(false);
  const [at, setAt] = useState({ x: 0, y: 0, zoom: 1 });
  const [drag, setDrag] = useState<Drag | null>(null);
  /** Where the box you drag is right now. */
  const [held, setHeld] = useState<Places>({});
  const closeAdd = useRef(() => setAdding(false)).current;
  useAway(menu, ".add-node", closeAdd);
  useEffect(() => setPlaces(readPlaces(name)), [name]);

  // What is on the board stays while you click around in it, so nothing jumps.
  const [roots, setRoots] = useState<number[]>([]);
  const shownNow = useRef(new Set<number>());
  const added = useRef(false);
  const chosen = selection.keys.join(" ");
  useEffect(() => {
    const keys = chosen.split(" ").filter(Boolean).map(Number).filter((k) => w.items.has(k));
    if (!keys.length || keys.every((k) => shownNow.current.has(k))) return;
    setRoots(added.current ? [...shownNow.current, ...keys] : keys);
    added.current = false;
  }, [chosen, w]);
  const keys = useMemo(() => {
    const all = whole ? new Set([...allLinked(w), ...roots]) : linkedWith(w, roots);
    return [...all].filter((k) => w.items.has(k)).slice(0, MOST);
  }, [w, whole, roots]);
  shownNow.current = new Set(keys);
  const { boxes, strands } = useMemo(() => board(w, keys, logic.bad, { ...places, ...held }, open), [w, keys, logic.bad, places, held, open]);

  const save = (next: Places) => {
    setPlaces(next);
    // A map without a name has nothing to remember it by.
    if (name) localStorage.setItem(`board ${name}`, JSON.stringify(next));
  };
  const fit = (list: Box[]) => {
    const el = area.current;
    if (!el || !list.length) return;
    const [l, t] = [Math.min(...list.map((b) => b.x)) - 24, Math.min(...list.map((b) => b.y)) - 20];
    const [r, b] = [Math.max(...list.map((b) => b.x + WIDE)) + 24, Math.max(...list.map((b) => b.y + b.high)) + 40];
    const zoom = Math.max(0.6, Math.min(1, el.clientWidth / (r - l), el.clientHeight / (b - t)));
    setAt({ zoom, x: -l * zoom + Math.max(0, (el.clientWidth - (r - l) * zoom) / 2), y: -t * zoom });
  };
  const boxesNow = useRef(boxes);
  boxesNow.current = boxes;
  useLayoutEffect(() => fit(boxesNow.current), [roots, whole, name]);
  const tidy = () => {
    const next = { ...places };
    for (const b of boxes) delete next[b.id];
    save(next);
    fit(board(w, keys, logic.bad, next, open).boxes);
  };

  const place = (e: { clientX: number; clientY: number }) => {
    const r = area.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left - at.x) / at.zoom, y: (e.clientY - r.top - at.y) / at.zoom };
  };
  const start = (e: PointerEvent, d: Drag) => {
    e.stopPropagation();
    area.current!.setPointerCapture(e.pointerId);
    area.current!.focus({ preventScroll: true });
    setDrag(d);
  };
  const move = (e: PointerEvent) => {
    if (!drag) return;
    if (drag.does === "pan") {
      setAt((a) => ({ ...a, x: a.x + e.clientX - drag.x, y: a.y + e.clientY - drag.y }));
      return setDrag({ ...drag, x: e.clientX, y: e.clientY });
    }
    const p = place(e);
    if (drag.does === "move") return setHeld({ [drag.id]: [Math.round(p.x - drag.x), Math.round(p.y - drag.y)] });
    setDrag({ ...drag, x: p.x, y: p.y });
  };
  const end = (e: PointerEvent) => {
    if (!drag) return;
    setDrag(null);
    if (drag.does === "move") {
      // The last bit of the way may not be drawn yet.
      const p = place(e);
      if (held[drag.id]) save({ ...places, [drag.id]: [Math.round(p.x - drag.x), Math.round(p.y - drag.y)] });
      return setHeld({});
    }
    if (drag.does !== "link" || !drag.from.item) return;
    const p = place(e);
    const to = boxes.find((b) => p.x > b.x - 14 && p.x < b.x + WIDE && p.y > b.y && p.y < b.y + b.high);
    if (!to?.item) return;
    const port = to.ins.find((i) => Math.abs(to.y + i.y - p.y) < 13 && p.x < to.x + WIDE * 0.7);
    if (to === drag.from && !port) return;
    if (port) logic.add(drag.from.item.key, drag.when, to.item, port.name);
    else logic.ask(drag.from.item.key, to.item.key, e.clientX, e.clientY, drag.when);
  };
  const add = (label: string, values: [string, string][]) => {
    setAdding(false);
    added.current = true;
    const kind = classes.find((c) => c.name === label);
    const known = new Set(values.map(([k]) => k.toLowerCase()));
    const rest = kind?.keys.filter((k) => k.default && k.name !== "origin" && k.name !== "targetname" && !known.has(k.name.toLowerCase())).map((k): [string, string] => [k.name, k.default]) ?? [];
    onAdd(label, [...rest, ...values]);
  };
  const picked = logic.link ? idOf(logic.link) : "";
  const total = whole ? allLinked(w).size : linkedWith(w, roots).size;

  // React listens to the wheel in a way that can't stop the page from zooming.
  useEffect(() => {
    const el = area.current!;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const [x, y] = [e.clientX - r.left, e.clientY - r.top];
      setAt((a) => {
        const zoom = Math.min(1.6, Math.max(0.25, a.zoom * Math.exp(-Math.max(-200, Math.min(200, e.deltaY)) * 0.0015)));
        return { zoom, x: x - ((x - a.x) / a.zoom) * zoom, y: y - ((y - a.y) / a.zoom) * zoom };
      });
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  }, []);

  return (
    <div className="nodes">
      <div className="bar">
        {head}
        <span className="space" />
        <span className="muted">{total > MOST ? `The first ${MOST} of ${total}` : ""}</span>
        <span className="muted hint">Drag from a dot to link</span>
        <div className="group" role="group" aria-label="What to show">
          <button aria-pressed={!whole} onClick={() => setWhole(false)}>
            Selected
          </button>
          <button aria-pressed={whole} onClick={() => setWhole(true)}>
            Whole map
          </button>
        </div>
        <button onClick={tidy} disabled={!boxes.length} title="Put the boxes in order again">
          Tidy up
        </button>
        <button className="add-node" aria-pressed={adding} onClick={() => setAdding(!adding)} title="Add something (Shift+A)">
          <Icon name="plus" size={13} /> Add
        </button>
      </div>
      <div
        className="board"
        ref={area}
        tabIndex={0}
        role="group"
        aria-label="Node board"
        onPointerDown={(e) => {
          if (e.button === 2) return;
          logic.pick(null);
          start(e, { does: "pan", x: e.clientX, y: e.clientY });
        }}
        onPointerMove={move}
        onPointerUp={end}
        onPointerCancel={() => (setDrag(null), setHeld({}))}
        onKeyDown={(e) => {
          if (e.code !== "KeyA" || !e.shiftKey || e.ctrlKey || e.altKey) return;
          e.preventDefault();
          e.stopPropagation();
          setAdding(true);
        }}
      >
        <div className="world" style={{ transform: `translate(${at.x}px, ${at.y}px) scale(${at.zoom})` }}>
          <svg>
            {strands.map((s, i) => {
              const { d } = strandPath(s);
              const tone = `${s.id === picked ? "picked" : ""} ${s.bad ? "bad" : ""}`;
              return (
                <g key={`${s.id} ${i}`} className={tone}>
                  <path d={d} />
                  <path
                    className="hit"
                    d={d}
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      area.current!.focus({ preventScroll: true });
                      logic.pick(s.link);
                    }}
                  />
                </g>
              );
            })}
            {drag?.does === "link" && <path className="new" d={`M${drag.from.x + WIDE} ${drag.from.y + drag.y1}C${drag.from.x + WIDE + 60} ${drag.from.y + drag.y1} ${drag.x - 60} ${drag.y} ${drag.x} ${drag.y}`} />}
          </svg>
          {boxes.map((b) => (
            <div
              key={b.id}
              className={`node ${b.group} ${b.item && selection.keys.includes(b.item.key) ? "at" : ""}`}
              style={{ left: b.x, top: b.y, width: WIDE, height: b.high }}
              title={b.item ? `${called(b.item)} (${b.item.label})` : b.about}
              onPointerDown={(e) => {
                if (e.button) return;
                const p = place(e);
                if (b.item && !selection.keys.includes(b.item.key)) logic.select({ keys: [b.item.key], faces: [] });
                start(e, { does: "move", id: b.id, x: p.x - b.x, y: p.y - b.y });
              }}
              onDoubleClick={() => b.item && onFrame(b.item.key)}
            >
              <header style={{ height: HEAD }}>
                <Icon name={b.icon} size={14} /> <span>{b.title}</span>
                {b.item && (
                  <button
                    className="quiet"
                    aria-label={`Show all of ${b.about}`}
                    aria-pressed={open.has(b.id)}
                    title="Everything it can do"
                    onPointerDown={(e) => e.stopPropagation()}
                    onClick={() => {
                      const next = new Set(open);
                      if (!next.delete(b.id)) next.add(b.id);
                      setOpen(next);
                    }}
                  >
                    <Icon name="down" size={11} />
                  </button>
                )}
              </header>
              {b.ins.map((i) => (
                <p key={`i ${i.name}`} style={{ top: i.y - 13 }}>
                  <i />
                  {i.words}
                </p>
              ))}
              {b.outs.map((o) => (
                <p key={`o ${o.name}`} className="out" style={{ top: o.y - 13 }}>
                  {o.words}
                  <i
                    onPointerDown={(e) => {
                      if (e.button) return;
                      const p = place(e);
                      start(e, { does: "link", from: b, when: o.name, y1: o.y, x: p.x, y: p.y });
                    }}
                  />
                </p>
              ))}
              <small>{b.about}</small>
            </div>
          ))}
          {strands.map((s, i) => {
            const { x, y } = strandPath(s);
            const text = [s.link.wait ? `${s.link.wait} s` : "", s.link.times === 1 ? "once" : ""].filter(Boolean).join(", ");
            return text ? (
              <button
                key={`${s.id} ${i}`}
                className={`delay ${s.id === picked ? "at" : ""}`}
                style={{ left: x, top: y }}
                onPointerDown={(e) => {
                  e.stopPropagation();
                  logic.pick(s.link);
                }}
              >
                <Icon name="clock" size={11} /> {text}
              </button>
            ) : null;
          })}
        </div>
        {!boxes.length && (
          <p className="empty">{whole ? "Nothing in this map sets anything off yet. Add something, or select a button or a door." : "Select a button, a door or anything else in the map. What it is linked with shows here."}</p>
        )}
        {adding && (
          <div className="act-menu" role="menu" aria-label="Add" style={{ left: 12, top: 10 }} ref={menu} onPointerDown={(e) => e.stopPropagation()}>
            <strong>Add</strong>
            {ADDS.map(([label, icon, title, about, values]) => (
              <button key={label} role="menuitem" title={about} onClick={() => add(label, values)}>
                <Icon name={icon} /> {title}
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
