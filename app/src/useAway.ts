import { useEffect, type RefObject } from "react";

/** Closes a menu on Escape and on a click outside it. Clicks on its own buttons, `own`, are left to them. */
export function useAway(box: RefObject<HTMLElement | null>, own: string, onClose: () => void) {
  useEffect(() => {
    const away = (e: PointerEvent) => {
      const on = e.target as Element;
      if (!box.current?.contains(on) && !on.closest(own)) onClose();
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
  }, [box, own, onClose]);
}
