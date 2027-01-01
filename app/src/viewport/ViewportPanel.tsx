import { useEffect, useRef, useState, type RefObject } from "react";
import type { Command } from "../commands";
import type { MapData } from "../map";
import type { Fitting } from "../PartsPanel";
import type { Report } from "../scripts";
import type { LandSettings } from "./land";
import type { ViewLayout } from "./layout";
import type { Look } from "./light";
import { Viewport, type WalkStyle } from "./scene";
import type { Brush } from "./props";
import type { Placing, Selection, ToolSettings } from "./tools";
import type { World } from "./world";

interface Props {
  layout: ViewLayout;
  /** `fresh` is another map than before, not a change to the same one. */
  shown: { map: MapData; fresh: boolean } | null;
  selection: Selection;
  settings: ToolSettings;
  toolSurfaces: boolean;
  floor: boolean;
  /** Look past outer walls into the rooms. */
  inside: boolean;
  look: Look;
  /** Only the map itself, to take its picture. */
  photo: boolean;
  /** The menu with small pictures is open. */
  peek: boolean;
  /** Lets the rest of the editor move the views. */
  view: RefObject<Viewport | null>;
  onPointer: (text: string) => void;
  onSelect: (selection: Selection) => void;
  onCommand: (command: Command, shown: Command | null) => void;
  onLight: (lamps: number | null, working: boolean) => void;
  onLoad: (missing: ReturnType<World["missing"]>) => void;
  onPin: (pinned: boolean) => void;
  onPlacing: (placing: Placing | null) => void;
  onFitting: (fitting: Fitting | null) => void;
  onReport: (report: Report | string | null) => void;
  onNext: (by: number) => void;
  onBrush: (some: Partial<Brush>) => void;
  onLand: (some: Partial<LandSettings>) => void;
  onLandKey: (key: number) => void;
  onLine: (points: number) => void;
  onLink: (from: number, to: number, x: number, y: number) => void;
  onWire: (id: string) => void;
  onUse: (key: number) => void;
  onWalk: (style: WalkStyle | null) => void;
}

export function ViewportPanel(p: Props) {
  const { layout, shown, selection, settings, toolSurfaces, floor, inside, look, photo, peek, view, onPointer, onSelect, onCommand, onLight, onLoad, onPin, onPlacing, onFitting, onReport, onNext, onBrush, onLand, onLandKey, onLine, onLink, onWire, onUse, onWalk } = p;
  const canvas = useRef<HTMLCanvasElement>(null);
  const overlay = useRef<HTMLCanvasElement>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    try {
      const v = new Viewport(canvas.current!, overlay.current!);
      Object.assign(v, { onPointer, onSelect, onCommand, onLight, onLoad, onPin, onPlacing, onFitting, onReport, onNext, onBrush, onLand, onLandKey, onLine, onLink, onWire, onUse, onWalk });
      view.current = v;
      return () => {
        v.dispose();
        view.current = null;
      };
    } catch (e) {
      setError(String(e));
    }
  }, [view, onPointer, onSelect, onCommand, onLight, onLoad, onPin, onPlacing, onFitting, onReport, onNext, onBrush, onLand, onLandKey, onLine, onLink, onWire, onUse, onWalk]);

  useEffect(() => view.current?.setLayout(layout), [view, layout]);
  useEffect(() => view.current?.showTools(toolSurfaces), [view, toolSurfaces]);
  useEffect(() => view.current?.showFloor(floor), [view, floor]);
  useEffect(() => view.current?.lookInside(inside), [view, inside]);
  useEffect(() => view.current?.setPhoto(photo), [view, photo]);
  useEffect(() => view.current?.setLook(look, peek), [view, look, peek]);
  useEffect(() => view.current?.setTools(settings), [view, settings]);
  useEffect(() => view.current?.setMap(shown?.map ?? null, shown?.fresh ?? true), [view, shown]);
  useEffect(() => view.current?.select(selection), [view, shown, selection]);

  return (
    <div className="viewport">
      <canvas ref={canvas} />
      <canvas ref={overlay} className="overlay" />
      <span className="view-label">3D</span>
      {layout === "four" && (
        <>
          <span className="view-label top">Top, X Y</span>
          <span className="view-label front">Front, X Z</span>
          <span className="view-label side">Side, Y Z</span>
        </>
      )}
      {error && (
        <p className="view-error" role="alert">
          The 3D view could not start. Updating your graphics driver usually fixes this.
          <br />
          {error}
        </p>
      )}
    </div>
  );
}
