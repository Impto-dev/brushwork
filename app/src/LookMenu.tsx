// How the 3D view shows the map: plain and bright, or lit as in the game.
import { useEffect, useRef } from "react";
import { Icon } from "./Icon";
import type { Look } from "./viewport/light";

interface Props {
  look: Look;
  lamps: number | null;
  /** The view in both looks. The lit one is missing until its light is ready. */
  pictures: { plain: string; lit: string } | null;
  onChange: (some: Partial<Look>) => void;
  onClose: () => void;
}

export const brightnessName = (n: number) => (n === 0 ? "Same as game" : `${2 ** Math.abs(n) >= 10 ? Math.round(2 ** Math.abs(n)) : Number((2 ** Math.abs(n)).toFixed(1))}× ${n > 0 ? "brighter" : "darker"}`);

export function LookMenu({ look, lamps, pictures, onChange, onClose }: Props) {
  const box = useRef<HTMLElement>(null);
  useEffect(() => {
    const away = (e: PointerEvent) => {
      const on = e.target as Element;
      if (!box.current?.contains(on) && !on.closest(".looks")) onClose();
    };
    const key = (e: KeyboardEvent) => {
      if (e.code !== "Escape") return;
      e.stopPropagation();
      onClose();
    };
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("pointerdown", away, true);
      window.removeEventListener("keydown", key, true);
    };
  }, [onClose]);
  return (
    <section className="look-menu" aria-label="Look of the 3D view" ref={box}>
      <div className="thumbs">
        {([["Plain", false, pictures?.plain], ["Lit", true, pictures?.lit]] as const).map(([name, lit, picture]) => (
          <button key={name} aria-pressed={look.lit === lit} onClick={() => onChange({ lit })}>
            {picture ? <img src={picture} alt="" /> : <span className="none">{!lit ? "" : lamps === 0 ? "No lamps yet" : "Working on it…"}</span>}
            {name}
          </button>
        ))}
      </div>
      {lamps === 0 && <p>This map has no lamps, so the game shows it fully bright. Add a light to see the difference.</p>}
      <label>
        <span>
          View brightness <b>{brightnessName(look.brightness)}</b>
        </span>
        <input type="range" min={-3} max={3} step={0.5} value={look.brightness} onChange={(e) => onChange({ brightness: Number(e.target.value) })} onDoubleClick={() => onChange({ brightness: 0 })} />
      </label>
      <label className="check">
        <input type="checkbox" checked={look.shadows} onChange={(e) => onChange({ shadows: e.target.checked })} /> Shadows
      </label>
      <label className="check">
        <input type="checkbox" checked={look.off} onChange={(e) => onChange({ off: e.target.checked })} /> Light switched-off lamps too
      </label>
    </section>
  );
}

export function LookButtons({ look, lamps, working, hint, disabled, open, onLit, onOpen }: { look: Look; lamps: number | null; working: boolean; hint: string; disabled: boolean; open?: boolean; onLit: (lit: boolean) => void; onOpen?: () => void }) {
  return (
    <div className="group looks" role="group" aria-label="Look of the 3D view">
      <button aria-pressed={!look.lit} disabled={disabled} onClick={() => onLit(false)} title={`Bright everywhere, good for building${hint}`}>
        <Icon name="ball" /> Plain
      </button>
      <button aria-pressed={look.lit} disabled={disabled} className={working && look.lit ? "working" : ""} onClick={() => onLit(true)} title={lamps === 0 ? "Add a light first. Without one the game shows a map fully bright." : `About how it looks in the game${hint}`}>
        <Icon name="sun" /> Lit
      </button>
      {onOpen && (
        <button aria-pressed={!!open} disabled={disabled} aria-label="More about the look" title="Brightness and shadows" onClick={onOpen}>
          <Icon name="down" size={11} />
        </button>
      )}
    </div>
  );
}
