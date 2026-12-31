// Pick a set of keys, or give each action your own.
import { useEffect, useState } from "react";
import { Icon } from "./Icon";
import { ACTIONS, active, assign, chord, show, type ActionId, type KeySettings } from "./keymap";

const SETS = [
  ["blender", "Blender"],
  ["hammer", "Hammer"],
  ["own", "My own"],
] as const;

export function KeysPanel({ settings, onChange, onClose }: { settings: KeySettings; onChange: (s: KeySettings) => void; onClose: () => void }) {
  const [waiting, setWaiting] = useState<ActionId | null>(null);
  const [note, setNote] = useState("");
  const keys = active(settings);

  useEffect(() => {
    if (!waiting) return;
    const heard = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape") return setWaiting(null);
      const pressed = chord(e);
      if (!pressed) return;
      const next = assign(keys, waiting, pressed);
      if ("error" in next) return setNote(next.error);
      // Changing a ready-made set starts your own from it.
      onChange({ preset: "own", own: next.keys });
      setNote(next.took ? `${next.took} had that key and now has none.` : "");
      setWaiting(null);
    };
    const away = () => setWaiting(null);
    window.addEventListener("keydown", heard, true);
    window.addEventListener("pointerdown", away);
    return () => {
      window.removeEventListener("keydown", heard, true);
      window.removeEventListener("pointerdown", away);
    };
  }, [waiting, keys, onChange]);

  return (
    <section className="keys" aria-label="Keys">
      <header>
        <h2>Keys</h2>
        <button className="quiet" aria-label="Close keys" onClick={onClose}>
          <Icon name="close" size={11} />
        </button>
      </header>
      <div className="group" role="group" aria-label="Set of keys">
        {SETS.map(([id, name]) => (
          <button key={id} aria-pressed={settings.preset === id} onClick={() => (setNote(""), onChange({ ...settings, preset: id }))}>
            {name}
          </button>
        ))}
      </div>
      <div className="list">
        {ACTIONS.map(([id, name]) => (
          <div key={id}>
            <span>{name}</span>
            <button className="key" aria-label={`Key for ${name}`} aria-pressed={waiting === id} onClick={() => (setNote(""), setWaiting(id))}>
              {waiting === id ? "Press a key" : keys[id].map(show).join(" or ") || "Not set"}
            </button>
          </div>
        ))}
        <div>
          <span>Look around</span>
          <span className="muted">Right mouse</span>
        </div>
      </div>
      <p className="muted" role="status">
        {note || "Click a key to change it."}
      </p>
    </section>
  );
}
