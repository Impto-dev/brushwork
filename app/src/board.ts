// Where the boxes of the node board go, and which lines run between them.
import type { IconName } from "./Icon";
import { canDo, canTell, doesWords, idOf, kindOf, mainWhen, whenWords, type Link, type Wiring } from "./links";
import type { Item } from "./map";

export const WIDE = 190;
export const HEAD = 30;
export const ROW = 26;
const FOOT = 26;
const GAP = [300, 34] as const;
/** More than this at once is only a tangle. */
export const MOST = 250;

export interface Port {
  name: string;
  words: string;
  /** From the top of the box to the dot. */
  y: number;
}

export interface Box {
  id: string;
  /** Nothing for a name that is not in the map, or the player. */
  item: Item | null;
  title: string;
  about: string;
  icon: IconName;
  group: ReturnType<typeof kindOf>["group"] | "lost";
  ins: Port[];
  outs: Port[];
  high: number;
  x: number;
  y: number;
}

export interface Strand {
  id: string;
  link: Link;
  from: Box;
  to: Box;
  y1: number;
  y2: number;
  bad: boolean;
}

export type Places = Record<string, [number, number]>;

export const boxId = (item: Item) => `#${item.id || `k${item.key}`}`;

/** These, and everything they set off or are set off by, however far. */
export function linkedWith(w: Wiring, keys: number[]): Set<number> {
  const near = new Map<number, number[]>();
  const add = (a: number, b: number) => near.set(a, [...(near.get(a) ?? []), b]);
  for (const l of w.links)
    for (const to of w.reached(l)) {
      add(l.from, to.key);
      add(to.key, l.from);
    }
  const out = new Set(keys.filter((k) => w.items.has(k)));
  for (const k of out) for (const n of near.get(k) ?? []) out.add(n);
  return out;
}

export const allLinked = (w: Wiring) => new Set(w.links.flatMap((l) => [l.from, ...w.reached(l).map((i) => i.key)]));

/** The boxes and lines for these things. `open` shows everything a box can usually do. */
export function board(w: Wiring, keys: Iterable<number>, bad: ReadonlySet<string>, places: Places, open: ReadonlySet<string>): { boxes: Box[]; strands: Strand[] } {
  const boxes = new Map<string, Box>();
  const used = new Map<string, { ins: Set<string>; outs: Set<string> }>();
  const make = (id: string, box: Omit<Box, "id" | "ins" | "outs" | "high" | "x" | "y">) => {
    boxes.set(id, { ...box, id, ins: [], outs: [], high: 0, x: 0, y: 0 });
    used.set(id, { ins: new Set(), outs: new Set() });
  };
  const chosen = new Set(keys);
  for (const key of chosen) {
    const item = w.items.get(key);
    if (!item) continue;
    const kind = kindOf(item.label);
    make(boxId(item), { item, title: kind.name, about: item.name || item.label, icon: kind.icon, group: kind.group });
  }
  const strands: Omit<Strand, "y1" | "y2">[] = [];
  for (const link of w.links) {
    if (!chosen.has(link.from)) continue;
    const from = boxId(w.items.get(link.from)!);
    const to = w.reached(link).filter((i) => chosen.has(i.key)).map(boxId);
    if (!w.reached(link).length) {
      const id = `?${link.to.toLowerCase()}`;
      const player = link.to.startsWith("!");
      if (!boxes.has(id)) make(id, { item: null, title: player ? "Player" : "Missing", about: player ? link.to : `${link.to || "no name"}: not in the map`, icon: player ? "player" : "warn", group: player ? "other" : "lost" });
      to.push(id);
    }
    used.get(from)!.outs.add(link.when);
    for (const t of to) {
      used.get(t)!.ins.add(link.does);
      strands.push({ id: idOf(link), link, from: boxes.get(from)!, to: boxes.get(t)!, bad: bad.has(idOf(link)) });
    }
  }
  for (const [id, box] of boxes) {
    const { item } = box;
    const { ins, outs } = used.get(id)!;
    const has = (list: Set<string>, n: string) => [...list].some((x) => x.toLowerCase() === n.toLowerCase());
    if (item) {
      // Always something to drag a line from or to.
      const does = canDo(w, item);
      const tells = canTell(w, item);
      const main = mainWhen(w, item);
      for (const c of does.all.slice(0, open.has(id) ? Math.max(1, does.usual) : ins.size || main ? 0 : 1)) if (!has(ins, c.name)) ins.add(c.name);
      if (open.has(id)) for (const c of tells.all.slice(0, Math.max(main ? 1 : 0, tells.usual))) if (!has(outs, c.name)) outs.add(c.name);
      if (main && !outs.size) outs.add(main);
    }
    const label = item?.label ?? "";
    let row = 0;
    const port = (name: string, words: string): Port => ({ name, words, y: HEAD + 6 + ROW * row++ + ROW / 2 });
    // Written in two ways it is still the same dot.
    const once = (list: Set<string>) => [...new Map([...list].map((n) => [n.toLowerCase(), n])).values()];
    box.ins = once(ins).map((n) => port(n, doesWords(label, n) || "nothing yet"));
    box.outs = once(outs).map((n) => port(n, whenWords(n)));
    box.high = HEAD + 6 + ROW * row + FOOT;
  }
  arrange([...boxes.values()], strands, places);
  const at = (list: Port[], name: string) => list.find((p) => p.name.toLowerCase() === name.toLowerCase())!.y;
  return { boxes: [...boxes.values()], strands: strands.map((s) => ({ ...s, y1: at(s.from.outs, s.link.when), y2: at(s.to.ins, s.link.does) })) };
}

/** What starts things goes left, and what follows goes right of it. Boxes you moved stay where you put them. */
function arrange(boxes: Box[], strands: Pick<Strand, "from" | "to">[], places: Places) {
  const after = new Map<Box, Set<Box>>();
  const before = new Map<Box, Set<Box>>();
  for (const { from, to } of strands) {
    if (from === to) continue;
    after.set(from, (after.get(from) ?? new Set()).add(to));
    before.set(to, (before.get(to) ?? new Set()).add(from));
  }
  // As far right as the longest way there. A line that goes back to where it came from doesn't count.
  const depth = new Map<Box, number>();
  const order: Box[] = [];
  const forward = new Map<Box, Box[]>();
  const state = new Map<Box, "busy" | "done">();
  const visit = (first: Box) => {
    // Without calling itself, so a very long chain can't be too much.
    const stack: { box: Box; next: Box[] }[] = [];
    const enter = (box: Box) => {
      state.set(box, "busy");
      forward.set(box, []);
      stack.push({ box, next: [...(after.get(box) ?? [])] });
    };
    enter(first);
    while (stack.length) {
      const top = stack.at(-1)!;
      const to = top.next.shift();
      if (!to) {
        state.set(top.box, "done");
        order.push(top.box);
        stack.pop();
        continue;
      }
      if (state.get(to) === "busy") continue;
      forward.get(top.box)!.push(to);
      if (!state.has(to)) enter(to);
    }
  };
  // The ones nothing sets off come first. What is left goes around in a ring.
  for (const b of [...boxes.filter((b) => !before.get(b)?.size), ...boxes]) if (!state.has(b)) visit(b);
  for (const b of order.reverse()) {
    const own = depth.get(b) ?? 0;
    depth.set(b, own);
    for (const to of forward.get(b)!) depth.set(to, Math.max(depth.get(to) ?? 0, own + 1));
  }
  const columns = Array.from({ length: Math.max(0, ...depth.values()) + 1 }, (): Box[] => []);
  for (const b of boxes) columns[depth.get(b)!].push(b);
  columns.forEach((list, x) => {
    if (x) {
      const from = (b: Box) => {
        const ys = [...(before.get(b) ?? [])].filter((o) => depth.get(o)! < x).map((o) => o.y);
        return ys.length ? ys.reduce((n, y) => n + y, 0) / ys.length : 0;
      };
      list.sort((a, b) => from(a) - from(b));
    }
    let y = 26;
    for (const b of list) {
      [b.x, b.y] = [26 + x * GAP[0], y];
      y += b.high + GAP[1];
    }
  });
  for (const b of boxes) if (places[b.id]) [b.x, b.y] = places[b.id];
}

/** The curve of a line, and the middle of it. */
export function strandPath({ from, to, y1, y2 }: Strand): { d: string; x: number; y: number } {
  const [ax, ay, bx, by] = [from.x + WIDE, from.y + y1, to.x, to.y + y2];
  if (bx > ax + 20) {
    const bend = Math.max(40, (bx - ax) / 2);
    return { d: `M${ax} ${ay}C${ax + bend} ${ay} ${bx - bend} ${by} ${bx} ${by}`, x: (ax + bx) / 2, y: (ay + by) / 2 };
  }
  // Back to the left: below both boxes.
  const low = Math.max(from.y + from.high, to.y + to.high) + 22;
  return { d: `M${ax} ${ay}C${ax + 60} ${ay} ${ax + 60} ${low} ${ax - 20} ${low}L${bx + 20} ${low}C${bx - 60} ${low} ${bx - 60} ${by} ${bx} ${by}`, x: (ax + bx) / 2, y: low };
}
