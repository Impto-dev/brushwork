import { useEffect, useRef, useState, type RefObject } from "react";
import type { MapData } from "../map";
import type { ViewLayout } from "./layout";
import { Viewport } from "./scene";
import type { World } from "./world";

interface Props {
  layout: ViewLayout;
  map: MapData | null;
  selected: number | null;
  tools: boolean;
  /** Lets the rest of the editor move the views. */
  view: RefObject<Viewport | null>;
  onPointer: (text: string) => void;
  onPick: (item: number | null) => void;
  onLoad: (world: World) => void;
}

export function ViewportPanel({ layout, map, selected, tools, view, onPointer, onPick, onLoad }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    try {
      const v = new Viewport(canvas.current!);
      Object.assign(v, { onPointer, onPick, onLoad });
      view.current = v;
      return () => {
        v.dispose();
        view.current = null;
      };
    } catch (e) {
      setError(String(e));
    }
  }, [view, onPointer, onPick, onLoad]);

  useEffect(() => view.current?.setLayout(layout), [view, layout]);
  useEffect(() => view.current?.setMap(map), [view, map]);
  useEffect(() => view.current?.showTools(tools), [view, map, tools]);
  useEffect(() => view.current?.select(selected), [view, map, selected]);

  return (
    <div className="viewport">
      <canvas ref={canvas} />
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
