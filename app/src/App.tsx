import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { BuildCard, readQuality, useBuild, type Problem, type Quality } from "./Build";
import { Ask, type Question } from "./Ask";
import { EasyPanel, easyTool, Guide, Rail } from "./Beginner";
import { currentMap, editMap, newMap, openMap, restoreWork, undoMap, undoTo, type Command, type Opened } from "./commands";
import { steps, type Step } from "./guide";
import { HelpMenu, ReportWindow, useNewer } from "./HelpPanels";
import { HelperCard, HelperPanel, useAtWork } from "./HelperPanels";
import { NOBODY, ownLost, type HelperState } from "./helper";
import { dropProps, FALLING, restThings, stepsAt, type Fall, type Falling, type Toward } from "./fall";
import { FixNote, FixPanel, OpenWindow, type Offer, type Opening } from "./FinishedPanels";
import type { Fit } from "./fit";
import { FitNote, FitPanel, TooBigPanel, useFit } from "./FitPanels";
import { findMissing, isFinished, isLink } from "./finished";
import { Icon, type IconName } from "./Icon";
import { active, find, label, readKeys, type ActionId } from "./keymap";
import { KeysPanel } from "./KeysPanel";
import { did, said } from "./log";
import { LookButtons, LookMenu } from "./LookMenu";
import { fileName, listAssets, loadModel, type About, type EntityClass, type GameStatus, type Item, type MapData } from "./map";
import { askModel, cardOf, counted, followFile, followModels, inParts, isModelFile, modelBack, needsBlender, openInBlender, ownModels, pathOf, placeModel, type Card, type Own } from "./models";
import { FromFilePanel, ImportWindow, MyModelPanel, useBring } from "./OwnPanels";
import { forgetPictures, picture } from "./pictures";
import { DONE, makeRoom, readShown, warningIn, type Fix } from "./room";
import { FullPanel, RoomChip, RoomPanel, useRoom } from "./RoomPanels";
import { FollowBar, HoleChip, HolePanel, HolesPanel, OpenedNote, useHoles } from "./LeakPanels";
import { commandFor, type Hole } from "./leaks";
import { ReflectCard, ReflectOffer, ReflectPanel, useReflections } from "./ReflectPanels";
import { shareWords } from "./reflect";
import { rename } from "./links";
import { LinkMenu, LinksPanel, SayPanel } from "./LogicPanels";
import { NodeBoard } from "./NodeBoard";
import { Preferences } from "./Preferences";
import { canLink, firstMode, isShort, readPrefs, type Mode } from "./prefs";
import { TryBar, TryPanel } from "./TryPanels";
import { useLogic } from "./useLogic";
import { nextProp, readBrush, readMixes } from "./mixes";
import { Outliner } from "./Outliner";
import { tops } from "./groups";
import { HiddenChip, ThingMenu, useRightClick, Visgroups, type ThingMenuAt } from "./Visgroups";
import { clampSize, DEFAULT_SIZES, readSizes, type PanelSizes } from "./panels";
import { FittingCard, type Fitting } from "./PartsPanel";
import { forgetSheets } from "./parts";
import { LandPanel } from "./LandPanels";
import { Properties } from "./Properties";
import { BrushPanel, DropCard, DropPanel, PlacingPanel, RestMenu } from "./PropPanels";
import { PlaceCard, SnapMenu } from "./Snapping";
import { CodePanel, ScriptPanel } from "./ScriptPanels";
import { askScript, bringScript, dropScript, isScript, isScriptFile, lookAtScript, listScripts, newScript, readScript, saveScript, valuesFor, type Report, type Script, type SeenScript, type Setting, type Values } from "./scripts";
import { AddScript, ShareScript } from "./SharedScripts";
import { PhotoFrame, ShareGuide, SharePanel, UpdateWindow, useShare } from "./SharePanels";
import { Needs, useNeeds } from "./Games";
import { Shelf, type Tab } from "./Shelf";
import type { ViewLayout } from "./viewport/layout";
import { hasLand, landWith, readLand, type LandPart, type LandSettings } from "./viewport/land";
import { LOOK, type Look } from "./viewport/light";
import { PLACING, type Box, type Brush } from "./viewport/props";
import type { Viewport, WalkStyle } from "./viewport/scene";
import { EASY_SNAP, readSnap, type SnapTo } from "./viewport/snap";
import { NOTHING, type Placing, type Selection, type ToolName, type ToolSettings } from "./viewport/tools";
import { ViewportPanel } from "./viewport/ViewportPanel";
import type { World } from "./viewport/world";

/** Tools without a `tool` are planned but not built. They stay greyed out until they work. */
const TOOLS: { icon: IconName; name: string; tool?: ToolName; key?: ActionId; gap?: boolean }[] = [
  { icon: "select", name: "Select", tool: "select", key: "select" },
  { icon: "measure", name: "Measure", gap: true },
  { icon: "move", name: "Move", tool: "move", key: "move" },
  { icon: "rotate", name: "Rotate", tool: "rotate", key: "rotate" },
  { icon: "scale", name: "Resize", tool: "scale", key: "scale", gap: true },
  { icon: "box", name: "Block", tool: "block", key: "block" },
  { icon: "extrude", name: "Pull face", tool: "extrude", key: "pull" },
  { icon: "bevel", name: "Bevel" },
  { icon: "loop", name: "Loop cut" },
  { icon: "cut", name: "Cut", tool: "cut", key: "cut", gap: true },
  { icon: "terrain", name: "Terrain", tool: "terrain", key: "terrain" },
  { icon: "entity", name: "Entity", tool: "entity", key: "entity" },
  { icon: "scatter", name: "Prop brush", tool: "brush", key: "brush" },
  { icon: "nodes", name: "Make it work", tool: "link", key: "link", gap: true },
];

const TIPS: Partial<Record<ToolName, string>> = {
  select: "Click to select, Shift adds. In a flat view, drag to move or to draw a frame.",
  move: "Drag what is selected, or an arrow. Hold Shift to move a copy.",
  rotate: "Drag a ring.",
  scale: "Drag a square. The other side stays put.",
  block: "Drag a shape on the ground or a wall, then pull it out or push it in and click.",
  extrude: "Drag a face. Hold Shift for a new block.",
  cut: "Drag a line across a block to cut it in two.",
  entity: "Click where it should go.",
  link: "Click something to see its links, or drag from one thing to another.",
  brush: "Drag to paint with props. Shift rubs them out, scroll changes the size.",
  terrain: "Shape, paint and lay paths over land.",
  part: "Point at a side, scroll to the part you want, then click. Hold Shift to mirror it.",
};

const LAND_TIPS: Record<LandPart, string> = {
  new: "Pick a kind of land, drag it where you want it, then press Make it",
  shape: "Drag over the ground to shape it",
  paint: "Drag over the ground to paint it",
  path: "Click along the ground where the path should go",
};

const GRIDS = [1 / 16, 1 / 8, 1 / 4, 1 / 2, 1, 2, 4, 8, 16, 32, 64, 128, 256];
const NEW_BLOCK = "dev/dev_measuregeneric01b";
/** Working out what is behind each wall takes too long above this. */
const MOST_WALLS = 1500;
/** Beginner mode has no buttons for the rest, so their keys would only confuse. */
const EASY_KEYS: ActionId[] = ["move", "rotate", "scale", "copy", "place", "delete", "select", "part", "frame", "fit", "views", "walk", "inside", "look", "hide", "hideRest", "showAll", "undo", "redo", "play", "fall", "terrain", "import", "link", "links", "try"];
/** What still works while props fall. */
const LOOKING: ActionId[] = ["frame", "fit", "views", "walk", "inside", "look"];

export function App() {
  const [layout, setLayout] = useState<ViewLayout>(() => (localStorage.getItem("view") === "four" ? "four" : "one"));
  const [sizes, setSizes] = useState(() => readSizes(localStorage.getItem("panels")));
  const [pointer, setPointer] = useState("");
  const [version, setVersion] = useState("");
  const [shown, setShown] = useState<{ map: MapData; fresh: boolean } | null>(null);
  const [about, setAbout] = useState<About | null>(null);
  const [selection, setSelection] = useState<Selection>(NOTHING);
  const [settings, setSettings] = useState<ToolSettings>({
    tool: "select",
    grid: 16,
    snap: true,
    snapTo: EASY_SNAP,
    faces: false,
    textureLock: true,
    material: NEW_BLOCK,
    entity: { class: "info_player_start", values: [["angles", "0 0 0"]] },
    placing: PLACING,
    brush: readBrush(localStorage.getItem("brush")),
    land: readLand(localStorage.getItem("land")),
    script: null,
  });
  const [prefs, setPrefs] = useState(() => readPrefs(localStorage.getItem("prefs")));
  useEffect(() => localStorage.setItem("prefs", JSON.stringify(prefs)), [prefs]);
  const [mode, setMode] = useState<Mode>(() => firstMode(prefs, localStorage.getItem("mode")));
  const easy = mode === "beginner";
  const [inside, setInside] = useState<Record<Mode, boolean>>(() => ({
    beginner: localStorage.getItem("inside beginner") !== "no",
    advanced: localStorage.getItem("inside advanced") === "yes",
  }));
  const [lit, setLit] = useState<Record<Mode, boolean>>(() => ({
    beginner: localStorage.getItem("lit beginner") !== "no",
    advanced: localStorage.getItem("lit advanced") === "yes",
  }));
  /** The rest of the look. It starts the same as the game each time. */
  const [lookSettings, setLookSettings] = useState<Look>(LOOK);
  // Beginner has no menu for the rest, so it always is as in the game.
  const look = useMemo(() => ({ ...(easy ? LOOK : lookSettings), lit: lit[mode] }), [easy, lookSettings, lit, mode]);
  const [light, setLight] = useState<{ lamps: number | null; working: boolean }>({ lamps: null, working: false });
  const onLight = useCallback((lamps: number | null, working: boolean) => setLight({ lamps, working }), []);
  /** What you ticked in Advanced. */
  const [snapTo, setSnapTo] = useState<SnapTo>(() => readSnap(localStorage.getItem("snap to")));
  const [showSnaps, setShowSnaps] = useState(false);
  const closeSnaps = useCallback(() => setShowSnaps(false), []);
  const [placing, setPlacing] = useState<Placing | null>(null);
  const [fitting, setFitting] = useState<Fitting | null>(null);
  /** The texture whose parts were shown last. */
  const [fitted, setFitted] = useState("");
  useEffect(() => {
    if (fitting) setFitted(fitting.sheet.material);
  }, [fitting]);
  const [fall, setFall] = useState<Fall | null>(null);
  const [falling, setFalling] = useState<Falling>(FALLING);
  /** Things lie flat on slopes when they come down. */
  const [lean, setLean] = useState(false);
  const [showRest, setShowRest] = useState(false);
  const closeRest = useCallback(() => setShowRest(false), []);
  const [mixes, setMixes] = useState(() => readMixes(localStorage.getItem("mixes")));
  const [showLooks, setShowLooks] = useState(false);
  const closeLooks = useCallback(() => setShowLooks(false), []);
  const [pictures, setPictures] = useState<{ plain: string; lit: string } | null>(null);
  const [keySettings, setKeySettings] = useState(() => readKeys(localStorage.getItem("keys")));
  const keymap = active(keySettings);
  const [showKeys, setShowKeys] = useState(false);
  const [guide, setGuide] = useState(true);
  /** Whether a new map starts with it. */
  const [wantsGuide, setWantsGuide] = useState(() => localStorage.getItem("guide") !== "off");
  const showGuide = (on: boolean) => {
    localStorage.setItem("guide", on ? "on" : "off");
    setWantsGuide(on);
    setGuide(on);
  };
  const [pulse, setPulse] = useState("");
  const [played, setPlayed] = useState(false);
  /** How many brushes the map had when it was opened. */
  const [begun, setBegun] = useState(0);
  const [toolSurfaces, setToolSurfaces] = useState(false);
  const [floor, setFloor] = useState(true);
  const [busy, setBusy] = useState("");
  const [message, setMessage] = useState<{ text: string; bad: boolean; undo?: () => void } | null>(null);
  const [question, setQuestion] = useState<Question | null>(null);
  const [game, setGame] = useState<GameStatus | null>(null);
  const [assets, setAssets] = useState(0);
  const [classes, setClasses] = useState<EntityClass[]>([]);
  const [missing, setMissing] = useState<ReturnType<World["missing"]> | null>(null);
  const [left, setLeft] = useState<{ folder: string; path: string | null; time: number }[]>([]);
  const [quality, setQuality] = useState<Quality>(readQuality);
  const [scripts, setScripts] = useState<Script[]>([]);
  /** What you changed in each script, kept while the editor is open. */
  const [changed, setChanged] = useState<Record<string, Values>>({});
  const [pinned, setPinned] = useState(false);
  const [report, setReport] = useState<Report | string | null>(null);
  const onPin = useCallback((on: boolean) => {
    setPinned(on);
    if (!on) setReport(null);
  }, []);
  /** The setting that gets the next thing you click on the shelf. */
  const [picking, setPicking] = useState<Setting | null>(null);
  /** Whether the code of the script is open. */
  const [coding, setCoding] = useState(false);
  const view = useRef<Viewport | null>(null);
  const map = shown?.map ?? null;
  const share = useShare(view, about?.path ?? null, about?.versions.at(-1)?.[0] ?? 0, assets);
  const [helper, setHelper] = useState<HelperState>(NOBODY);
  const [showHelper, setShowHelper] = useState(false);
  const atWork = useAtWork(helper);
  const building = useBuild(setQuestion);
  const startBuild = building.start;
  const change = useCallback((some: Partial<ToolSettings>) => setSettings((s) => ({ ...s, ...some })), []);

  // Jobs run one after the other, so two quick edits can never overtake each other.
  const line = useRef(Promise.resolve());
  const run = useCallback((text: string, job: () => Promise<void>): Promise<boolean> => {
    const mine = line.current.then(async () => {
      setBusy(text);
      try {
        await job();
        return true;
      } catch (e) {
        setMessage({ text: String(e), bad: true });
        return false;
      } finally {
        setBusy("");
      }
    });
    line.current = mine.then(() => {});
    return mine;
  }, []);

  const show = useCallback(({ map, about }: Opened, fresh: boolean) => {
    setShown({ map, fresh });
    setAbout(about);
    setSelection((old) => {
      if (fresh) return NOTHING;
      const here = new Map(map.items.map((i) => [i.key, i.sides]));
      if (about.select) return { keys: about.select.filter((k) => here.has(k)), faces: [] };
      return { keys: old.keys.filter((k) => here.has(k)), faces: old.faces.filter((f) => f.side < (here.get(f.key) ?? 0)) };
    });
    if (fresh) setMessage(null);
  }, []);

  const command = useCallback(
    (c: Command, fallback: Command | null = null) =>
      void run("", async () => {
        did(c.do);
        try {
          const own = c.do === "addEntity" ? ownNow.current : null;
          const card = own && cardOf(own, c.do === "addEntity" ? (c.values.find(([k]) => k === "model")?.[1] ?? "") : "");
          // Its blocks and ladders go along with it.
          if (card && inParts(card) && c.do === "addEntity") show(await placeModel({ name: card.name, class: c.class, origin: c.origin, values: c.values }), false);
          else show(await editMap(c), false);
        } catch (e) {
          // The last thing you saw did work, so do that.
          if (fallback && c.do !== "script" && JSON.stringify(fallback) !== JSON.stringify(c)) return show(await editMap(fallback), false);
          view.current?.dropPreview();
          view.current?.endFall();
          throw e;
        }
        setMessage((m) => (m?.bad ? null : m));
        // Next you shape what you just made.
        if (c.do === "addLand") {
          setSettings((s) => ({ ...s, land: { ...s.land, part: "shape" } }));
          // Selected it would be all orange, and the lines of the floor would run through the grass.
          setSelection(NOTHING);
          setFloor(false);
        }
        // Done with what was selected. Going on would do it all again.
        if (c.do === "script" && !c.at.length) change({ tool: "select" });
      }),
    [run, show, change],
  );

  // What sets off what

  const parts = prefs[mode];
  const logic = useLogic({ shown, classes, selection, parts, tool: settings.tool, view, onCommand: command, onSelection: setSelection, onMessage: useCallback((text: string) => setMessage({ text, bad: false }), []) });
  const stopTrying = logic.stop;
  const askLink = logic.onLink;
  const onLink = useCallback(
    (from: number, to: number, x: number, y: number) => {
      const r = document.querySelector(".viewport")!.getBoundingClientRect();
      askLink(from, to, r.left + x, r.top + y);
    },
    [askLink],
  );
  useEffect(() => stopTrying(), [settings.tool, mode, share.photo, stopTrying]);
  /** Links go by name, so a new name has to go into them too. */
  const edit = (c: Command) => {
    const item = c.do === "setValues" && c.keys.length === 1 && c.values.length === 1 && c.values[0][0].toLowerCase() === "targetname" ? logic.wiring?.items.get(c.keys[0]) : null;
    command(item && c.do === "setValues" ? rename(logic.wiring!, item, c.values[0][1].trim()) : c);
  };

  // Your own models

  const [own, setOwn] = useState<Own>({ home: "", cards: [] });
  const ownNow = useRef(own);
  ownNow.current = own;
  /** The prop tool has a model of yours, not one from the shelf. Only Beginner shows the difference. */
  const [mine, setMine] = useState(false);
  /** What each one looked like before it changed. */
  const [olds, setOlds] = useState<Record<string, ImageBitmap | null>>({});
  const readOwn = useCallback(async () => {
    const now = await ownModels();
    ownNow.current = now;
    setOwn(now);
    return now;
  }, []);
  useEffect(() => void readOwn().catch(() => {}), [readOwn]);
  const ownUsed = useMemo(() => counted(own, map), [own, map]);
  const usedNow = useRef(ownUsed);
  usedNow.current = ownUsed;
  /** Shows the new version of a model, wherever it is. */
  const renewed = useCallback(
    async (card: Card, version: boolean) => {
      const known = ownNow.current.cards.some((c) => c.name === card.name);
      const { home } = await readOwn();
      const path = pathOf(home, card.name);
      if (version) {
        const old = await picture("prop", path, () => true);
        setOlds((o) => ({ ...o, [card.name]: old }));
      }
      const inside = [`models/${home}/${card.name}/`, `${home}/${card.name}/`];
      forgetPictures((n) => n === path || inside.some((f) => n.startsWith(f)));
      await view.current?.assets.renew([path, pathOf(home, `${card.name}_prop`)], inside);
      // The shelf has one more.
      if (!known) setAssets((n) => n + 1);
      if (!usedNow.current.get(card.name)) return;
      await run("", async () => show(await currentMap(), false));
      view.current?.relight();
    },
    [readOwn, run, show],
  );
  const takeUp = useRef((_path: string) => Promise.resolve());
  const bring = useBring(easy, async (card) => {
    await renewed(card, false);
    // Those in the map changed, and that is what you came for.
    if (!easy && usedNow.current.get(card.name)) return setMessage({ text: `${fileName(card.file)} is up to date in the map.`, bad: false });
    await takeUp.current(pathOf(ownNow.current.home, card.name));
  });
  const importFile = (given?: string) =>
    void (async () => {
      const path = given ?? (await askModel());
      if (!path) return;
      if (!map) await load(newMap, true);
      share.close();
      setShowHelper(false);
      setShowFix(false);
      closeMeters();
      setSelection(NOTHING);
      if (easy) {
        setMine(true);
        change({ tool: "entity", faces: false, entity: { class: "", values: [] } });
      }
      bring.open(path);
    })();
  const useMine = () => {
    setSelection(NOTHING);
    setMine(true);
    const card = own.cards.find((c) => c.file === bring.file);
    if (card) return void takeUp.current(pathOf(own.home, card.name));
    change({ tool: "entity", faces: false, entity: { class: "", values: [] } });
  };
  const goBackTo = useCallback(
    (name: string) =>
      void (async () => {
        try {
          const card = await modelBack(name);
          await renewed(card, true);
          setMessage({ text: `The older ${fileName(card.file)} is back.`, bad: false, undo: () => goBackTo(name) });
        } catch (e) {
          setMessage({ text: String(e), bad: true });
        }
      })(),
    [renewed],
  );
  const followed = [...ownUsed.keys()].sort().join(" ");
  useEffect(() => {
    if (!followed) return;
    const names = followed.split(" ");
    // Pictures to look back at later.
    for (const n of names) void picture("prop", pathOf(ownNow.current.home, n), () => true);
    let here = true;
    let timer = 0;
    const look = async () => {
      const list = await followModels(names).catch(() => []);
      for (const { card, error, name } of list) {
        const file = fileName(ownNow.current.cards.find((c) => c.name === name)?.file ?? name);
        if (!card) {
          setMessage({ text: `You saved ${file}, but it can't be used like this. ${error}`, bad: true });
          continue;
        }
        await renewed(card, true);
        setMessage({ text: `You saved ${file}. The map shows the new one.`, bad: false, undo: () => goBackTo(name) });
      }
      if (here) timer = window.setTimeout(look, 1500);
    };
    timer = window.setTimeout(look, 1500);
    return () => {
      here = false;
      clearTimeout(timer);
    };
  }, [followed, renewed, goBackTo]);

  const undo = useCallback((redo: boolean) => (did(redo ? "redo" : "undo"), void run("", async () => show(await undoMap(redo), false))), [run, show]);

  const save = useCallback(
    (as: boolean) =>
      run("Saving", async () => {
        const noName = !aboutNow.current?.path;
        let path = aboutNow.current?.path ?? null;
        if (as || noName) {
          path = await invoke<string | null>("save_map_as");
          if (!path) throw "The map was not saved.";
        } else await invoke("save_map");
        setAbout((a) => a && { ...a, path, changed: false });
        setMessage({ text: "Saved.", bad: false });
      }),
    [run],
  );
  const aboutNow = useRef(about);
  aboutNow.current = about;

  /** Asks about unsaved work before something that would drop it. */
  const leave = useCallback(
    (then: () => void) => {
      const a = aboutNow.current;
      if (!a?.changed) return then();
      setQuestion({
        title: `Save ${a.path ? fileName(a.path) : "the new map"} first?`,
        text: "It has changes that are not saved.",
        choices: [
          { label: "Cancel" },
          { label: "Don't save", run: then },
          { label: "Save", main: true, run: () => void save(false).then((ok) => ok && then()) },
        ],
      });
    },
    [save],
  );

  const load = useCallback(
    (job: () => Promise<Opened>, grid: boolean) =>
      run("Opening", async () => {
        did("open");
        const opened = await job();
        show(opened, true);
        setFloor(grid || !opened.map.items.length);
        setPlayed(false);
        setBegun(opened.map.items.filter((i) => i.kind === "brush").length);
        // The guide is for a first map, so a finished one starts without it.
        setGuide(!opened.map.items.length && localStorage.getItem("guide") !== "off");
        change({ tool: "select", faces: false });
      }),
    [run, show, change],
  );
  /** The window for links and finished maps, when it is open. */
  const [opening, setOpening] = useState<Opening | null>(null);
  const open = useCallback(
    (given?: string) =>
      void (async () => {
        const path = given ?? (await invoke<string | null>("ask_open"));
        if (!path) return;
        // A finished map has to be taken apart first. It comes back here as a .vmf file.
        if (isFinished(path)) return setOpening({ file: path });
        setOpening(null);
        leave(() => void load(() => openMap(path), false));
      })(),
    [leave, load],
  );
  const opened = (file: string, guarded: boolean) => {
    setOpening(null);
    leave(() => {
      fits.expect();
      void load(() => openMap(file), false).then((ok) => {
        if (!ok) return;
        if (guarded) setQuestion({ title: "Ask the maker first", text: "Whoever made this map marked it as not to be taken apart. You can look at it, but ask them before you use anything from it.", choices: [{ label: "OK", main: true }] });
      });
    });
  };
  useEffect(() => {
    const onPaste = (e: ClipboardEvent) => {
      const text = e.clipboardData?.getData("text") ?? "";
      if (document.querySelector("dialog[open]") || (e.target instanceof HTMLElement && e.target.closest("input, textarea"))) return;
      // A number alone could be anything.
      if (isLink(text) && text.includes("/")) setOpening({ link: text.trim() });
      else if (isScript(text)) scriptGiven.current({ text });
    };
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, []);
  const scriptGiven = useRef((_from: { file: string } | { text: string }) => {});
  const dropped = useRef(importFile);
  dropped.current = importFile;
  const create = useCallback(() => leave(() => void load(newMap, true).then(() => change({ tool: easy ? "room" : "block" }))), [leave, load, change, easy]);

  useEffect(() => localStorage.setItem("view", layout), [layout]);
  useEffect(() => localStorage.setItem("quality", quality), [quality]);
  useEffect(() => localStorage.setItem("snap to", JSON.stringify(snapTo)), [snapTo]);
  useEffect(() => change(easy ? { snap: true, snapTo: EASY_SNAP } : { snapTo }), [easy, snapTo, change]);
  useEffect(() => localStorage.setItem("mode", mode), [mode]);
  useEffect(() => localStorage.setItem("brush", JSON.stringify(settings.brush)), [settings.brush]);
  useEffect(() => {
    const { fresh, ...rest } = settings.land;
    localStorage.setItem("land", JSON.stringify({ ...rest, fresh: { ...fresh, picture: null } }));
  }, [settings.land]);
  useEffect(() => localStorage.setItem("mixes", JSON.stringify(mixes)), [mixes]);
  useEffect(() => localStorage.setItem("keys", JSON.stringify(keySettings)), [keySettings]);
  useEffect(() => {
    localStorage.setItem("inside beginner", inside.beginner ? "yes" : "no");
    localStorage.setItem("inside advanced", inside.advanced ? "yes" : "no");
  }, [inside]);
  useEffect(() => {
    localStorage.setItem("lit beginner", lit.beginner ? "yes" : "no");
    localStorage.setItem("lit advanced", lit.advanced ? "yes" : "no");
  }, [lit]);
  // Small pictures of the view itself, taken again when better light arrives.
  useEffect(() => {
    if (!showLooks || !view.current) return;
    setPictures({ plain: view.current.snapshot(false, 264, 156), lit: view.current.snapshot(true, 264, 156) });
  }, [showLooks, light, lookSettings.brightness]);
  useEffect(() => {
    if (!pulse) return;
    const timer = setTimeout(() => setPulse(""), 3000);
    return () => clearTimeout(timer);
  }, [pulse]);
  useEffect(() => localStorage.setItem("panels", JSON.stringify(sizes)), [sizes]);
  useEffect(() => {
    if (message) said(message.text);
    if (message && !message.bad) {
      const timer = setTimeout(() => setMessage(null), message.undo ? 10000 : 3000);
      return () => clearTimeout(timer);
    }
  }, [message]);
  useEffect(() => {
    invoke<string>("app_version").then(setVersion, () => setVersion("not connected"));
    invoke<typeof left>("found_work").then(setLeft, () => {});
    // After the window started again its map is still there, and newer than the file.
    void currentMap().then(
      (had) => void load(async () => had, true),
      () => invoke<string | null>("start_file").then((p) => (p ? open(p) : undefined), () => {}),
    );
    const drops = getCurrentWebview().onDragDropEvent((e) => {
      const [path] = e.payload.type === "drop" ? e.payload.paths : [];
      if (!path || document.querySelector("dialog[open]:not(.import, .open-map)")) return;
      if (isScriptFile(path)) scriptGiven.current({ file: path });
      else if (isModelFile(path)) dropped.current(path);
      else open(path);
    });
    const closing = listen("close-asked", () => leave(() => void invoke("quit", { keep: false })));
    return () => {
      void drops.then((stop) => stop());
      void closing.then((stop) => stop());
    };
  }, [open, load, leave]);
  useEffect(() => {
    const heard = (g: GameStatus) => {
      setGame(g);
      setAssets((n) => n + 1);
      invoke<EntityClass[]>("entity_classes").then(setClasses, () => {});
    };
    const later = listen<GameStatus>("game", (e) => {
      heard(e.payload);
      // New places to look: the game was found, or its Workshop addons are ready.
      forgetSheets();
      view.current?.assets.retryMissing();
      view.current?.relight();
    });
    invoke<GameStatus>("game_status").then(heard, () => {});
    return () => void later.then((stop) => stop());
  }, []);

  // What the map is missing

  const [offer, setOffer] = useState<Offer | null>(null);
  const [searching, setSearching] = useState(false);
  const [showFix, setShowFix] = useState(false);
  /** The note was closed for these. */
  const [fixLater, setFixLater] = useState("");
  const lost = useMemo(() => (map && game?.gmod && !game.workshop_loading && missing && !missing.waiting ? [...new Set([...missing.missing, ...missing.models])] : null), [map, game, missing]);
  const lostKey = lost?.join("\n") ?? null;
  const lostNow = useRef(missing);
  lostNow.current = missing;
  const openPath = about?.path ?? "";
  useEffect(() => {
    // Not known at the moment. What was found stays until it is.
    if (lostKey === null) return;
    setOffer(null);
    setSearching(!!lostKey);
    if (!lostKey) return setShowFix(false);
    let here = true;
    const timer = setTimeout(() => {
      const now = lostNow.current;
      void findMissing(now?.missing ?? [], now?.models ?? [])
        .then((o) => here && setOffer(o), () => {})
        .finally(() => here && setSearching(false));
    }, 700);
    return () => {
      here = false;
      clearTimeout(timer);
    };
  }, [lostKey, openPath]);
  const fix = () => (share.close(), setShowHelper(false), closeMeters(), setShowFix(true));
  const fixPanel = showFix && !!lost?.length && (
    <FixPanel missing={lost} offer={offer} searching={searching} onDone={() => setMessage({ text: "Added. The map shows them now.", bad: false })} onClose={() => setShowFix(false)} />
  );

  // How full the map is

  const short = isShort(prefs, easy);
  const fits = useFit({
    shown,
    version: about?.versions.at(-1)?.[0] ?? 0,
    onShow: (opened) => {
      show({ ...opened, about: { ...opened.about, select: null } }, false);
      setSelection(NOTHING);
      setAssets((n) => n + 1);
      void readOwn().catch(() => {});
    },
    onSay: (text, bad) => setMessage({ text, bad }),
  });
  const [showFit, setShowFit] = useState(false);
  /** The note was closed for this one. */
  const [fitLater, setFitLater] = useState<Fit | null>(null);
  const mapRoom = useRoom(shown, building, fits.counted);
  const full = mapRoom && prefs.warn && warningIn(mapRoom.now);
  const [showRoom, setShowRoom] = useState(false);
  const [roomAs, setRoomAs] = useState(readShown);
  const [showSettings, setShowSettings] = useState(false);
  const closeSettings = useCallback(() => setShowSettings(false), []);
  const [showHelp, setShowHelp] = useState(false);
  const closeHelp = useCallback(() => setShowHelp(false), []);
  const [reporting, setReporting] = useState(false);
  const newer = useNewer(prefs.news);
  const [making, setMaking] = useState(false);
  /** The fix you are looking at, and the version of the map it made. */
  const [roomFix, setRoomFix] = useState<{ fix: Fix["do"]; version: number } | null>(null);
  const openRoom = () => (share.close(), setShowHelper(false), setShowFix(false), setRoomFix(null), setShowHoles(false), setShowFit(false), setShowReflect(false), setShowRoom(!showRoom));
  const openFit = () => {
    share.close();
    setShowHelper(false);
    setShowFix(false);
    closeMeters();
    setShowFit(true);
    building.forget();
    if (!fits.fit && !fits.doing) void fits.count();
  };
  const closeMeters = () => (setShowRoom(false), setShowHoles(false), setShowFit(false), setShowReflect(false));
  /** Where to look once the view has the changed map. */
  const flyTo = useRef<number[] | null>(null);
  useEffect(() => {
    if (flyTo.current?.length) view.current?.frame(flyTo.current);
    flyTo.current = null;
  }, [shown]);
  const onRoomFix = (fix: Fix) => {
    setMaking(true);
    void run(fix.do === "props" ? "Making the prop" : "Making room", async () => {
      const opened = await makeRoom(fix);
      if (fix.do === "props") flyTo.current = opened.about.select ?? null;
      show(opened, false);
      if (fix.do === "props") {
        setAssets((n) => n + 1);
        void readOwn().catch(() => {});
      }
      if (short) setRoomFix({ fix: fix.do, version: opened.about.versions.at(-1)?.[0] ?? 0 });
      else setMessage({ text: DONE[fix.do], bad: false, undo: () => undo(false) });
    }).finally(() => setMaking(false));
  };
  const roomParts = mapRoom && {
    ...mapRoom,
    as: roomAs,
    busy: making,
    onShow: (keys: number[]) => goTo({ keys, leak: false }),
    onFix: onRoomFix,
    onClose: () => setShowRoom(false),
  };
  const roomPanel =
    showRoom &&
    map &&
    roomParts &&
    (short ? (
      <FullPanel
        {...roomParts}
        // After another change one undo would take back that instead.
        tried={roomFix?.version === about?.versions.at(-1)?.[0] ? (roomFix?.fix ?? null) : null}
        onKeep={() => setRoomFix(null)}
        onBack={() => (setRoomFix(null), undo(false))}
      />
    ) : (
      <RoomPanel {...roomParts} />
    ));

  const fitParts = {
    fitting: fits,
    busy: !!building.step,
    onShow: (keys: number[]) => goTo({ keys, leak: false }),
    onBack: () => undo(false),
    onClose: () => (setFitLater(fits.fit), setShowFit(false)),
  };
  const fitPanel = showFit && map && (short ? <TooBigPanel {...fitParts} /> : <FitPanel {...fitParts} as={roomAs} />);

  // Holes, before a build finds them

  const mapVersion = about?.versions.at(-1)?.[0] ?? 0;
  const [showHoles, setShowHoles] = useState(false);
  const holes = useHoles(shown, mapVersion, prefs.look || showHoles);
  const [holeAt, setHoleAt] = useState(0);
  const allHoles = holes.leaks?.holes ?? [];
  const holeNow = Math.min(holeAt, Math.max(0, allHoles.length - 1));
  const hole: Hole | undefined = allHoles[holeNow];
  /** Only when one undo closes the map again. */
  const undoOpens = holes.opened?.version === mapVersion && (about?.versions.at(-2)?.[0] ?? 0) === holes.opened.closed;
  /** A map somebody just started is always open, so that says nothing in Beginner. */
  const tellHoles = !easy || showHoles || !prefs.look || holes.wasClosed || allHoles.some((h) => h.kind === "gap" || h.kind === "soft");
  const goToHole = (h: Hole) => {
    if (h.kind !== "gap") setSelection({ keys: h.keys, faces: [] });
    if (h.fill) {
      const { low, high } = h.fill;
      view.current?.lookAt([low[0] - 64, low[1] - 64, low[2] - 64], [high[0] + 64, high[1] + 64, high[2] + 64]);
    } else if (h.kind === "gap") view.current?.frameLeak();
    else view.current?.frame(h.keys);
  };
  const openHoles = (n = 0) => {
    share.close();
    setShowHelper(false);
    setShowFix(false);
    setShowRoom(false);
    setShowFit(false);
    setShowReflect(false);
    setHoleAt(n);
    setShowHoles(true);
  };
  const fixHole = (h: Hole) => {
    const c = commandFor(h);
    holes.forget();
    if (c) command(c);
  };
  const holeParts = {
    holes,
    on: prefs.look,
    picked: holeNow,
    onPick: (n: number) => (setHoleAt(n), allHoles[n] && goToHole(allHoles[n])),
    onFix: fixHole,
    onClose: () => setShowHoles(false),
  };
  const holesPanel = showHoles && map && (short ? <HolePanel {...holeParts} /> : <HolesPanel {...holeParts} />);

  // Reflections

  const [showReflect, setShowReflect] = useState(false);
  const editNow = useCallback((c: Command) => run("", async () => show(await editMap(c), false)), [run, show]);
  const reflecting = useReflections({ shown, building, quality: easy ? "quick" : quality, on: showReflect || share.open, edit: editNow });
  const openReflect = () => {
    share.close();
    setShowHelper(false);
    setShowFix(false);
    closeMeters();
    setShowReflect(true);
  };
  const reflectPanel = showReflect && map && !easy && (
    <ReflectPanel
      reflecting={reflecting}
      selected={selection.keys}
      busy={!!building.step || !!share.doing}
      onShow={(key) => (setSelection({ keys: [key], faces: [] }), view.current?.frame([key]))}
      onPlace={() => addFor("env_cubemap")}
      onCommand={command}
      onClose={() => setShowReflect(false)}
    />
  );

  // An AI helper

  useEffect(() => {
    const heard = listen<HelperState>("helper", (e) => setHelper(e.payload));
    invoke<HelperState>("helper_state").then(setHelper, () => {});
    let timer = 0;
    let fresh = false;
    // Something you are drawing or dragging is finished first.
    const update = () => {
      timer = 0;
      if (!fresh && view.current?.busy) return void (timer = window.setTimeout(update, 150));
      const other = fresh;
      fresh = false;
      if (other) void load(currentMap, true);
      else void run("", async () => show(await currentMap(), false));
    };
    const changed = listen<{ fresh: boolean }>("map-changed", (e) => {
      fresh ||= e.payload.fresh;
      timer ||= window.setTimeout(update);
    });
    return () => {
      clearTimeout(timer);
      void heard.then((stop) => stop());
      void changed.then((stop) => stop());
    };
  }, [load, run, show]);
  const versions = about?.versions ?? [];
  const goBack = (version: number, stop: boolean) => {
    const back = () =>
      void run("", async () => {
        if (stop) await invoke("helper_stop", { stop: true });
        show(await undoTo(version), false);
      });
    const own = ownLost(versions, version);
    if (!own) return back();
    setQuestion({
      title: own === 1 ? "Also undo a change of yours?" : `Also undo ${own} changes of yours?`,
      text: "You made them after the AI's, so they go too. Redo can bring everything back.",
      choices: [{ label: "Cancel" }, { label: "Undo all of it", main: true, run: back }],
    });
  };
  const helperParts = {
    state: helper,
    versions,
    onStop: (stop: boolean) => void run("", () => invoke("helper_stop", { stop })),
    onBack: goBack,
  };
  const helperPanel = showHelper ? (
    <HelperPanel {...helperParts} onSwitch={(on) => void run("", () => invoke("helper_on", { on }))} onClose={() => setShowHelper(false)} />
  ) : (
    fixPanel || fitPanel || roomPanel || holesPanel || reflectPanel
  );

  // Scripts

  const reload = useCallback(async () => {
    const list = await listScripts();
    setScripts(list);
    // Its code may be different now. A script with a mistake keeps its last settings until it is fixed.
    setSettings((s) => {
      if (!s.script) return s;
      const tool = list.find((x) => x.id === s.script!.id)?.tool;
      return { ...s, script: { ...s.script, place: tool?.place ?? s.script.place, version: s.script.version + 1 } };
    });
    return list;
  }, []);
  useEffect(() => {
    const again = () => void reload().catch((e) => setMessage({ text: String(e), bad: true }));
    again();
    // They may have been changed in another program.
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [reload]);
  const useScript = useCallback(
    (s: Script) => {
      setReport(s.problem ? `${s.problem.line ? `Line ${s.problem.line}: ` : ""}${s.problem.text}` : null);
      setPicking(null);
      if (s.tool?.place !== "selection") setSelection(NOTHING);
      setSettings((old) => ({ ...old, tool: "script", faces: false, script: { id: s.id, place: s.tool?.place ?? "point", values: s.tool ? valuesFor(s.tool, changed[s.id] ?? {}) : {}, version: 0 } }));
    },
    [changed],
  );
  const setValue = (name: string, value: Values[string]) => {
    const { script } = settings;
    if (!script) return;
    const values = { ...script.values, [name]: value };
    setChanged((c) => ({ ...c, [script.id]: values }));
    change({ script: { ...script, values } });
  };
  /** Opens the code of a script that was just made. */
  const openNew = (make: () => Promise<string>) =>
    void run("", async () => {
      const id = await make();
      const made = (await reload()).find((s) => s.id === id);
      if (!made) throw "The new script is gone.";
      useScript(made);
      setCoding(true);
    });
  /** A script from somebody else that was given and not added yet. */
  const [given, setGiven] = useState<SeenScript | null>(null);
  const [giving, setGiving] = useState<Script | null>(null);
  scriptGiven.current = (from) => void run("", async () => setGiven(await lookAtScript(from)));
  const addGiven = (seen: SeenScript) => {
    setGiven(null);
    void run("", async () => {
      const id = await bringScript(seen);
      const added = (await reload()).find((s) => s.id === id);
      if (added && map) useScript(added);
      setMessage({ text: `${seen.tool?.name ?? "The script"} is ${easy ? 'on the left, under "More"' : "on the shelf, under Scripts"}.`, bad: false });
    });
  };
  const copyScript = (s: Script) => {
    const copy = () => openNew(async () => saveScript(s.id, await readScript(s.id)));
    if (!s.other) return copy();
    setQuestion({
      title: "Make it yours?",
      text: "Your own scripts may do more than those of others: they can also put code in a map that runs in Garry's Mod. Only do this when you trust who made it, or read the code first.",
      choices: [{ label: "Cancel" }, { label: "Make my own copy", main: true, run: copy }],
    });
  };
  const dropOther = (s: Script) =>
    setQuestion({
      title: `Take ${s.tool?.name ?? s.id} off the shelf?`,
      text: "The script is deleted. What it made in your maps stays.",
      choices: [
        { label: "Cancel" },
        {
          label: "Take it off",
          main: true,
          run: () =>
            void run("", async () => {
              await dropScript(s.id);
              change({ tool: "select" });
              await reload();
            }),
        },
      ],
    });
  const script = settings.tool === "script" ? (scripts.find((s) => s.id === settings.script?.id) ?? null) : null;
  useEffect(() => {
    if (settings.tool === "script") return;
    setCoding(false);
    setPicking(null);
    setReport(null);
  }, [settings.tool]);

  const play = useCallback(() => void startBuild(easy ? "quick" : quality, false), [startBuild, easy, quality]);
  const changeBrush = useCallback((some: Partial<Brush>) => setSettings((s) => ({ ...s, brush: { ...s.brush, ...some } })), []);
  // The views keep this one, so it may never change.
  const scrollLand = useCallback((some: Partial<LandSettings>) => setSettings((s) => ({ ...s, land: { ...s.land, ...some } })), []);
  /** Only a map without anything needs a sky of its own. */
  const bare = !map?.items.length;
  const changeLand = useCallback(
    (some: Partial<LandSettings>) =>
      setSettings(({ land, ...s }) => ({ ...s, land: { ...land, ...(some.part === "new" && land.part !== "new" ? { fresh: { ...land.fresh, ready: bare } } : {}), ...some } })),
    [bare],
  );
  /** The terrain you touched last, and how many points your path has. */
  const [landKey, setLandKey] = useState<number | null>(null);
  const [linePoints, setLinePoints] = useState(0);
  const onTerrain = settings.tool === "terrain";
  const group = useMemo(() => (map && onTerrain ? landWith(map, landKey) : null), [map, onTerrain, landKey]);
  const usePart = () => {
    setSelection(NOTHING);
    setFitted("");
    change({ tool: "part", faces: false });
  };

  // Out of sight

  const hidden = useMemo(() => (map ? tops(map.items).filter((i) => i.hidden).map((i) => i.key) : []), [map]);
  const hide = (keys: number[], on: boolean) => {
    if (!map || !keys.length) return;
    if (on) {
      // What you can't see must not stay selected, or the next key would change it.
      const gone = new Set(keys);
      const owner = new Map(map.items.map((i) => [i.key, i.parent === null ? i.key : map.items[i.parent].key]));
      const stays = (k: number) => !gone.has(k) && !gone.has(owner.get(k) ?? k);
      setSelection((s) => ({ keys: s.keys.filter(stays), faces: s.faces.filter((f) => stays(f.key)) }));
    }
    command({ do: "hide", keys, hide: on });
  };
  const hideRest = () => {
    if (!map) return;
    const kept = new Set([...selection.keys, ...selection.faces.map((f) => f.key)]);
    if (!kept.size) return setMessage({ text: "Select what you want to keep in sight first.", bad: false });
    map.items.forEach((i) => i.parent !== null && kept.has(i.key) && kept.add(map.items[i.parent].key));
    hide(tops(map.items).filter((i) => !i.hidden && !kept.has(i.key)).map((i) => i.key), true);
  };
  const hidePicked = () => {
    const keys = [...new Set([...selection.keys, ...selection.faces.map((f) => f.key)])];
    if (!keys.length) return setMessage({ text: "Select something to hide first.", bad: false });
    hide(keys, true);
  };
  const [walking, setWalking] = useState<WalkStyle | null>(null);
  const [thingMenu, setThingMenu] = useState<ThingMenuAt | null>(null);
  const closeThingMenu = useCallback(() => setThingMenu(null), []);
  useEffect(() => setThingMenu(null), [shown, mode]);
  // As in the game the mouse is taken, so there is nothing to click a menu with.
  useRightClick(view, !!map && !fall && !share.photo && !logic.play && walking !== "game" && ["select", "move", "rotate", "scale"].includes(settings.tool), (at) => {
    if (at.key === null && !hidden.length) return;
    if (at.key !== null && !selection.keys.includes(at.key)) setSelection({ keys: [at.key], faces: [] });
    setThingMenu(at);
  });
  const [listTab, setListTab] = useState<"outliner" | "visgroups">(() => (localStorage.getItem("list tab") === "visgroups" ? "visgroups" : "outliner"));
  useEffect(() => localStorage.setItem("list tab", listTab), [listTab]);
  const listSize = listTab === "visgroups" ? ("groups" as const) : ("outliner" as const);
  const pickMany = useCallback((keys: number[], add: boolean) => setSelection((s) => ({ faces: [], keys: !add ? keys : keys.length === 1 && s.keys.includes(keys[0]) ? s.keys.filter((k) => k !== keys[0]) : [...new Set([...s.keys, ...keys])] })), []);

  // Props that come to rest

  const rest = (way: Toward) =>
    void run("", async () => {
      const { keys } = selection;
      if (!keys.length) return;
      const { list, lost } = await restThings(keys, way, lean);
      const nothing = { down: "under", up: "above", wall: "next to" }[way];
      if (list.length) {
        view.current?.remember(list.map((s) => s.key));
        show(await editMap({ do: "each", list }), false);
      }
      if (lost) setMessage({ text: `There is nothing ${nothing} ${lost === 1 ? (keys.length === 1 ? "it" : "one of them") : `${lost} of them`}.`, bad: false });
      else if (!list.length) setMessage({ text: "It is already there.", bad: false });
    });
  const letFall = useCallback(
    (keys: number[], how: Falling, seed: number) =>
      void run("", async () => {
        setShowRest(false);
        const next = await dropProps(keys, how, seed);
        setFall(next);
      }),
    [run],
  );
  const putBack = () => {
    setFall(null);
    view.current?.endFall();
  };
  // Another map, or a change to it. The fall no longer fits.
  useEffect(() => setFall(null), [shown]);
  const { bounce, push, others } = falling;
  const tried = useRef({ bounce, push, others });
  useEffect(() => {
    if (!fall || (tried.current.bounce === bounce && tried.current.push === push && tried.current.others === others)) return;
    const timer = setTimeout(() => {
      tried.current = { bounce, push, others };
      letFall(fall.asked, { ...FALLING, bounce, push, others }, fall.seed);
    }, 200);
    return () => clearTimeout(timer);
  }, [fall, bounce, push, others, letFall]);
  const startFall = () => {
    const props = map?.items.filter((i) => selection.keys.includes(i.key) && i.kind === "entity" && i.model).map((i) => i.key) ?? [];
    if (!props.length) return setMessage({ text: "Select one or more props first.", bad: false });
    // Beginner has no panel for the rest, so it always starts the same.
    const how = easy ? FALLING : falling;
    if (easy) setFalling(FALLING);
    tried.current = { bounce: how.bounce, push: how.push, others: how.others };
    letFall(props, how, 0);
  };

  const walk = () => {
    if (walking) return view.current?.endWalk();
    if (!view.current?.walk(prefs.walk)) setMessage({ text: "There is no floor to stand on here. Look at a floor and try again.", bad: false });
  };

  /** Everything a key can be set to. */
  const act = (action: ActionId) => {
    if (action === "views") return setLayout((l) => (l === "one" ? "four" : "one"));
    if (!map) return;
    const { keys, faces } = selection;
    const step = (by: number) => setSettings((s) => ({ ...s, grid: GRIDS[Math.min(GRIDS.length - 1, Math.max(0, GRIDS.indexOf(s.grid) + by))] }));
    switch (action) {
      case "undo":
      case "redo":
        return undo(action === "redo");
      case "finer":
        return step(-1);
      case "coarser":
        return step(1);
      case "move":
      case "rotate":
      case "scale":
      case "copy":
      case "place":
        return void view.current?.act(action);
      case "pull":
        return view.current?.act("pull") ? undefined : change({ tool: "extrude" });
      case "delete":
        if (logic.link) return logic.drop([logic.link]);
        return keys.length ? command({ do: "delete", keys }) : undefined;
      case "select":
      case "block":
      case "cut":
      case "entity":
        return change({ tool: action, faces: action === "select" && settings.faces });
      case "faces":
        return change({ faces: !settings.faces, tool: "select" });
      case "part":
        return usePart();
      case "rest":
        return rest("down");
      case "restUp":
        return rest("up");
      case "restWall":
        return rest("wall");
      case "fall":
        return startFall();
      case "brush":
        return change({ tool: "brush", faces: false });
      case "terrain":
        return pickTool("terrain");
      case "link":
        return canLink(parts) ? pickTool("link") : undefined;
      case "links":
        return logic.showLines(!logic.shownLines);
      case "try":
        return parts.test && !fall ? logic.start() : undefined;
      case "import":
        return easy && !(tool === "entity" && mine) ? useMine() : importFile();
      case "detail":
        return keys.length ? command({ do: "tie", keys, class: "func_detail" }) : undefined;
      case "untie":
        return keys.length ? command({ do: "untie", keys }) : undefined;
      case "hollow":
        return keys.length ? command({ do: "hollow", keys, wall: 16 }) : undefined;
      case "frame":
        return keys.length || faces.length ? view.current?.frame(keys.length ? keys : faces.map((f) => f.key)) : undefined;
      case "fit":
        return view.current?.frame(null);
      case "walk":
        return walk();
      case "inside":
        return setInside((i) => ({ ...i, [mode]: !i[mode] }));
      case "look":
        return setLit((l) => ({ ...l, [mode]: !l[mode] }));
      case "hide":
        return hidePicked();
      case "hideRest":
        return hideRest();
      case "showAll":
        return hide(hidden, false);
      case "snap":
        return change({ snap: !settings.snap });
    }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector("dialog[open]")) return;
      const on = e.target instanceof HTMLElement ? e.target : null;
      const letters = on?.closest("input:not([type=range], [type=checkbox]), textarea, select");
      const { code } = e;
      const used = (what: void | boolean) => {
        if (what === false) return;
        e.preventDefault();
      };
      if (view.current?.flying || view.current?.takes(e)) return;
      if (e.ctrlKey && !e.altKey) {
        if (code === "KeyO") return used(e.repeat ? undefined : open());
        if (code === "KeyN") return used(e.repeat ? undefined : create());
        if (code === "KeyS") return used(e.repeat || !map ? undefined : void save(e.shiftKey));
      }
      const action = find(keymap, e);
      if (action === "play") return used(e.repeat || !map ? undefined : play());
      if (letters) return;
      if (on?.matches("input[type=range]") && ["Home", "End"].includes(code)) return;
      if (logic.play) {
        if (code === "Escape" || action === "try") return used(logic.quit());
        if (code === "Space" && !on?.closest("button")) return used(logic.setPaused(!logic.paused));
        if (!action || action === "views" || !LOOKING.includes(action)) return;
      }
      if (share.photo && code === "Escape") return used(share.setPhoto(false));
      if ((fall || share.photo) && (!action || !LOOKING.includes(action))) return;
      // Enter on a button presses it.
      const button = on?.closest("button, [role=separator], input") && ["Space", "Enter", "Tab"].includes(code);
      if (!(button && settings.tool === "script") && map && !e.altKey && view.current?.key(e)) return e.preventDefault();
      if (code === "Escape" && !e.repeat) {
        if (logic.back()) return;
        if (tool === "entity" || tool === "brush" || tool === "terrain" || tool === "link") change({ tool: "select" });
        else if (selection.keys.length || selection.faces.length) setSelection(NOTHING);
        else change({ tool: "select" });
        return;
      }
      if (button) return;
      if (code === "Tab" && on && on !== document.body) return;
      if (!action || (easy && !EASY_KEYS.includes(action))) return;
      e.preventDefault();
      if (!e.repeat || ["undo", "redo", "finer", "coarser"].includes(action)) act(action);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const resize = useCallback((key: keyof PanelSizes, value: number) => setSizes((s) => ({ ...s, [key]: clampSize(key, value) })), []);
  const pickOne = useCallback(
    (key: number, add: boolean) =>
      setSelection((s) => ({ faces: [], keys: !add ? [key] : s.keys.includes(key) ? s.keys.filter((k) => k !== key) : [...s.keys, key] })),
    [],
  );
  const frame = useCallback((key: number) => view.current?.frame([key]), []);
  const usedProps = useMemo(() => [...new Set(map?.items.map((i) => i.model.toLowerCase().replace(/^models\//, "")).filter((m) => m.endsWith(".mdl")).map((m) => m.slice(0, -4)))].sort(), [map]);
  const needs = useNeeds(map, assets);
  const used = useMemo(() => map?.materials.filter((m) => !m.startsWith("tools/")) ?? [], [map]);

  const prop = settings.entity.values.find(([k]) => k === "model")?.[1] ?? "";
  const useMaterial = (material: string, apply: boolean) => {
    if (picking?.kind === "texture") return setValue(picking.name, material), setPicking(null);
    if (easy) return change({ material, tool: "paint", faces: false });
    change({ material });
    if (apply && (selection.keys.length || selection.faces.length)) command({ do: "paint", faces: selection.faces, keys: selection.keys, material });
  };
  const useProp = async (path: string) => {
    if (picking?.kind === "model") return setValue(picking.name, path), setPicking(null);
    const model = await loadModel(path, 0).catch(() => null);
    const values: [string, string][] = [["model", path], ["angles", "0 0 0"], ["skin", "0"], ...(model?.still ? ([["solid", "6"]] as [string, string][]) : [])];
    const box = model ? boxOf(model.vertices) : undefined;
    if (settings.tool === "brush") {
      if (!model || !box) return setMessage({ text: "Your game does not have that prop.", bad: true });
      const { mix } = settings.brush;
      if (mix.some((m) => m.model === path)) return;
      return changeBrush({ mix: [...mix, { model: path, share: 50, class: model.still ? "prop_static" : "prop_dynamic_override", box }] });
    }
    // Without its own weight the game removes a `prop_physics`.
    const kind = model?.still ? "prop_static" : !model || model.moves ? "prop_physics" : "prop_dynamic_override";
    if (kind === "prop_dynamic_override") values.push(["solid", "6"]);
    change({ tool: "entity", faces: false, entity: { class: kind, values, box } });
  };
  takeUp.current = useProp;
  // The views keep these, so they may never change. What they do can.
  const next = useRef((_by: number) => {});
  next.current = (by) =>
    void listAssets(true).then((all) => {
      const other = nextProp(all.names, prop, by);
      if (other) void useProp(other);
    }, () => {});
  const onNext = useCallback((by: number) => next.current(by), []);
  const useEntity = (c: EntityClass) => {
    if (!c.solid) {
      // Settings the game needs from the start.
      const values = c.keys.filter((k) => k.default && k.name !== "origin").map((k): [string, string] => [k.name, k.default]);
      return change({ tool: "entity", faces: false, entity: { class: c.name, values } });
    }
    if (selection.keys.length) return command({ do: "tie", keys: selection.keys, class: c.name });
    setMessage({ text: `${c.name} is made from brushes. Select them first, then click it again.`, bad: true });
  };

  const showLeak = building.result?.leak;
  // A hole you are looking at goes before what the last build said.
  const seenHole = showHoles ? hole : undefined;
  useEffect(() => {
    view.current?.showLeak(seenHole ? [...seenHole.way].reverse() : showHoles ? [] : (showLeak ?? []));
    view.current?.showGap(seenHole?.fill ?? null, null);
  }, [showLeak, seenHole, showHoles]);
  // Results belong to the map they are about.
  const forget = building.forget;
  useEffect(() => {
    if (shown?.fresh) forget();
  }, [shown, forget]);
  const goTo = (p: Pick<Problem, "keys" | "leak">) => {
    if (p.keys.length) setSelection({ keys: p.keys, faces: [] });
    if (p.leak) view.current?.frameLeak();
    else if (p.keys.length) view.current?.frame(p.keys);
  };
  /** A map needs a name before it can go to the Workshop. */
  const openShare = () => {
    if (share.open) return share.close();
    setShowHelper(false);
    setShowFix(false);
    closeMeters();
    setCoding(false);
    if (about?.path) return share.start();
    setQuestion({
      title: "Save your map first?",
      text: "Its file name becomes the name players see in the game's list of maps, such as gm_my_house.",
      choices: [{ label: "Cancel" }, { label: "Save", main: true, run: () => void save(false).then((ok) => ok && setShareNext(true)) }],
    });
  };
  const [shareNext, setShareNext] = useState(false);
  useEffect(() => {
    if (!shareNext || !about?.path) return;
    setShareNext(false);
    share.start();
  }, [shareNext, about?.path, share]);
  const pickTool = (tool: ToolName, own = false) => {
    if (own) return useMine();
    if (tool === "entity" && mine) {
      setMine(false);
      setSelection(NOTHING);
      return change({ tool, faces: false, entity: { class: "", values: [] } });
    }
    // Until you pick a prop there is nothing to place.
    if (tool !== "room" && !["select", "move", "rotate", "scale", "link"].includes(tool)) setSelection(NOTHING);
    logic.close();
    if (tool === "entity" && !prop) return change({ tool, faces: false, entity: { class: "", values: [] } });
    // Without land the only thing to do is to make some.
    const { part } = settings.land;
    const land = tool === "terrain" ? { land: { ...settings.land, part: !hasLand(map) ? ("new" as const) : part === "new" && settings.tool !== "terrain" ? ("shape" as const) : part, fresh: { ...settings.land.fresh, ready: settings.tool === tool ? settings.land.fresh.ready : bare } } } : {};
    change({ tool, faces: false, ...land });
  };
  const switchMode = (next: Mode) => {
    if (next === mode) return;
    setMode(next);
    bring.close();
    setMine(false);
    setShowKeys(false);
    setShowLooks(false);
    setShowSnaps(false);
    view.current?.cancel();
    // Both modes show the same map. Only a tool the other one does not have is put away.
    const known = settings.tool === "script" ? next === "advanced" || !script?.own : next === "beginner" ? !!easyTool(settings.tool) : TOOLS.some((t) => t.tool === settings.tool);
    setCoding(false);
    logic.close();
    change({ faces: false, tool: known && (settings.tool !== "link" || canLink(prefs[next])) && settings.tool !== "entity" ? settings.tool : "select" });
    if (selection.faces.length) setSelection(NOTHING);
  };
  const showMe = (step: Step) => {
    if (!map) return create();
    if (step.tool) pickTool(step.tool);
    setPulse(step.tool ?? step.id);
  };
  const addFor = (name: string) => {
    if (easy && name.startsWith("info_player")) return pickTool("player");
    if (easy && name.startsWith("light")) return pickTool("light");
    const c = classes.find((c) => c.name === name);
    if (c) useEntity(c);
  };

  useEffect(() => {
    if (building.playing) setPlayed(true);
  }, [building.playing]);

  const { tool } = settings;
  const walls = useMemo(() => map?.items.filter((i) => i.kind === "brush" && i.parent === null).length ?? 0, [map]);
  const keyFor = (id: ActionId) => (label(keymap, id) ? ` (${label(keymap, id)})` : "");
  const shelf = picking ? (picking.kind === "model" ? ("Props" as const) : ("Materials" as const)) : tool === "brush" ? ("Props" as const) : !easy ? "all" : !map ? null : tool === "link" && parts.board ? ("Logic" as const) : tool === "paint" || tool === "part" ? ("Materials" as const) : tool === "entity" && !mine ? ("Props" as const) : null;
  const [tab, setTab] = useState<Tab>("Materials");
  const low = tab === "Logic" ? ("board" as const) : ("shelf" as const);
  const nodeBoard = (head: ReactNode) => logic.wiring && (
    <NodeBoard
      head={head}
      logic={logic}
      wiring={logic.wiring}
      classes={classes}
      selection={selection}
      name={about?.path ?? ""}
      onFrame={frame}
      onAdd={(name, values) => {
        const at = view.current?.ahead();
        const item = { label: name } as Item;
        if (at) command({ do: "addEntity", class: name, origin: [Math.round(at.x), Math.round(at.y), Math.round(at.z) + 32], values: [["targetname", logic.wiring!.freeName(item)], ...values] });
      }}
    />
  );
  const viewButtons = (
    <div className="group" role="group" aria-label="View layout">
      <button aria-pressed={layout === "one"} onClick={() => setLayout("one")} title={`One 3D view${keyFor("views")}`}>
        <Icon name="one" /> 3D
      </button>
      <button aria-pressed={layout === "four"} onClick={() => setLayout("four")} title={`3D and three flat views${keyFor("views")}`}>
        <Icon name="four" /> Four views
      </button>
    </div>
  );
  const walkButton = (
    <button aria-pressed={!!walking} aria-label="Walk" disabled={!map || share.photo} onClick={walk} title={`${walking ? "Fly again" : "Walk through the map on foot"}${keyFor("walk")}`}>
      <Icon name="walk" /> {easy && "Walk"}
    </button>
  );
  const insideButton = (
    <button
      aria-pressed={inside[mode] && walls <= MOST_WALLS}
      disabled={!map || walls > MOST_WALLS}
      onClick={() => setInside({ ...inside, [mode]: !inside[mode] })}
      title={walls > MOST_WALLS ? "This map is too big for it" : `Look past outer walls and ceilings into the rooms${keyFor("inside")}`}
    >
      See inside
    </button>
  );
  const lookButtons = (
    <LookButtons
      look={look}
      {...light}
      hint={keyFor("look")}
      disabled={!map}
      open={showLooks}
      onLit={(on) => setLit({ ...lit, [mode]: on })}
      onOpen={easy ? undefined : () => (setShowKeys(false), setShowLooks(!showLooks))}
    />
  );
  const fitButton = (
    <button disabled={!map} onClick={() => view.current?.frame(null)} title={`See the whole map${keyFor("fit")}`}>
      <Icon name="fit" /> Fit map
    </button>
  );
  const lookAt = (p: { keys: number[]; leak: boolean }) => {
    share.setPhoto(false);
    goTo(p);
  };
  const sharePanel = share.open && share.look === "all" && map && (easy ? <ShareGuide share={share} onGoTo={lookAt} shine={shareWords(reflecting.state)} /> : <SharePanel share={share} onGoTo={lookAt} shine={shareWords(reflecting.state)} />);
  const code = coding && script && !easy;
  const scriptTip = script?.tool ? (pinned && script.tool.place !== "selection" ? "Change the settings, then put it in the map" : script.tool.tip) : "";
  const wide = code ? sizes.code : sizes.right;
  const landPanel = map && tool === "terrain" && (
    <LandPanel
      map={map}
      land={settings.land}
      group={group}
      line={linePoints}
      version={assets}
      onChange={changeLand}
      onCommand={command}
      onMake={() => view.current?.place()}
      onDrop={() => view.current?.dropLand()}
    />
  );
  const scriptPanel = script && (
    <ScriptPanel
      script={script}
      values={settings.script?.values ?? {}}
      picking={picking?.name ?? ""}
      ready={pinned && typeof report !== "string"}
      report={report}
      short={!!code}
      onChange={setValue}
      onPick={setPicking}
      onPlace={() => view.current?.place()}
      onCode={easy ? undefined : () => setCoding(true)}
      onShare={() => setGiving(script)}
      onDrop={() => dropOther(script)}
    />
  );
  /** What is selected, when that is one of your models. */
  const pickedCard = useMemo(() => {
    if (!own.cards.length || !selection.keys.length) return null;
    const keys = new Set(selection.keys);
    // Its blocks and ladders may be selected along with it.
    const found = new Set(map?.items.filter((i) => i.model && keys.has(i.key)).map((i) => cardOf(own, i.model)));
    return found.size === 1 ? [...found][0] : null;
  }, [own, map, selection.keys]);
  const fromFile = pickedCard && tool !== "entity" && (
    <FromFilePanel
      key={pickedCard.name}
      card={pickedCard}
      used={ownUsed.get(pickedCard.name) ?? 1}
      before={olds[pickedCard.name] ?? null}
      onOpen={() => void run(needsBlender(pickedCard.file) ? "Opening Blender" : "", () => openInBlender(pickedCard.name))}
      onFollow={(on) => void run("", async () => void (await followFile(pickedCard.name, on), await readOwn()))}
      onBack={() => goBackTo(pickedCard.name)}
      onSettings={() => importFile(pickedCard.file)}
    />
  );
  const linksPanel = map && (tool === "link" || logic.link) && (parts.say ? <SayPanel logic={logic} onTry={parts.test ? logic.start : undefined} onPickTool={() => tool !== "link" && change({ tool: "link", faces: false })} /> : <LinksPanel logic={logic} onTry={parts.test ? logic.start : undefined} />);
  // These would cover what happens.
  const trying = !!logic.play;
  useEffect(() => {
    if (!trying && tool !== "link") return;
    setShowHelper(false);
    setShowFix(false);
    setShowRoom(false);
    setShowHoles(false);
  }, [trying, tool]);
  const tryPanel = logic.play && <TryPanel logic={logic} play={logic.play} onPlay={game?.gmod && !building.step ? play : undefined} />;
  const toLinks = canLink(parts) ? () => pickTool("link") : undefined;
  const bringUsed = ownUsed.get(own.cards.find((c) => c.file === bring.file)?.name ?? "") ?? 0;
  return (
    <div className={`app ${mode}`} style={{ gridTemplateColumns: easy ? "172px minmax(0, 1fr) 300px" : `minmax(0, 1fr) 4px ${wide}px` }}>
      <header className="top">
        <Icon name="box" size={18} />
        <strong className="wide">Brushwork Editor</strong>
        <div className="group">
          <button onClick={create} title="New map (Ctrl+N)">
            <Icon name="file" size={14} /> <span className="word">New</span>
          </button>
          <button onClick={() => setOpening({})} title="Open a map from a Workshop link or a file. Ctrl+O goes straight to your files">
            <Icon name="open" size={14} /> <span className="word">Open</span>
          </button>
          <button onClick={() => void save(false)} disabled={!map} title="Save (Ctrl+S)">
            <Icon name="save" size={14} /> <span className="word">Save</span>
          </button>
          <button className="wide" onClick={() => void save(true)} disabled={!map} title="Save under a new name (Ctrl+Shift+S)">
            Save as
          </button>
        </div>
        <div className="group">
          <button onClick={() => undo(false)} disabled={!about?.undo} aria-label="Undo" title={about?.undo ? `Undo: ${about.undo}${keyFor("undo")}` : "Nothing to undo"}>
            <Icon name="undo" size={14} />
          </button>
          <button onClick={() => undo(true)} disabled={!about?.redo} aria-label="Redo" title={about?.redo ? `Redo: ${about.redo}${keyFor("redo")}` : "Nothing to redo"}>
            <Icon name="redo" size={14} />
          </button>
        </div>
        <span className="muted name" title={about?.path ?? ""}>
          {busy ? `${busy}…` : !map ? "No map open" : about?.path ? fileName(about.path) : "New map"}
        </span>
        {about?.changed && <span className="dirty">Not saved</span>}
        <span className="space" />
        <button className="help-button" aria-pressed={showHelp} title={newer ? "Help. There is a new version" : "Help"} onClick={() => (setShowKeys(false), setShowLooks(false), setShowSettings(false), setShowHelp(!showHelp))}>
          Help {newer && <i className="live" />}
        </button>
        <button aria-pressed={showHelper} onClick={() => (share.close(), closeMeters(), setShowHelper(!showHelper))} title="Let an AI build in this map while you watch">
          {helper.on ? <i className={`live ${helper.stopped ? "stopped" : ""}`} /> : <Icon name="ai" size={14} />}
          {!helper.on ? "AI" : helper.stopped ? "AI is stopped" : atWork ? "AI is building" : "AI is on"}
        </button>
        {!easy && (
          <button aria-pressed={showKeys} onClick={() => (setShowLooks(false), setShowSettings(false), setShowKeys(!showKeys))} title="Choose Blender keys, Hammer keys or your own">
            <Icon name="keys" size={14} /> <span className="word">Keys</span>
          </button>
        )}
        <button className="settings" aria-pressed={showSettings} aria-label="Preferences" title="Preferences" onClick={() => (setShowKeys(false), setShowLooks(false), setShowSettings(!showSettings))}>
          <Icon name="cog" />
        </button>
        <div className="group" role="group" aria-label="Mode">
          <button aria-pressed={easy} onClick={() => switchMode("beginner")} title="Named tools, a guide, and the settings people change most">
            Beginner
          </button>
          <button aria-pressed={!easy} onClick={() => switchMode("advanced")} title="Every tool and every setting">
            Advanced
          </button>
        </div>
        <button aria-pressed={share.open} disabled={!map || !game?.gmod || !!building.step} onClick={openShare} title="Put your map on the Steam Workshop">
          <Icon name="share" size={14} /> <span className="word">Share</span>
        </button>
        <div className="group">
          {parts.test && (logic.play || !!logic.wiring?.links.length) && (
            <button aria-pressed={!!logic.play} disabled={!!fall || share.photo} onClick={() => (logic.play ? logic.quit() : logic.start())} title={`See what sets off what, without the game${keyFor("try")}`}>
              Try it
            </button>
          )}
          <button className={`primary ${pulse === "play" ? "pulse" : ""}`} disabled={!map || !game?.gmod || !!building.step || !!reflecting.doing || !!share.doing} onClick={play} title={`Build the map and open it in Garry's Mod${keyFor("play")}`}>
            <Icon name="play" size={12} /> <span>
              Play<span className="wide"> in GMod</span>
            </span>
          </button>
          {!easy && (
            <select value={quality} aria-label="Build quality" title="Quick is for trying things out, and makes props look flat and darker. Best takes much longer and looks better." onChange={(e) => setQuality(e.target.value as Quality)}>
              <option value="quick">Quick</option>
              <option value="best">Best light</option>
            </select>
          )}
          {!easy && (
            <button aria-pressed={showReflect} disabled={!map} aria-label="Reflections" title="Reflections: what shiny floors, glass and water show" onClick={() => (showReflect ? setShowReflect(false) : openReflect())}>
              <Icon name="mirror" size={14} />
            </button>
          )}
        </div>
      </header>

      {easy && <Rail tool={tool} disabled={!map} links={canLink(parts)} pulse={pulse} mine={mine} onPick={pickTool} scripts={scripts.filter((s) => !s.own && s.tool)} script={settings.script?.id ?? ""} onScript={useScript} />}
      <main className="left">
        <section className="panel view" aria-label="Map view">
          {/* A mouse click must not leave focus on a button, or Space would press it again. */}
          {!easy && (
            <div className="bar options" onMouseDown={(e) => (e.target as HTMLElement).closest("select, input") || e.preventDefault()}>
              {viewButtons}
              {walkButton}
              <div className="group" role="group" aria-label="What clicks select">
                <button aria-pressed={!settings.faces} disabled={!map} onClick={() => change({ faces: false })} title={`Select whole things${keyFor("faces")}`}>
                  Objects
                </button>
                <button aria-pressed={settings.faces} disabled={!map} onClick={() => change({ faces: true, tool: "select" })} title={`Select single faces${keyFor("faces")}`}>
                  Faces
                </button>
              </div>
              <div className="group snaps" role="group" aria-label="Snapping">
                <button aria-pressed={settings.snap} disabled={!map} onClick={() => change({ snap: !settings.snap })} title={`Things click into place while you move them${keyFor("snap")}`}>
                  <Icon name="magnet" /> Snap
                </button>
                <button aria-pressed={showSnaps} disabled={!map} aria-label="What to snap to" title="Grid, corners, edges and more" onClick={() => setShowSnaps(!showSnaps)}>
                  <Icon name="down" size={11} />
                </button>
              </div>
              <select value={settings.grid} disabled={!map} aria-label="Grid size" title={`Grid size${keyFor("finer")}${keyFor("coarser")}`} onChange={(e) => change({ grid: Number(e.target.value) })}>
                {GRIDS.map((g) => (
                  <option key={g} value={g}>
                    Grid {g < 1 ? `1/${1 / g}` : g}
                  </option>
                ))}
              </select>
              <div className="group drops" role="group" aria-label="Put down">
                <button disabled={!selection.keys.length || !!fall} onClick={() => rest("down")} title={`Straight down onto what is below${keyFor("rest")}`}>
                  <Icon name="drop" /> Drop
                </button>
                <button aria-pressed={showRest} disabled={!selection.keys.length || !!fall} aria-label="Other ways to put it down" title="Ceiling, wall, or fall like in the game" onClick={() => setShowRest(!showRest)}>
                  <Icon name="down" size={11} />
                </button>
              </div>
              {map && ["move", "rotate", "scale"].includes(tool) && (
                <button aria-pressed={settings.textureLock} onClick={() => change({ textureLock: !settings.textureLock })} title="Textures move and stretch along with the brush">
                  Texture lock
                </button>
              )}
              {map && tool === "entity" && prop && (
                <select value={settings.entity.class} aria-label="Kind of prop" onChange={(e) => change({ entity: { ...settings.entity, class: e.target.value } })}>
                  {["prop_static", "prop_physics", "prop_dynamic_override"].map((c) => (
                    <option key={c}>{c}</option>
                  ))}
                </select>
              )}
              {map && <span className="tip" title={TIPS[tool]}>{tool === "entity" ? `${fileName(prop) || settings.entity.class}: ${TIPS.entity}` : tool === "terrain" ? LAND_TIPS[settings.land.part] : TIPS[tool]}</span>}
              <span className="space" />
              <button aria-pressed={floor} onClick={() => setFloor(!floor)} title="Show the ground grid">
                Ground
              </button>
              <button aria-pressed={toolSurfaces} disabled={!map} onClick={() => setToolSurfaces(!toolSurfaces)} title="Show clips, triggers, sky and other surfaces players never see">
                Tool surfaces
              </button>
              {lookButtons}
              {insideButton}
              <button disabled={!map} aria-label="Fit map" onClick={() => view.current?.frame(null)} title={`See the whole map${keyFor("fit")}`}>
                <Icon name="fit" />
              </button>
            </div>
          )}
          <div className={`stage ${layout}`}>
            <ViewportPanel
              layout={share.photo ? "one" : layout}
              shown={shown}
              selection={selection}
              settings={settings}
              toolSurfaces={toolSurfaces}
              floor={floor && !(tool === "terrain" && settings.land.part === "new")}
              inside={inside[mode]}
              look={share.photo && !look.lit ? { ...look, lit: true } : look}
              photo={share.photo}
              peek={showLooks}
              view={view}
              onPointer={setPointer}
              onSelect={logic.onSelect}
              onCommand={command}
              onLink={onLink}
              onWire={logic.onWire}
              onUse={logic.onUse}
              onWalk={setWalking}
              onLight={onLight}
              onLoad={setMissing}
              onPin={onPin}
              onPlacing={setPlacing}
              onFitting={setFitting}
              onReport={setReport}
              onNext={onNext}
              onBrush={changeBrush}
              onLand={scrollLand}
              onLandKey={setLandKey}
              onLine={setLinePoints}
            />
            {share.photo && <PhotoFrame share={share} />}
            {map && !share.photo && tool === "script" && scriptTip && <p className="say">{scriptTip}</p>}
            {easy && map && !share.photo && !logic.play && tool !== "script" && <p className="say">{logic.aiming ? "Click what should happen" : tool === "entity" && prop ? `Click where the ${fileName(prop).replace(/\.mdl$/, "").replaceAll("_", " ")} should go` : tool === "terrain" ? LAND_TIPS[settings.land.part] : tool === "entity" && mine ? "Drop your model here, or choose it on the right" : (easyTool(tool)?.tip ?? TIPS[tool])}</p>}
            {easy && !share.photo && (
              <div className="corner" onMouseDown={(e) => e.preventDefault()}>
                {viewButtons}
                {lookButtons}
                {insideButton}
                {walkButton}
                {fitButton}
                {!guide && <button onClick={() => showGuide(true)}><Icon name="help" /> Guide</button>}
              </div>
            )}
            {showLooks && !easy && map && (
              <LookMenu
                look={look}
                lamps={light.lamps}
                pictures={pictures}
                onChange={({ lit: on, ...rest }) => {
                  if (on !== undefined) setLit({ ...lit, [mode]: on });
                  setLookSettings({ ...lookSettings, ...rest });
                }}
                onClose={closeLooks}
              />
            )}
            {showSnaps && !easy && map && (
              <SnapMenu
                snap={snapTo}
                pointKey={keyFor("place")}
                onChange={(some) => setSnapTo({ ...snapTo, ...some })}
                onPoint={selection.keys.length ? () => (setShowSnaps(false), view.current?.act("place")) : undefined}
                onClose={closeSnaps}
              />
            )}
            {showRest && !easy && map && !fall && (
              <RestMenu
                lean={lean}
                keys={{ down: label(keymap, "rest"), up: label(keymap, "restUp"), wall: label(keymap, "restWall"), fall: label(keymap, "fall") }}
                onLean={setLean}
                onRest={rest}
                onFall={startFall}
                onClose={closeRest}
              />
            )}
            {fall && (
              <DropCard
                fall={fall}
                onShow={(moment) => view.current?.showFall(fall, moment)}
                onBack={putBack}
                onAgain={() => letFall(fall.asked, falling, fall.seed + 1)}
                onKeep={(moment) => (setFall(null), command({ do: "each", list: stepsAt(fall, moment, falling.pushed) }))}
              />
            )}
            {fitting && <FittingCard fitting={fitting} />}
            {placing && <PlaceCard placing={placing} onAim={(to) => view.current?.aimPlace(to)} onPlace={() => view.current?.endPlace()} onStop={() => view.current?.cancel()} />}
            {seenHole && !short && seenHole.way.length > 1 && (
              <FollowBar
                hole={seenHole}
                onAt={(p) => {
                  view.current?.showGap(seenHole.fill, p);
                  view.current?.lookAt([p[0] - 90, p[1] - 90, p[2] - 90], [p[0] + 90, p[1] + 90, p[2] + 90]);
                }}
              />
            )}
            {logic.play && <TryBar logic={logic} play={logic.play} walking={!!walking} />}
            {showSettings && (
              <Preferences
                prefs={prefs}
                guide={wantsGuide}
                as={roomAs}
                onPrefs={setPrefs}
                onGuide={showGuide}
                onAs={(as) => (localStorage.setItem("room as", as), setRoomAs(as))}
                onKeys={() => (setShowSettings(false), setShowKeys(true))}
                onClose={closeSettings}
              />
            )}
            {showHelp && (
              <HelpMenu
                version={version}
                newer={newer}
                onReport={() => setReporting(true)}
                onGuide={() => (switchMode("beginner"), showGuide(true), map || void load(newMap, true).then(() => change({ tool: "room" })))}
                onKeys={() => setShowKeys(true)}
                onOpen={(what, given) => void invoke(what, given).catch((e) => setMessage({ text: String(e), bad: true }))}
                onClose={closeHelp}
              />
            )}
            {showKeys && <KeysPanel settings={keySettings} onChange={setKeySettings} onClose={() => setShowKeys(false)} />}
            {!easy && !share.photo && (
              <div className="tools" role="toolbar" aria-label="Tools" aria-orientation="vertical" onMouseDown={(e) => e.preventDefault()}>
                {TOOLS.filter((t) => t.tool !== "link" || canLink(parts)).map((t) => (
                  <button
                    key={t.name}
                    disabled={!t.tool || !map}
                    aria-pressed={!!map && t.tool === tool}
                    className={t.gap ? "gap" : ""}
                    aria-label={t.name}
                    title={t.tool ? `${t.name}${t.key ? keyFor(t.key) : ""}` : `${t.name}: not built yet`}
                    onClick={() => (t.tool === "terrain" || t.tool === "link" ? pickTool(t.tool) : change({ tool: t.tool!, faces: t.tool === "select" && settings.faces }))}
                  >
                    <Icon name={t.icon} />
                  </button>
                ))}
                <button disabled={!map} aria-label="Bring in your own model" title={`Bring in your own model, from Blender or a file${keyFor("import")}`} onClick={() => importFile()}>
                  <Icon name="model" />
                </button>
              </div>
            )}
            <div className="notes">
              {message && (
                <p className={message.bad ? "note bad" : "note"} role={message.bad ? "alert" : "status"}>
                  {message.text}
                  {message.undo && <button onClick={() => (setMessage(null), message.undo!())}>Undo</button>}
                  <button aria-label="Close message" onClick={() => setMessage(null)}>
                    <Icon name="close" size={11} />
                  </button>
                </p>
              )}
              {prefs.tell && prefs.look && hole && holes.opened && !showHoles && (
                <OpenedNote hole={hole} onFix={() => fixHole(hole)} onShow={() => (openHoles(), goToHole(hole))} onUndo={undoOpens ? () => (holes.forget(), undo(false)) : null} onClose={holes.forget} />
              )}
              {game && !game.gmod && (
                <p className="note bad" role="alert">
                  Garry's Mod was not found, so textures and props are missing.
                  <button onClick={() => void run("Looking", async () => void (await invoke("choose_gmod")))}>Choose its folder</button>
                </p>
              )}
              {lost && offer && lostKey !== fixLater && !showFix && <FixNote count={lost.length} offer={offer} onFix={fix} onClose={() => setFixLater(lostKey ?? "")} />}
              {map && !showFit && (fits.doing || fits.fit !== fitLater) && <FitNote fitting={fits} onFix={openFit} onLater={() => setFitLater(fits.fit)} />}
              {left.map((w) => (
                <p className="note" key={w.folder} role="status">
                  Unsaved work from {new Date(w.time).toLocaleString()}: {w.path ? fileName(w.path) : "a new map"}
                  <button
                    className="primary"
                    onClick={() =>
                      leave(() => {
                        void load(() => restoreWork(w.folder), true).then((ok) => ok && setLeft((l) => l.filter((x) => x !== w)));
                      })
                    }
                  >
                    Bring it back
                  </button>
                  <button
                    onClick={() =>
                      setQuestion({
                        title: "Throw this work away?",
                        text: "The copy is deleted for good.",
                        choices: [
                          { label: "Keep it" },
                          {
                            label: "Throw away",
                            main: true,
                            run: () =>
                              void run("", async () => {
                                await invoke("forget_work", { folder: w.folder });
                                setLeft((l) => l.filter((x) => x !== w));
                              }),
                          },
                        ],
                      })
                    }
                  >
                    Throw away
                  </button>
                </p>
              ))}
            </div>
            {map && hidden.length > 0 && !share.photo && !logic.play && !fall && <HiddenChip count={hidden.length} onShow={() => hide(hidden, false)} />}
            <div className="stack">
              {!showHelper && <HelperCard {...helperParts} busy={atWork} onOpen={() => (closeMeters(), setShowHelper(true))} />}
              {reflecting.doing || reflecting.done || reflecting.error ? (
                <ReflectCard reflecting={reflecting} name={building.result?.name ?? ""} onPlay={() => (reflecting.forget(), building.result?.name ? void building.play(building.result.name) : play())} />
              ) : (
                <BuildCard
                  build={building}
                  onGoTo={goTo}
                  onAdd={addFor}
                  onPlayAnyway={() => void building.start(easy ? "quick" : quality, true)}
                  onFit={openFit}
                  showLog={!easy}
                  offer={<ReflectOffer state={reflecting.state} onMake={() => void reflecting.make({ for: "both", close: true, fill: true })} />}
                />
              )}
            </div>
            {!map && !busy && (
              <div className="welcome">
                <button onClick={create}>
                  <Icon name="file" /> Start a new map
                </button>
                <button onClick={() => setOpening({})}>
                  <Icon name="open" /> Open a map
                </button>
                <p>or drop a map or a model here</p>
              </div>
            )}
          </div>
        </section>
        {shelf && (
          <>
            <Splitter name="asset shelf" axis="y" value={sizes[low]} dir={-1} reset={DEFAULT_SIZES[low]} onChange={(v) => resize(low, v)} />
            <section className="panel" style={{ height: sizes[low], flex: "0 1 auto" }} aria-label="Assets">
              <Shelf
                version={assets}
                only={shelf === "all" ? undefined : shelf}
                scripts={scripts}
                script={script?.id ?? ""}
                onScript={(s) => map && useScript(s)}
                onNewScript={() => map && openNew(newScript)}
                onBringScript={() => void askScript().then((file) => file && scriptGiven.current({ file }))}
                onScriptFolder={() => void run("", () => invoke("open_scripts"))}
                picking={picking?.name ?? ""}
                onStopPicking={() => setPicking(null)}
                classes={classes}
                logic={parts.board && map ? nodeBoard : undefined}
                onTab={setTab}
                linking={tool === "link" && parts.board}
                used={used}
                usedProps={usedProps}
                easy={easy}
                idle={game?.idle ?? []}
                material={settings.material}
                entity={tool === "entity" ? settings.entity.class : ""}
                prop={tool === "entity" ? prop : ""}
                onMaterial={useMaterial}
                onProp={(p) => void useProp(p)}
                onEntity={useEntity}
              />
            </section>
          </>
        )}
      </main>

      {easy ? (
        <aside className="right">
          {helperPanel}
          {sharePanel}
          {!helperPanel && !sharePanel && (tryPanel || linksPanel)}
          {!helperPanel && !tryPanel && !linksPanel && !sharePanel && !landPanel && !(tool === "entity" && mine) && !fromFile && guide && <Guide steps={steps(map, about?.done ?? [], begun, played)} onShow={showMe} onHide={() => showGuide(false)} />}
          {map && !helperPanel && !sharePanel && (scriptPanel || landPanel)}
          {map && !helperPanel && !sharePanel && !fall && tool === "entity" && mine && (
            <MyModelPanel
              bring={bring}
              own={own}
              used={bringUsed}
              onAsk={() => importFile()}
              onPick={(c) => {
                bring.open(c.file);
                void useProp(pathOf(own.home, c.name));
              }}
            />
          )}
          {map && !helperPanel && !sharePanel && !fall && fromFile}
          {map && !helperPanel && !sharePanel && !scriptPanel && !fall && tool === "entity" && !mine && settings.entity.box && (
            <PlacingPanel prop={prop} placing={settings.placing} onChange={(some) => change({ placing: { ...settings.placing, ...some } })} />
          )}
          {map && !helperPanel && !sharePanel && !tryPanel && !linksPanel && !scriptPanel && !landPanel && !(tool === "entity" && (mine || settings.entity.box)) && <EasyPanel map={map} selection={selection} classes={classes} material={settings.material} onCommand={edit} onTexture={() => pickTool("paint")} tool={tool} fitted={fitted} onPart={usePart} onFall={startFall} onWork={toLinks} onHide={hidePicked} onHideRest={hideRest} />}
        </aside>
      ) : (
        <>
          <Splitter name="side panels" axis="x" value={wide} dir={-1} reset={DEFAULT_SIZES[code ? "code" : "right"]} onChange={(v) => resize(code ? "code" : "right", v)} />

          {helperPanel ? (
            <aside className="right">{helperPanel}</aside>
          ) : sharePanel ? (
            <aside className="right">{sharePanel}</aside>
          ) : tryPanel ? (
            <aside className="right">{tryPanel}</aside>
          ) : code ? (
            <aside className="right">
              <CodePanel
                key={script.id}
                script={script}
                error={typeof report === "string" ? report : ""}
                onSaved={() => void reload()}
                onCopy={() => copyScript(script)}
                onRun={() => view.current?.place()}
                onClose={() => setCoding(false)}
              />
              {scriptPanel}
            </aside>
          ) : (
            <aside className="right">
              <section className="panel" style={{ height: sizes[listSize], flex: "0 1 auto" }} aria-label="Lists of everything">
                <div className="panel-tabs" role="tablist" aria-label="Lists">
                  <button role="tab" aria-selected={listTab === "outliner"} onClick={() => setListTab("outliner")}>
                    <Icon name="list" /> Outliner
                  </button>
                  <button role="tab" aria-selected={listTab === "visgroups"} title="Groups of things to show and hide together" onClick={() => setListTab("visgroups")}>
                    <Icon name="eye" /> Visgroups
                  </button>
                </div>
                {map && about && listTab === "visgroups" ? <Visgroups map={map} groups={about.groups} leaveOut={about.leaveOut} selected={selection.keys} view={view} onSelect={pickMany} onFrame={frame} onHide={hide} onCommand={command} /> : map ? <Outliner map={map} selected={selection.keys} onSelect={pickOne} onFrame={frame} /> : <p className="empty">Everything in the map will be listed here.</p>}
              </section>
              <Splitter name="lists" axis="y" value={sizes[listSize]} dir={1} reset={DEFAULT_SIZES[listSize]} onChange={(v) => resize(listSize, v)} />
              {fall ? (
                <DropPanel fall={fall} how={falling} onChange={(some) => setFalling({ ...falling, ...some })} />
              ) : landPanel ? (
                landPanel
              ) : map && tool === "brush" ? (
                <BrushPanel brush={settings.brush} mixes={mixes} onChange={changeBrush} onMixes={setMixes} onAdd={() => document.querySelector<HTMLElement>(".shelf-search")?.focus()} />
              ) : map && tool === "entity" && settings.entity.box ? (
                <PlacingPanel prop={prop} placing={settings.placing} onChange={(some) => change({ placing: { ...settings.placing, ...some } })} />
              ) : linksPanel ? (
                linksPanel
              ) : scriptPanel ?? (
                <>
                {fromFile}
                <section className="panel grow" aria-label="Properties">
                  <div className="bar title">
                    <Icon name="box" /> Properties
                  </div>
                  {map ? (
                    <Properties map={map} selection={selection} classes={classes} material={settings.material} textureLock={settings.textureLock} onCommand={edit} onPart={usePart} onLinks={toLinks} />
                  ) : (
                    <p className="empty">Nothing selected.</p>
                  )}
                </section>
                </>
              )}
            </aside>
          )}
        </>
      )}

      {share.open && share.look === "update" && <UpdateWindow share={share} onGoTo={lookAt} />}
      <footer className="status">
        {walking ? (
          <>
            <span><b>{walking === "game" ? "WASD" : "Hold right mouse + WASD"}</b> Walk</span>
            <span><b>Space</b> Jump</span>
            <span><b>Ctrl</b> Duck</span>
            <span><b>Shift</b> Run</span>
            {logic.play && <span><b>E</b> Use</span>}
            {walking === "game" ? <span><b>Esc</b> Stop walking</span> : <span><b>{label(keymap, "walk")}</b> Stop walking</span>}
          </>
        ) : (
          <>
            <span><b>Hold right mouse + WASD</b> Fly</span>
            <span><b>Middle mouse</b> Turn</span>
          </>
        )}
        {walking && !fall && (logic.play || tool === "select") ? null : fall ? (
          <>
            <span><b>Drag the slider</b> Stop halfway</span>
            <span><b>Enter</b> Keep</span>
            <span><b>Esc</b> Put back</span>
          </>
        ) : logic.play ? (
          <>
            <span><b>Click</b> Press it or walk in</span>
            <span><b>Space</b> Pause</span>
            <span><b>Esc</b> Stop</span>
          </>
        ) : tool === "link" && map ? (
          <>
            <span><b>Click</b> Pick a thing or a line</span>
            <span><b>Drag</b> From one thing to another</span>
            {logic.link && <span><b>{label(keymap, "delete")}</b> Remove the link</span>}
            <span><b>Esc</b> Stop</span>
          </>
        ) : tool === "terrain" && map ? (
          settings.land.part === "new" ? (
            <>
              <span><b>Drag</b> Put the land somewhere else</span>
              <span><b>Enter</b> Make it</span>
              <span><b>Esc</b> Stop</span>
            </>
          ) : settings.land.part === "path" ? (
            <>
              <span><b>Click</b> Next point</span>
              <span><b>Drag a point</b> Move it</span>
              <span><b>Shift+Drag</b> Lift it</span>
              <span><b>Enter</b> Done</span>
              <span><b>Esc</b> {linePoints ? "Start over" : "Stop"}</span>
            </>
          ) : (
            <>
              <span><b>Drag</b> {settings.land.part === "paint" ? "Paint" : "Shape"}</span>
              <span><b>Hold Shift</b> {settings.land.part === "paint" ? "The other texture" : "The opposite"}</span>
              {settings.land.part === "shape" && <span><b>Hold Ctrl</b> Smooth</span>}
              <span><b>Scroll</b> Brush size</span>
              <span><b>Esc</b> Stop</span>
            </>
          )
        ) : tool === "brush" && map ? (
          <>
            <span><b>Drag</b> Paint props</span>
            <span><b>Hold Shift</b> Rub them out</span>
            <span><b>Scroll</b> Brush size</span>
            <span><b>Esc</b> Stop</span>
          </>
        ) : tool === "entity" && settings.entity.box && map ? (
          <>
            <span><b>Click</b> Place it</span>
            <span><b>Scroll</b> Turn it</span>
            <span><b>Shift+Scroll</b> Next prop like this</span>
            <span><b>Ctrl+Scroll</b> Zoom</span>
            <span><b>Esc</b> Stop</span>
          </>
        ) : tool === "script" && map ? (
          <>
            <span><b>Enter</b> Put it in the map</span>
            <span><b>Esc</b> {pinned && settings.script?.place !== "selection" ? "Pick another spot" : "Stop"}</span>
            <span><b>{label(keymap, "undo")}</b> Undo all of it</span>
          </>
        ) : easy ? (
          <>
            <span><b>Wheel</b> Zoom</span>
            <span><b>{label(keymap, "undo")}</b> Undo</span>
            <span><b>{label(keymap, "play")}</b> Play</span>
          </>
        ) : (
          <>
            <span><b>{[label(keymap, "move"), label(keymap, "rotate"), label(keymap, "scale")].join(" ")}</b> Move, turn, resize</span>
            <span><b>X Y Z</b> Lock to an axis</span>
            <span><b>{label(keymap, "frame")}</b> Go to selected</span>
          </>
        )}
        <span className="space" />
        <span className="pointer">{pointer}</span>
        {map && <Needs needs={needs} onShow={(keys) => (setSelection({ keys, faces: [] }), view.current?.frame(keys))} />}
        {map && <Loading game={game} loaded={missing} onFix={fix} />}
        {map && tellHoles && (!easy || !prefs.look || showHoles || allHoles.length > 0) && <HoleChip leaks={holes.leaks} on={prefs.look || showHoles} open={showHoles} onOpen={() => (showHoles ? setShowHoles(false) : openHoles())} />}
        {full && <RoomChip count={full} as={roomAs} open={showRoom || showFit} onOpen={full.what === "corners" && fits.fit?.fits === false ? () => (showFit ? setShowFit(false) : openFit()) : openRoom} />}
        {map && <Counts map={map} open={showRoom} onOpen={short ? undefined : openRoom} />}
        <span>{version && `Version ${version}`}</span>
      </footer>
      {!easy && bring.file && <ImportWindow bring={bring} used={bringUsed} onAsk={() => importFile()} />}
      {opening && <OpenWindow key={opening.file ?? "link"} opening={opening} onFile={() => open()} onOpened={opened} onClose={() => setOpening(null)} />}
      {map && thingMenu && (
        <ThingMenu
          at={thingMenu}
          hidden={hidden.length}
          keys={{ move: label(keymap, "move"), copy: label(keymap, "copy"), hide: label(keymap, "hide"), rest: label(keymap, "hideRest"), all: label(keymap, "showAll"), delete: label(keymap, "delete") }}
          onDo={act}
          onClose={closeThingMenu}
        />
      )}
      {map && logic.asking && <LinkMenu logic={logic} />}
      {reporting && (
        <ReportWindow
          facts={{ version, mode: easy ? "Beginner" : "Advanced", map: about?.path ?? null, size: map ? mapSize(map) : "", gmod: game && !!game.gmod }}
          onClose={() => setReporting(false)}
        />
      )}
      {given && <AddScript seen={given} onAdd={() => addGiven(given)} onClose={() => setGiven(null)} />}
      {giving && <ShareScript script={giving} onSaid={(text) => setMessage({ text, bad: false })} onClose={() => setGiving(null)} />}
      {question && <Ask question={question} onClose={() => setQuestion(null)} />}
    </div>
  );
}

/** The box around a model. Each point has eight numbers, and the first three are its place. */
function boxOf(vertices: Float32Array): Box | undefined {
  const [low, high] = [[Infinity, Infinity, Infinity], [-Infinity, -Infinity, -Infinity]] as [Box["low"], Box["high"]];
  for (let i = 0; i < vertices.length; i += 8)
    for (let n = 0; n < 3; n++) {
      low[n] = Math.min(low[n], vertices[i + n]);
      high[n] = Math.max(high[n], vertices[i + n]);
    }
  return low[0] <= high[0] ? { low, high } : undefined;
}

/** A bar you drag to resize a panel. Arrow keys work too, and a double click resets it. */
function Splitter(p: { name: string; axis: "x" | "y"; value: number; dir: 1 | -1; reset: number; onChange: (v: number) => void }) {
  const at = (e: PointerEvent) => (p.axis === "x" ? e.clientX : e.clientY);
  const start = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const bar = e.currentTarget;
    const from = at(e);
    const value = p.value;
    bar.setPointerCapture(e.pointerId);
    bar.onpointermove = (m) => p.onChange(value + ((p.axis === "x" ? m.clientX : m.clientY) - from) * p.dir);
    bar.onlostpointercapture = () => (bar.onpointermove = null);
  };
  return (
    <div
      className={`splitter ${p.axis}`}
      role="separator"
      tabIndex={0}
      aria-label={`Resize ${p.name}`}
      aria-orientation={p.axis === "x" ? "vertical" : "horizontal"}
      aria-valuenow={p.value}
      onPointerDown={start}
      onDoubleClick={() => p.onChange(p.reset)}
      onKeyDown={(e) => {
        const step = { ArrowLeft: -16, ArrowUp: -16, ArrowRight: 16, ArrowDown: 16 }[e.key];
        if (!step) return;
        e.preventDefault();
        p.onChange(p.value + step * p.dir);
      }}
    />
  );
}

/** What is still loading, or what the game does not have. */
function Loading({ game, loaded, onFix }: { game: GameStatus | null; loaded: ReturnType<World["missing"]> | null; onFix: () => void }) {
  if (!loaded || !game?.gmod) return null;
  if (loaded.waiting) return <span>Loading textures: {loaded.waiting} left</span>;
  const missing = [...new Set([...loaded.missing, ...loaded.models])];
  if (!missing.length) return null;
  if (game.workshop_loading) return <span>Reading Workshop addons</span>;
  return (
    <button className="warn" title={`Click to fix\n${missing.slice(0, 30).join("\n")}${missing.length > 30 ? "\n…" : ""}`} onClick={onFix}>
      {missing.length} missing
    </button>
  );
}

function mapSize(map: MapData) {
  const brushes = map.items.filter((i) => i.kind === "brush").length;
  return `${brushes} brushes, ${map.items.length - brushes} entities`;
}

function Counts({ map, open, onOpen }: { map: MapData; open: boolean; onOpen?: () => void }) {
  const text = mapSize(map);
  return onOpen ? (
    <button className="room-chip" aria-pressed={open} title="See how much room is left in the map" onClick={onOpen}>
      {text}
    </button>
  ) : (
    <span>{text}</span>
  );
}
