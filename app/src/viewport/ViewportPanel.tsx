import { useEffect, useRef, useState } from "react";
import type { ViewLayout } from "./layout";
import { Viewport } from "./scene";

export function ViewportPanel({ layout, onPointer }: { layout: ViewLayout; onPointer: (text: string) => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const view = useRef<Viewport | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    try {
      const v = new Viewport(canvas.current!);
      v.onPointer = onPointer;
      view.current = v;
      return () => {
        v.dispose();
        view.current = null;
      };
    } catch (e) {
      setError(String(e));
    }
  }, [onPointer]);

  useEffect(() => view.current?.setLayout(layout), [layout]);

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
