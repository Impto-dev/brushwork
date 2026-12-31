// What things click onto while you move them, and moving from one point to another.
import { useEffect, useRef, useState } from "react";
import { Icon, type IconName } from "./Icon";
import type { Vec3 } from "./map";
import { useAway } from "./useAway";
import { TURNS, type SnapTo } from "./viewport/snap";
import type { Placing } from "./viewport/tools";

const KINDS: [Exclude<keyof SnapTo, "turn">, IconName, string, string][] = [
  ["grid", "four", "Grid", "The size is next to this menu"],
  ["corner", "corner", "Corners", "Corners of blocks and props"],
  ["edge", "edge", "Edges", "Edges, and lining up with what is near"],
  ["middle", "middle", "Middles", "The middle of edges and sides"],
  ["origin", "origin", "Origins", "The point an entity is placed by"],
];

interface MenuProps {
  snap: SnapTo;
  pointKey: string;
  onChange: (some: Partial<SnapTo>) => void;
  /** Starts point to point, when something is selected. */
  onPoint?: () => void;
  onClose: () => void;
}

export function SnapMenu({ snap, pointKey, onChange, onPoint, onClose }: MenuProps) {
  const box = useRef<HTMLElement>(null);
  useAway(box, ".snaps", onClose);
  return (
    <section className="look-menu snap-menu" aria-label="Snapping" ref={box}>
      <h3>Snap to</h3>
      {KINDS.map(([kind, icon, name, about]) => (
        <label className="check" key={kind} title={about}>
          <input type="checkbox" checked={snap[kind]} onChange={(e) => onChange({ [kind]: e.target.checked })} /> <Icon name={icon} /> {name}
        </label>
      ))}
      <label>
        Turning snaps to
        <select value={snap.turn} onChange={(e) => onChange({ turn: Number(e.target.value) })}>
          {TURNS.map((t) => (
            <option key={t} value={t}>
              {t === 1 ? "1 degree" : `${t} degrees`}
            </option>
          ))}
        </select>
      </label>
      <button disabled={!onPoint} onClick={onPoint} title={onPoint ? "Click a corner, then where it goes" : "Select something first"}>
        <Icon name="point" /> Point to point{pointKey}
      </button>
      <p>Hold Ctrl to switch snapping for a moment.</p>
    </section>
  );
}

interface CardProps {
  placing: Placing;
  onAim: (to: Vec3) => void;
  onPlace: () => void;
  onStop: () => void;
}

/** Where point to point goes, as numbers you can also type. */
export function PlaceCard({ placing: { to }, onAim, onPlace, onStop }: CardProps) {
  /** What is being typed. The rest follows the mouse. */
  const [text, setText] = useState<string[] | null>(null);
  const first = !to;
  useEffect(() => {
    if (first) setText(null);
  }, [first]);
  if (!to) return <p className="place-card">Click a corner of the thing you want to move</p>;
  const shown = text ?? to.map((n) => String(Math.round(n * 1000) / 1000));
  const type = (i: number, value: string) => {
    const next = shown.map((t, n) => (n === i ? value : t));
    setText(next);
    const numbers = next.map(Number);
    if (next.every((t) => t.trim()) && numbers.every(Number.isFinite)) onAim(numbers as Vec3);
  };
  return (
    <form
      className="place-card"
      aria-label="Where it goes"
      onSubmit={(e) => {
        e.preventDefault();
        onPlace();
      }}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        onStop();
      }}
    >
      <span>Click where it goes, or type it</span>
      <div>
        {shown.map((t, i) => (
          <label key={i} className={"xyz"[i]}>
            {"XYZ"[i]}
            <input value={t} aria-label={`Goes to ${"XYZ"[i]}`} onChange={(e) => type(i, e.target.value)} onFocus={(e) => e.target.select()} />
          </label>
        ))}
        <button className="primary">Place</button>
      </div>
    </form>
  );
}
