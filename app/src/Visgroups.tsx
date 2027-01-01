import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent as Press, type RefObject } from "react";
import type { Command } from "./commands";
import { fromHex, groupRows, inOrder, isInside, tops, toHex, type GroupRow } from "./groups";
import { Icon } from "./Icon";
import type { Group, MapData } from "./map";
import { useAway } from "./useAway";
import type { Viewport } from "./viewport/scene";

const ROW = 26;
/** The mouse has to go this far before it is a drag. */
const SLIP = 5;

interface Props {
  map: MapData;
  groups: Group[];
  leaveOut: boolean;
  /** Keys of what is selected. */
  selected: number[];
  view: RefObject<Viewport | null>;
  onSelect: (keys: number[], add: boolean) => void;
  onFrame: (key: number) => void;
  onHide: (keys: number[], hide: boolean) => void;
  onCommand: (command: Command) => void;
}

/** What the mouse is taking along: things, or a whole group. */
type Load = { keys: number[]; label: string } | { group: Group; label: string };
interface Carry {
  load: Load;
  x: number;
  y: number;
  /** The row under the mouse, when it can go there. */
  over: string | null;
  /** Ctrl is down: things stay in their other groups too. */
  also: boolean;
}

const count = (n: number) => (n === 1 ? "1 thing" : `${n} things`);
const idOf = (row: string) => (row.startsWith("g") ? Number(row.slice(1)) : null);

/** Hammer's visgroups: groups of things to show and hide together. */
export function Visgroups({ map, groups, leaveOut, selected, view, onSelect, onFrame, onHide, onCommand }: Props) {
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [top, setTop] = useState(0);
  const [height, setHeight] = useState(400);
  const [naming, setNaming] = useState<number | null>(null);
  const [menu, setMenu] = useState<{ group: Group; x: number; y: number } | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const [carry, setCarry] = useState<Carry | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const chosen = useMemo(() => new Set(selected), [selected]);
  const rows = useMemo(() => groupRows(map.items, groups, open), [map, groups, open]);
  const byKey = useMemo(() => new Map(map.items.map((i) => [i.key, i])), [map]);
  const skipped = useMemo(() => (leaveOut ? 0 : tops(map.items).filter((i) => i.skipped).length), [map, leaveOut]);

  useEffect(() => {
    const watcher = new ResizeObserver(() => setHeight(list.current?.clientHeight ?? 400));
    watcher.observe(list.current!);
    return () => watcher.disconnect();
  }, []);

  // A group you just made asks for its name.
  const before = useRef<Set<number> | null>(null);
  useEffect(() => {
    if (!before.current) return;
    const made = groups.find((g) => !before.current!.has(g.id));
    if (!made) return;
    before.current = null;
    setNaming(made.id);
    if (made.parent !== null) setOpen((o) => new Set(o).add(`g${made.parent}`));
  }, [groups]);
  const make = (keys: number[], parent: number | null = null) => {
    before.current = new Set(groups.map((g) => g.id));
    const names = new Set(groups.map((g) => g.name));
    let name = "New group";
    for (let n = 2; names.has(name); n++) name = `New group ${n}`;
    onCommand({ do: "addGroup", name, keys, parent });
  };

  // Dragging. The browser's own dragging does not work here, because the window takes files.

  /** Where it can be dropped: on another group, or on the ones that mean "in no group". */
  const fits = (load: Load, row: string | null): boolean => {
    if (row === null) return false;
    const to = idOf(row);
    if ("group" in load) return row === "top" ? load.group.parent !== null : to !== null && to !== load.group.parent && !isInside(groups, to, load.group.id);
    if (to === null) return load.keys.some((k) => byKey.get(k)?.groups.length);
    return load.keys.some((k) => {
      const own = byKey.get(k)?.groups ?? [];
      return own.length !== 1 || own[0] !== to;
    });
  };
  const drop = ({ load, over, also }: Carry) => {
    if (over === null) return;
    const to = idOf(over);
    if ("group" in load) onCommand({ do: "moveGroup", group: load.group.id, parent: to });
    else onCommand({ do: "putInGroup", keys: load.keys, group: to, also: also && to !== null });
    if (to !== null && "group" in load) setOpen((o) => new Set(o).add(over));
  };
  const now = useRef({ fits, drop });
  now.current = { fits, drop };
  /** Goes on until the mouse is let go. The click after it does not count. */
  const slid = useRef(false);
  const start = useCallback((from: { clientX: number; clientY: number }, load: Load) => {
    slid.current = false;
    let last: Carry | null = null;
    const stop = new AbortController();
    const end = () => {
      stop.abort();
      setCarry(null);
    };
    const move = (e: PointerEvent) => {
      if (!last && Math.hypot(e.clientX - from.clientX, e.clientY - from.clientY) < SLIP) return;
      slid.current = true;
      const row = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-drop]")?.dataset.drop ?? null;
      last = { load, x: e.clientX, y: e.clientY, over: now.current.fits(load, row) ? row : null, also: e.ctrlKey };
      setCarry(last);
    };
    const on = { signal: stop.signal, capture: true };
    window.addEventListener("pointermove", move, on);
    window.addEventListener("pointercancel", end, on);
    window.addEventListener("blur", end, { signal: stop.signal });
    window.addEventListener("pointerup", () => (end(), last && now.current.drop(last)), on);
    window.addEventListener(
      "keydown",
      (e) => {
        if (e.code !== "Escape") return;
        e.stopPropagation();
        end();
      },
      on,
    );
    return end;
  }, []);
  const stopDrag = useRef(() => {});
  const grab = (e: Press, load: Load) => {
    if (e.button === 0) stopDrag.current = start(e, load);
  };
  useEffect(() => () => stopDrag.current(), []);
  // The same from the 3D view, with what is selected.
  const taken = useRef(selected);
  taken.current = selected;
  useEffect(() => {
    const down = (e: PointerEvent) => {
      const on = e.target as Element;
      if (e.button !== 0 || e.shiftKey || !(on instanceof HTMLCanvasElement) || !on.closest(".viewport") || !view.current?.carries(e.offsetX, e.offsetY)) return;
      stopDrag.current = start(e, { keys: taken.current, label: count(taken.current.length) });
    };
    window.addEventListener("pointerdown", down, true);
    return () => window.removeEventListener("pointerdown", down, true);
  }, [view, start]);

  const toggle = (id: string) =>
    setOpen((o) => {
      const next = new Set(o);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  /** Only what you can see gets selected, so nothing out of sight is changed by accident. */
  const pick = (keys: number[], add: boolean) => onSelect(keys.filter((k) => !byKey.get(k)?.hidden), add);
  const rename = (g: Group, name: string) => {
    setNaming(null);
    if (name.trim() && name.trim() !== g.name) onCommand({ do: "changeGroup", group: g.id, name: name.trim() });
  };

  const first = Math.max(0, Math.floor(top / ROW) - 4);
  const seen = rows.slice(first, first + Math.ceil(height / ROW) + 8);
  const line = (r: GroupRow, at: number) => {
    const style = { top: at * ROW, paddingLeft: 8 + (r.kind === "head" ? 4 : r.depth * 18) };
    if (r.kind === "head")
      return (
        <p key={r.label} className={`vis-head ${carry?.over === "top" && r.label === "My groups" ? "over" : ""}`} style={style} data-drop={r.label === "My groups" && carry && "group" in carry.load ? "top" : undefined}>
          {r.label}
        </p>
      );
    if (r.kind === "item") {
      const item = map.items[r.index];
      const mine = r.group.startsWith("g");
      return (
        <div
          key={`${r.group} ${item.key}`}
          className={`vis ${item.hidden ? "off" : ""}`}
          style={style}
          aria-current={chosen.has(item.key)}
          data-drop={mine || r.group === "free" ? r.group : undefined}
          onPointerDown={(e) => (e.target as Element).closest("input") || grab(e, chosen.has(item.key) && selected.length > 1 ? { keys: selected, label: count(selected.length) } : { keys: [item.key], label: r.label })}
        >
          <span className="gap" />
          <input type="checkbox" checked={!item.hidden} aria-label={`Show ${r.label}`} onChange={() => onHide([item.key], !item.hidden)} />
          <button className="name" title="Double-click to go there" onClick={(e) => slid.current || onSelect([item.key], e.shiftKey || e.ctrlKey)} onDoubleClick={() => onFrame(item.key)}>
            <Icon name={item.kind === "brush" ? "box" : "entity"} size={13} />
            <span>{r.label}</span>
          </button>
          <i>{item.skipped && !leaveOut ? "not in the game" : `#${item.id}`}</i>
        </div>
      );
    }
    const { group } = r;
    return (
      <div
        key={r.id}
        className={`vis ${r.shown === "none" ? "off" : ""} ${carry?.over === r.id ? "over" : ""}`}
        style={style}
        data-drop={group || r.id === "free" ? r.id : undefined}
        onPointerDown={(e) => group && naming !== group.id && !(e.target as Element).closest("input, .more, .fold") && grab(e, { group, label: group.name })}
        onContextMenu={(e) => {
          e.preventDefault();
          if (group) setMenu({ group, x: e.clientX, y: e.clientY });
        }}
      >
        <button className="fold" aria-expanded={r.open} aria-label={`${r.open ? "Close" : "Open"} ${r.label}`} disabled={r.shown === "empty" && !groups.some((g) => g.parent === group?.id)} onClick={() => toggle(r.id)}>
          <Icon name={r.open ? "down" : "right"} size={12} />
        </button>
        <Tick shown={r.shown} label={r.label} onChange={() => onHide(r.keys, r.shown === "all")} />
        {group && <span className="swatch" style={{ background: toHex(group.color) }} />}
        {group && naming === group.id ? (
          <Name group={group} onDone={(name) => rename(group, name)} />
        ) : (
          <button className="name" title={group ? "Click to select what is in it. Double-click to rename" : "Click to select what is in it"} onClick={(e) => slid.current || pick(r.keys, e.shiftKey || e.ctrlKey)} onDoubleClick={() => group && setNaming(group.id)}>
            <span>{r.label}</span>
          </button>
        )}
        <i>{r.keys.length}</i>
        {group && (
          <button className="more" aria-label={`More for ${r.label}`} title="Rename, colour, remove" onClick={(e) => setMenu(menu ? null : { group, x: e.clientX, y: e.clientY })}>
            <Icon name="dots" size={14} />
          </button>
        )}
      </div>
    );
  };
  const target = carry?.over ? (idOf(carry.over) === null ? null : groups.find((g) => g.id === idOf(carry.over!))) : undefined;
  const hint = !carry ? "" : target === undefined ? "" : target ? `${"keys" in carry.load && carry.also ? "Also in" : "Into"} ${target.name}` : "group" in carry.load ? "On its own" : "Out of its group";
  return (
    <>
      <div className="vis-bar">
        <button onClick={() => make(selected)} title={selected.length ? `Make a group with ${count(selected.length)} in it` : "Make an empty group"}>
          <Icon name="plus" size={13} /> New group
        </button>
        <select
          value=""
          disabled={!selected.length || !groups.length}
          aria-label="Add selected to a group"
          title={!groups.length ? "Make a group first" : !selected.length ? "Select something first" : "They stay in their other groups too"}
          onChange={(e) => onCommand({ do: "putInGroup", keys: selected, group: Number(e.target.value), also: true })}
        >
          <option value="" disabled>
            Add selected to
          </option>
          {inOrder(groups).map(({ group: g, depth }) => (
            <option key={g.id} value={g.id}>
              {"\u00a0\u00a0".repeat(depth) + g.name}
            </option>
          ))}
        </select>
      </div>
      <div className="rows" ref={list} onScroll={(e) => setTop(e.currentTarget.scrollTop)}>
        <div style={{ height: rows.length * ROW, position: "relative" }}>{seen.map((r, i) => line(r, first + i))}</div>
      </div>
      <div className="vis-foot">
        <label title="As Hammer does. It can open holes in the map">
          <input type="checkbox" checked={leaveOut} onChange={(e) => onCommand({ do: "leaveHidden", on: e.target.checked })} /> Leave hidden things out of the game
        </label>
        {skipped > 0 && <p className="muted">{count(skipped)} hidden by another editor {skipped === 1 ? "stays" : "stay"} out until you show {skipped === 1 ? "it" : "them"}.</p>}
      </div>
      {carry && (
        <div className={`vis-carry ${carry.over ? "" : "nowhere"}`} style={{ left: `min(${carry.x + 14}px, 100vw - 200px)`, top: carry.y + 10 }}>
          {carry.load.label} {hint && <b>{hint}</b>}
        </div>
      )}
      {menu && (
        <GroupMenu
          group={groups.find((g) => g.id === menu.group.id) ?? menu.group}
          x={menu.x}
          y={menu.y}
          onClose={closeMenu}
          onRename={() => (closeMenu(), setNaming(menu.group.id))}
          onInside={() => (closeMenu(), make([], menu.group.id))}
          onAlone={() => {
            const keys = new Set(tops(map.items).filter((i) => i.groups.some((g) => isInside(groups, g, menu.group.id))).map((i) => i.key));
            closeMenu();
            onHide(tops(map.items).filter((i) => !i.hidden && !keys.has(i.key)).map((i) => i.key), true);
          }}
          onColor={(color) => onCommand({ do: "changeGroup", group: menu.group.id, color })}
          onRemove={() => (closeMenu(), onCommand({ do: "removeGroup", group: menu.group.id }))}
        />
      )}
    </>
  );
}

function Tick({ shown, label, onChange }: { shown: string; label: string; onChange: () => void }) {
  const box = useRef<HTMLInputElement>(null);
  useEffect(() => {
    box.current!.indeterminate = shown === "some";
  }, [shown]);
  return <input ref={box} type="checkbox" checked={shown === "all" || shown === "empty"} disabled={shown === "empty"} aria-label={`Show ${label}`} onChange={onChange} />;
}

function Name({ group, onDone }: { group: Group; onDone: (name: string) => void }) {
  const [text, setText] = useState(group.name);
  const box = useRef<HTMLInputElement>(null);
  /** Enter closes the box, and that is a blur too. */
  const over = useRef(false);
  useEffect(() => box.current!.select(), []);
  const done = (name: string) => {
    if (over.current) return;
    over.current = true;
    onDone(name);
  };
  const key = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Enter") done(text);
    if (e.key === "Escape") done(group.name);
  };
  return <input ref={box} className="rename" aria-label="Name of the group" autoFocus value={text} onChange={(e) => setText(e.target.value)} onKeyDown={key} onBlur={() => done(text)} />;
}

interface MenuProps {
  group: Group;
  x: number;
  y: number;
  onClose: () => void;
  onRename: () => void;
  onInside: () => void;
  onAlone: () => void;
  onColor: (color: string) => void;
  onRemove: () => void;
}

function GroupMenu({ group, x, y, onClose, onRename, onInside, onAlone, onColor, onRemove }: MenuProps) {
  const box = useRef<HTMLDivElement>(null);
  useAway(box, ".more", onClose);
  const [color, setColor] = useState(toHex(group.color));
  return (
    <div className="act-menu" role="menu" aria-label={group.name} style={{ position: "fixed", left: `min(${x}px, 100vw - 246px)`, top: `min(${y}px, 100vh - 210px)` }} ref={box}>
      <button role="menuitem" onClick={onRename}>
        <Icon name="text" /> Rename
      </button>
      <button role="menuitem" onClick={onInside}>
        <Icon name="plus" /> New group inside
      </button>
      <button role="menuitem" onClick={onAlone}>
        <Icon name="eye" /> Show only this
      </button>
      <label className="vis-color">
        <input type="color" value={color} onChange={(e) => setColor(e.target.value)} onBlur={() => color !== toHex(group.color) && onColor(fromHex(color))} /> Colour
      </label>
      <button role="menuitem" title="The things in it stay in the map" onClick={onRemove}>
        <Icon name="close" /> Remove group
      </button>
    </div>
  );
}

export interface ThingMenuAt {
  /** Nothing when you clicked beside everything. */
  key: number | null;
  x: number;
  y: number;
}

/** Tells when the right button was clicked in the map. Held down it looks around. */
export function useRightClick(view: RefObject<Viewport | null>, on: boolean, onMenu: (at: ThingMenuAt) => void) {
  const tell = useRef(onMenu);
  tell.current = onMenu;
  useEffect(() => {
    if (!on) return;
    let from: { x: number; y: number; time: number; key: number | null } | null = null;
    const down = (e: PointerEvent) => {
      from = null;
      if (e.button !== 2 || !(e.target instanceof HTMLCanvasElement) || !e.target.closest(".viewport") || !view.current || view.current.busy) return;
      from = { x: e.clientX, y: e.clientY, time: e.timeStamp, key: view.current.thingAt(e.offsetX, e.offsetY) };
    };
    const move = (e: PointerEvent) => {
      if (from && Math.hypot(e.clientX - from.x, e.clientY - from.y) >= 4) from = null;
    };
    const up = (e: PointerEvent) => {
      if (e.button === 2 && from && e.timeStamp - from.time < 350) tell.current({ key: from.key, x: from.x, y: from.y });
      if (e.button === 2) from = null;
    };
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointermove", move, true);
    window.addEventListener("pointerup", up);
    return () => {
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointermove", move, true);
      window.removeEventListener("pointerup", up);
    };
  }, [view, on]);
}

interface ThingProps {
  at: ThingMenuAt;
  hidden: number;
  /** The keys that do the same, as text. */
  keys: { move: string; copy: string; hide: string; rest: string; all: string; delete: string };
  onDo: (what: "move" | "copy" | "hide" | "hideRest" | "showAll" | "delete") => void;
  onClose: () => void;
}

export function ThingMenu({ at, hidden, keys, onDo, onClose }: ThingProps) {
  const box = useRef<HTMLDivElement>(null);
  useAway(box, ".nothing", onClose);
  const pick = (what: Parameters<typeof onDo>[0]) => () => (onClose(), onDo(what));
  return (
    <div className="act-menu" role="menu" aria-label="What to do with it" style={{ position: "fixed", left: `min(${at.x + 4}px, 100vw - 246px)`, top: `min(${at.y + 4}px, 100vh - 210px)` }} ref={box} onContextMenu={(e) => e.preventDefault()}>
      {at.key !== null && (
        <>
          <button role="menuitem" onClick={pick("move")}>
            <Icon name="move" /> Move <small>{keys.move}</small>
          </button>
          <button role="menuitem" onClick={pick("copy")}>
            <Icon name="swap" /> Copy <small>{keys.copy}</small>
          </button>
          <button role="menuitem" onClick={pick("hide")}>
            <Icon name="shut" /> Hide <small>{keys.hide}</small>
          </button>
          <button role="menuitem" onClick={pick("hideRest")}>
            <Icon name="eye" /> Hide everything else <small>{keys.rest}</small>
          </button>
        </>
      )}
      {hidden > 0 && (
        <button role="menuitem" onClick={pick("showAll")}>
          <Icon name="eye" /> Show everything <small>{keys.all}</small>
        </button>
      )}
      {at.key !== null && (
        <button role="menuitem" onClick={pick("delete")}>
          <Icon name="close" /> Delete <small>{keys.delete}</small>
        </button>
      )}
    </div>
  );
}

/** Says that something is out of sight, so nobody thinks it is gone. */
export function HiddenChip({ count: n, onShow }: { count: number; onShow: () => void }) {
  return (
    <div className="hidden-chip" role="status">
      <Icon name="shut" /> {count(n)} hidden
      <button onClick={onShow}>Show all</button>
    </div>
  );
}
