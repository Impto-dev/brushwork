// The parts of a texture: put one on a face, or mark them yourself.
import { useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import type { Command, FaceId } from "./commands";
import { Icon } from "./Icon";
import type { MapData } from "./map";
import { choices, fitTo, loadSheet, saveParts, shapeOf, type Fit, type Part, type Sheet } from "./parts";
import { normalOf, outlineOf } from "./viewport/world";

interface Props {
  material: string;
  map: MapData;
  /** Where a click puts a part. Without faces you can still mark parts. */
  faces: FaceId[];
  onCommand: (command: Command) => void;
}

const area = (p: Part) => p.size[0] * p.size[1];

export function PartsPanel({ material, map, faces, onCommand }: Props) {
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [chosen, setChosen] = useState<Part | null>(null);
  const [mirror, setMirror] = useState(false);
  const [marking, setMarking] = useState(false);
  const [drawn, setDrawn] = useState<Part | null>(null);
  const [problem, setProblem] = useState("");
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let here = true;
    setSheet(null);
    setChosen(null);
    setMarking(false);
    setProblem("");
    loadSheet(material).then((s) => here && setSheet(s), (e) => here && setProblem(String(e)));
    return () => void (here = false);
  }, [material]);
  const shapes = useMemo(() => faces.map((f) => shapeOf(outlineOf(map, f), normalOf(map, f))), [map, faces]);
  if (problem) return <p className="warn">{problem}</p>;
  if (!sheet) return null;

  /** Faces that end up the same are changed together, so that is one step to undo. */
  const put = (pick: (shape: [number, number]) => Part, flip = mirror) => {
    const all = new Map<string, Fit>();
    faces.forEach((f, i) => {
      const c = fitTo([f], pick(shapes[i]), sheet, shapes[i], flip);
      const same = JSON.stringify([c.start, c.size]);
      all.set(same, { ...c, faces: [...(all.get(same)?.faces ?? []), f] });
    });
    for (const c of all.values()) onCommand(c);
  };
  const use = (p: Part) => {
    setChosen(p);
    put(() => p);
  };
  const save = (list: Part[] | null, next: Part | null = null) =>
    void saveParts(sheet, list).then(
      (s) => {
        setSheet(s);
        setChosen(next && (s.parts.find((p) => p.name === next.name) ?? null));
        setProblem("");
      },
      (e) => setProblem(String(e)),
    );
  const [w, h] = sheet.size;
  const pixel = (e: PointerEvent): [number, number] => {
    const r = box.current!.getBoundingClientRect();
    // Close to the edge means the edge.
    const at = (n: number, of: number) => (n < of * 0.012 ? 0 : n > of * 0.988 ? of : Math.round(n));
    return [at(((e.clientX - r.left) / r.width) * w, w), at(((e.clientY - r.top) / r.height) * h, h)];
  };
  const draw = (e: PointerEvent<HTMLDivElement>) => {
    if (!marking || e.button !== 0) return;
    e.preventDefault();
    const target = e.currentTarget;
    target.setPointerCapture(e.pointerId);
    const [x, y] = pixel(e);
    let now: Part | null = null;
    target.onpointermove = (m) => {
      const [x2, y2] = pixel(m as unknown as PointerEvent);
      now = { name: free(sheet.parts), start: [Math.min(x, x2), Math.min(y, y2)], size: [Math.abs(x2 - x), Math.abs(y2 - y)] };
      setDrawn(now);
    };
    target.onlostpointercapture = () => {
      target.onpointermove = target.onlostpointercapture = null;
      setDrawn(null);
      if (!now || now.size[0] < 4 || now.size[1] < 4) return;
      setMarking(false);
      save([...sheet.parts, now], now);
    };
  };
  const place = ({ start: [x, y], size: [pw, ph] }: Part) => ({ left: `${(x / w) * 100}%`, top: `${(y / h) * 100}%`, width: `${(pw / w) * 100}%`, height: `${(ph / h) * 100}%` });
  const own = chosen && sheet.parts.includes(chosen);
  return (
    <div className="parts">
      <div className={`sheet ${marking ? "marking" : ""}`} ref={box} style={{ aspectRatio: `${w} / ${h}`, backgroundImage: `url(${sheet.image})` }} onPointerDown={draw}>
        {/* Small ones last, so they are on top of what they are in. */}
        {[...sheet.parts].sort((a, b) => area(b) - area(a)).map((p) => (
          <button key={`${p.name} ${p.start} ${p.size}`} style={place(p)} disabled={marking} aria-label={p.name} aria-pressed={p === chosen} title={p.name} onClick={() => (faces.length ? use(p) : setChosen(p))} />
        ))}
        {drawn && <i style={place(drawn)} />}
      </div>
      <p className="muted">
        {marking ? "Drag a box around the part" : !sheet.parts.length ? "No parts are marked in this texture yet." : faces.length ? "Click a part to put it on the face." : "Click a part to rename or delete it."}
      </p>
      {own && (
        <div className="named-part">
          <input
            key={chosen.name}
            defaultValue={chosen.name}
            aria-label="Name of the part"
            onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
            onBlur={(e) => {
              const name = e.target.value.trim();
              if (!name || name === chosen.name) return;
              if (sheet.parts.some((p) => p !== chosen && p.name.toLowerCase() === name.toLowerCase())) return setProblem(`There already is a part called ${name}.`);
              const next = { ...chosen, name };
              save(sheet.parts.map((p) => (p === chosen ? next : p)), next);
            }}
          />
          <button onClick={() => save(sheet.parts.filter((p) => p !== chosen))}>Delete part</button>
        </div>
      )}
      <div className="buttons">
        {faces.length > 0 && (
          <button className="primary" onClick={() => put((shape) => choices(sheet, shape)[0])} title="Picks the part with the shape closest to the face">
            <Icon name="fit" /> Fit by itself
          </button>
        )}
        <button aria-pressed={marking} onClick={() => setMarking(!marking)}>
          {marking ? "Stop marking" : "Mark a part"}
        </button>
        {sheet.from === "user" && (
          <button onClick={() => save(null)} title="Drops your marks for this texture">
            Undo my marks
          </button>
        )}
      </div>
      {faces.length > 0 && (
        <label className="check">
          <input
            type="checkbox"
            checked={mirror}
            onChange={(e) => {
              setMirror(e.target.checked);
              if (chosen) put(() => chosen, e.target.checked);
            }}
          />{" "}
          Mirror
        </label>
      )}
    </div>
  );
}

function free(parts: Part[]): string {
  let n = parts.length + 1;
  while (parts.some((p) => p.name === `Part ${n}`)) n++;
  return `Part ${n}`;
}

/** What the tool for parts is about to do, beside the mouse. */
export interface Fitting {
  sheet: Sheet;
  list: Part[];
  /** Which of the list is shown on the face. */
  at: number;
  x: number;
  y: number;
}

const TALL = 84;

export function FittingCard({ fitting: { sheet, list, at, x, y } }: { fitting: Fitting }) {
  const card = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState([0, 0]);
  useEffect(() => {
    if (card.current) setSize([card.current.offsetWidth, card.current.offsetHeight]);
  }, [list]);
  const stage = card.current?.parentElement;
  const [right, bottom] = [(stage?.clientWidth ?? 9999) - size[0] - 8, (stage?.clientHeight ?? 9999) - size[1] - 8];
  // On the other side of the mouse when there is no room, so it never covers what you point at.
  const left = x + 24 > right ? Math.max(8, x - size[0] - 24) : x + 24;
  // A few at a time, around the one that is shown.
  const from = Math.max(0, Math.min(at - 2, list.length - 5));
  return (
    <div className="fitting" ref={card} style={{ left, top: Math.max(8, Math.min(y + 12, bottom)) }} role="status">
      <h3>{list.length > 1 ? "Scroll to the part you want, then click" : "This texture has no marked parts"}</h3>
      <div>
        {list.slice(from, from + 5).map((p, i) => {
          const k = Math.min(TALL / p.size[1], 120 / p.size[0]);
          return (
            <figure key={`${p.name} ${p.start}`} aria-current={from + i === at}>
              <i style={{ width: p.size[0] * k, height: p.size[1] * k, backgroundImage: `url(${sheet.image})`, backgroundSize: `${sheet.size[0] * k}px ${sheet.size[1] * k}px`, backgroundPosition: `${-p.start[0] * k}px ${-p.start[1] * k}px` }} />
              <figcaption>{p.name}</figcaption>
            </figure>
          );
        })}
      </div>
      {list.length > 5 && (
        <p>
          {at + 1} of {list.length}
        </p>
      )}
    </div>
  );
}
