// Keeps track of what sets off what, which of it you are looking at, and whether you are trying it out.
import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import type { Command } from "./commands";
import { addLink, addNew, canDo, canTell, changeLink, doesWords, doing, dropLinks, howOften, idOf, kindOf, mainWhen, problems, Wiring, type Link, type Make } from "./links";
import type { EntityClass, Item, MapData } from "./map";
import { Playing } from "./play";
import type { Parts } from "./prefs";
import type { Viewport } from "./viewport/scene";
import { NOTHING, type Selection, type ToolName } from "./viewport/tools";
import type { Wire } from "./viewport/wires";

/** More lines than this only cover the map. */
const MOST_WIRES = 200;
/** After this long without anything the clock waits for you. */
const QUIET = 2;

export type Asking =
  // The numbers are where on screen.
  /** What should the second thing do when the first goes off? */
  | { ask: "do"; from: number; to: number; when: string; x: number; y: number }
  /** A plain block can't do anything yet. What should it be? */
  | { ask: "make"; key: number; x: number; y: number };

interface Setup {
  shown: { map: MapData } | null;
  classes: EntityClass[];
  selection: Selection;
  parts: Parts;
  tool: ToolName;
  view: RefObject<Viewport | null>;
  onCommand: (c: Command) => void;
  onSelection: (s: Selection) => void;
  onMessage: (text: string) => void;
}

export type Logic = ReturnType<typeof useLogic>;

export function useLogic(p: Setup) {
  const { shown, classes, selection, parts, tool, view, onCommand, onSelection, onMessage } = p;
  const map = shown?.map ?? null;
  const wiring = useMemo(() => (map ? new Wiring(map, classes) : null), [map, classes]);
  const wrong = useMemo(() => (wiring ? problems(wiring) : []), [wiring]);
  const bad = useMemo(() => new Set(wrong.map((w) => idOf(w.link))), [wrong]);
  const [picked, setPicked] = useState<string | null>(null);
  const link = useMemo(() => wiring?.links.find((l) => idOf(l) === picked) ?? null, [wiring, picked]);
  const [asking, setAsking] = useState<Asking | null>(null);
  /** The next thing you click is set off by this. */
  const [aiming, setAiming] = useState<{ from: number; when: string } | null>(null);
  const [shownLines, setShownLines] = useState(() => localStorage.getItem("links") !== "off");
  useEffect(() => localStorage.setItem("links", shownLines ? "on" : "off"), [shownLines]);

  /** Stays selected after the next change. */
  const keep = useRef<number | null>(null);
  const close = useCallback(() => (setAsking(null), setAiming(null), setPicked(null)), []);

  const items = wiring?.items;
  const [one] = selection.keys;
  /** The one thing you selected. A plain block counts too. */
  const thing: Item | null = useMemo(() => (selection.keys.length === 1 ? (map?.items.find((i) => i.key === one) ?? null) : null), [map, selection.keys.length, one]);

  const pick = (l: Link | null) => {
    setAsking(null);
    setAiming(null);
    setPicked(l && idOf(l));
    if (l && !selection.keys.includes(l.from)) onSelection({ keys: [l.from], faces: [] });
  };
  const change = (l: Link, some: Partial<Link>) => {
    if (!wiring) return;
    onCommand(changeLink(wiring, l, some));
    // It is in the list of something else now.
    if (some.from !== undefined && some.from !== l.from && picked === idOf(l)) setPicked(`${some.from} ${wiring.from(some.from).length}`);
  };
  const often = (links: Link[], times: number) => wiring && links.length && onCommand(howOften(wiring, links, times));
  const drop = (list: Link[]) => {
    if (!wiring) return;
    setPicked(null);
    onCommand(dropLinks(wiring, list));
  };
  const add = (from: number, when: string, to: Item, does: string) => {
    if (!wiring) return;
    setAsking(null);
    setAiming(null);
    onCommand(addLink(wiring, { from, when, to, does }));
    setPicked(`${from} ${wiring.from(from).length}`);
  };
  const addMore = (from: Item, when: string, what: "sound" | "text") => {
    if (!wiring) return;
    setAiming(null);
    keep.current = from.key;
    onCommand(addNew(wiring, from, when, what));
  };
  // New things get selected, but you were still busy with what sets them off.
  useEffect(() => {
    if (keep.current !== null) onSelection({ keys: [keep.current], faces: [] });
    keep.current = null;
  }, [shown, onSelection]);
  const make = (keys: number[], m: Make) => {
    setAsking(null);
    onCommand({ do: "make", keys, class: m.class, values: m.values, material: m.material });
  };

  /** Asks what the second thing should do, or says why it can't. */
  const ask = (from: number, to: number, x: number, y: number, when?: string) => {
    if (!wiring || !map) return;
    close();
    const plain = [from, to].find((k) => !items!.has(k));
    if (plain !== undefined) return setAsking({ ask: "make", key: plain, x, y });
    const first = items!.get(from)!;
    const says = when ?? wiring.from(from)[0]?.when ?? mainWhen(wiring, first);
    if (!says) return onMessage(`A ${kindOf(first.label).name.toLowerCase()} never sets anything off. Start from a button, a zone or a door.`);
    if (!canDo(wiring, items!.get(to)!).all.length) return onMessage(`A ${kindOf(items!.get(to)!.label).name.toLowerCase()} can't be told to do anything.`);
    setAsking({ ask: "do", from, to, when: says, x, y });
  };

  /** What it most likely should do: the first thing it is not told already. */
  const aimAt = (key: number) => {
    if (!wiring || !aiming) return;
    const to = items!.get(key);
    if (!to) {
      setAiming(null);
      return onMessage("That is a plain block. Click it first and make it a door, then come back.");
    }
    const all = canDo(wiring, to).all;
    if (!all.length) return onMessage(`A ${kindOf(to.label).name.toLowerCase()} can't be told to do anything.`);
    const told = wiring.from(aiming.from).filter((l) => l.when === aiming.when && wiring.reached(l).includes(to));
    add(aiming.from, aiming.when, to, (all.find((c) => !told.some((l) => l.does.toLowerCase() === c.name.toLowerCase())) ?? all[0]).name);
  };

  const select = (s: Selection) => {
    setAsking(null);
    if (aiming && s.keys.length === 1) return aimAt(s.keys[0]);
    setPicked(null);
    onSelection(s);
  };

  // Trying it out

  const [play, setPlay] = useState<Playing | null>(null);
  const [paused, setPaused] = useState(false);
  const [slow, setSlow] = useState(false);
  /** Goes up when there is something new to show. */
  const [, setFrame] = useState(0);
  const quiet = useRef(0);
  const showNow = useCallback(
    (now: Playing) => {
      view.current?.tryOut({ poses: now.poses(), signs: now.signs(), usable: now.usable(), run: now });
      setFrame((n) => n + 1);
    },
    [view],
  );
  const stop = useCallback(() => {
    setPlay(null);
    view.current?.tryOut(null);
  }, [view]);
  /** What was selected before. */
  const before = useRef<Selection>(NOTHING);
  const quit = () => {
    stop();
    onSelection(before.current);
  };
  const start = () => {
    if (!map) return;
    if (!play) before.current = selection;
    close();
    onSelection(NOTHING);
    const now = new Playing(map, classes);
    quiet.current = 0;
    setPaused(false);
    setPlay(now);
    showNow(now);
  };
  // Another map, or a change to it.
  useEffect(() => stop, [shown, stop]);
  useEffect(() => {
    if (!play || paused) return;
    let last = performance.now();
    let frame = requestAnimationFrame(function step(time) {
      frame = requestAnimationFrame(step);
      const by = Math.min(0.1, (time - last) / 1000) * (slow ? 0.25 : 1);
      last = time;
      if (by <= 0 || play.stuck) return;
      quiet.current = play.moving || play.nextMoment() < Infinity ? 0 : quiet.current + by;
      if (quiet.current > QUIET) return;
      const [had, went] = [play.log.length, play.went.size];
      const tenth = Math.floor(play.time * 10);
      const moved = play.moving;
      play.advance(by);
      // Drawing a big map is a lot of work, so only when something is different.
      if (moved || play.moving || play.log.length !== had || play.went.size !== went) showNow(play);
      else if (Math.floor(play.time * 10) !== tenth) setFrame((n) => n + 1);
    });
    return () => cancelAnimationFrame(frame);
  }, [play, paused, slow, showNow]);
  const use = (key: number) => {
    if (!play) return;
    quiet.current = 0;
    play.click(key);
    showNow(play);
  };

  // Lines in the map

  const went = play?.went.size ?? 0;
  const wires = useMemo((): Wire[] => {
    if (!wiring || !parts.lines || (!play && !shownLines && tool !== "link")) return [];
    const near = new Set(selection.keys);
    const wanted = (l: Link) => {
      if (play) return play.went.has(idOf(l));
      if (idOf(l) === picked) return true;
      if (near.size) return near.has(l.from) || wiring.reached(l).some((i) => near.has(i.key));
      return tool === "link";
    };
    const out: Wire[] = [];
    for (const l of wiring.links) {
      if (!wanted(l)) continue;
      const id = idOf(l);
      for (const to of wiring.reached(l)) {
        if (out.length >= MOST_WIRES) return out;
        const does = doing(doesWords(to.label, l.does));
        out.push({ id, from: l.from, to: to.key, label: play ? "" : l.wait ? `${does}, after ${l.wait} s` : does, tone: play ? "went" : id === picked ? "picked" : bad.has(id) ? "bad" : "plain" });
      }
    }
    // All of them at once would be a wall of words.
    return near.size || play || out.length <= 3 ? out : out.map((o) => (o.tone === "picked" ? o : { ...o, label: "" }));
    // `went` stands for what is in `play`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [wiring, parts.lines, play, went, shownLines, tool, selection.keys, picked, bad]);
  useEffect(() => view.current?.showWires(wires, !!aiming), [view, wires, aiming]);

  /** Escape: closes one thing at a time. Says whether there was something to close. */
  const back = (): boolean => {
    if (play) return quit(), true;
    if (!asking && !aiming && !link) return false;
    close();
    return true;
  };

  // The views keep these, so they may never change. What they do can.
  const now = useRef({ select, ask, use, pick, wiring });
  now.current = { select, ask, use, pick, wiring };
  const onSelect = useCallback((s: Selection) => now.current.select(s), []);
  const onLink = useCallback((from: number, to: number, x: number, y: number) => now.current.ask(from, to, x, y), []);
  const onUse = useCallback((key: number) => now.current.use(key), []);
  const onWire = useCallback((id: string) => now.current.pick(now.current.wiring?.links.find((l) => idOf(l) === id) ?? null), []);

  return {
    wiring, wrong, bad, link, thing, asking, aiming, shownLines, parts,
    pick, change, often, drop, add, addMore, make, ask, select, close, back,
    aim: (from: number, when: string) => (setAsking(null), setPicked(null), setAiming({ from, when })),
    stopAiming: () => setAiming(null),
    showLines: setShownLines,
    command: onCommand,
    whens: (item: Item) => (wiring ? canTell(wiring, item) : { all: [], usual: 0 }),
    play, paused, slow, start, stop, quit, setPaused, setSlow,
    onSelect, onLink, onUse, onWire,
  };
}
