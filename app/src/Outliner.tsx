import { useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "./Icon";
import type { MapData } from "./map";
import { groupOf, outline } from "./outline";

const ROW = 22;

interface Props {
  map: MapData;
  selected: number | null;
  onSelect: (item: number) => void;
  onFrame: (item: number) => void;
}

/** Lists everything in the map. Only the rows on screen exist, so huge maps stay quick. */
export function Outliner({ map, selected, onSelect, onFrame }: Props) {
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [search, setSearch] = useState("");
  const [top, setTop] = useState(0);
  const [height, setHeight] = useState(400);
  const list = useRef<HTMLDivElement>(null);
  const rows = useMemo(() => outline(map.items, open, search), [map, open, search]);

  useEffect(() => {
    const watcher = new ResizeObserver(() => setHeight(list.current?.clientHeight ?? 400));
    watcher.observe(list.current!);
    return () => watcher.disconnect();
  }, []);

  // Something picked in the view: open its group, then bring its row on screen.
  useEffect(() => {
    if (selected === null) return;
    const group = groupOf(map.items[selected]);
    setOpen((o) => (o.has(group) ? o : new Set(o).add(group)));
  }, [map, selected]);
  const at = selected === null ? -1 : rows.findIndex((r) => r.kind === "item" && r.index === selected);
  useEffect(() => {
    const box = list.current!;
    if (at < 0) return;
    const y = at * ROW;
    if (y < box.scrollTop || y + ROW > box.scrollTop + box.clientHeight) box.scrollTop = y - box.clientHeight / 2;
  }, [at]);

  const toggle = (key: string) =>
    setOpen((o) => {
      const next = new Set(o);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  const first = Math.max(0, Math.floor(top / ROW) - 4);
  const shown = rows.slice(first, first + Math.ceil(height / ROW) + 8);
  return (
    <>
      <input className="search" type="search" placeholder="Search" aria-label="Search the map" value={search} onChange={(e) => {
          setSearch(e.target.value);
          list.current!.scrollTop = 0;
        }} />
      <div className="rows" ref={list} onScroll={(e) => setTop(e.currentTarget.scrollTop)}>
        <div style={{ height: rows.length * ROW, position: "relative" }}>
          {shown.map((r, i) => {
            const style = { top: (first + i) * ROW };
            return r.kind === "group" ? (
              <button key={`g ${r.key}`} className="row" style={style} aria-expanded={r.open} onClick={() => toggle(r.key)}>
                <Icon name={r.open ? "down" : "right"} size={12} />
                <span>{r.label}</span>
                <i>{r.count}</i>
              </button>
            ) : (
              <button
                key={r.index}
                className="row inner"
                style={style}
                aria-current={r.index === selected}
                onClick={() => onSelect(r.index)}
                onDoubleClick={() => onFrame(r.index)}
                title="Double-click to go there"
              >
                <Icon name={map.items[r.index].kind === "brush" ? "box" : "entity"} size={13} />
                <span>{r.label}</span>
                <i>{map.items[r.index].hidden ? "hidden" : r.note}</i>
              </button>
            );
          })}
        </div>
        {rows.length === 0 && <p className="empty">Nothing matches.</p>}
      </div>
    </>
  );
}
