// Your own way of working: what each mode shows, and how the editor starts.
import { useRef } from "react";
import { PREFS, type Mode, type Parts, type Prefs } from "./prefs";
import type { Shown } from "./room";
import { useAway } from "./useAway";

const PARTS: [keyof Parts, string, string][] = [
  ["say", "Say what happens", "“When this button is pressed: the door opens”"],
  ["board", "Node board", "Boxes with lines between them, below the map"],
  ["lines", "Lines in the map", "Drag from one thing to another"],
  ["test", "Try it out", "See what happens without the game"],
];
const PANELS: [Prefs["panels"], string][] = [
  ["mode", "By mode"],
  ["short", "Short"],
  ["full", "Everything"],
];
const WALKS: [Prefs["walk"], string, string][] = [
  ["free", "Mouse stays free", "Hold the right mouse button to look and walk. All tools keep working."],
  ["game", "Like in the game", "The mouse always looks around, and you build at the cross in the middle."],
];
const STARTS: [Prefs["start"], string][] = [
  ["last", "Last used"],
  ["beginner", "Beginner"],
  ["advanced", "Advanced"],
];

interface Props {
  prefs: Prefs;
  guide: boolean;
  as: Shown;
  onPrefs: (p: Prefs) => void;
  onGuide: (on: boolean) => void;
  onAs: (as: Shown) => void;
  onKeys: () => void;
  onClose: () => void;
}

export function Preferences({ prefs, guide, as, onPrefs, onGuide, onAs, onKeys, onClose }: Props) {
  const box = useRef<HTMLElement>(null);
  useAway(box, ".settings", onClose);
  const set = (mode: Mode, part: keyof Parts, on: boolean) => onPrefs({ ...prefs, [mode]: { ...prefs[mode], [part]: on } });
  const tick = (key: "look" | "tell" | "warn" | "news", text: string, off = false) => (
    <label className="check">
      <input type="checkbox" checked={prefs[key] && !off} disabled={off} onChange={(e) => onPrefs({ ...prefs, [key]: e.target.checked })} /> {text}
    </label>
  );
  const fresh = JSON.stringify(prefs) === JSON.stringify(PREFS) && guide && as === "percent";
  return (
    <section className="look-menu settings-menu" aria-label="Preferences" ref={box}>
      <b>Preferences</b>
      <table>
        <thead>
          <tr>
            <th>Making things work</th>
            <th>Beginner</th>
            <th>Advanced</th>
          </tr>
        </thead>
        <tbody>
          {PARTS.map(([part, name, about]) => (
            <tr key={part}>
              <td>
                {name}
                <small>{about}</small>
              </td>
              {(["beginner", "advanced"] as const).map((mode) => (
                <td key={mode}>
                  <input type="checkbox" aria-label={`${name} in ${mode === "beginner" ? "Beginner" : "Advanced"}`} checked={prefs[mode][part]} onChange={(e) => set(mode, part, e.target.checked)} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      <div className="setting">
        <span>Start in</span>
        <div className="group" role="group" aria-label="Start in">
          {STARTS.map(([id, name]) => (
            <button key={id} aria-pressed={prefs.start === id} onClick={() => onPrefs({ ...prefs, start: id })}>
              {name}
            </button>
          ))}
        </div>
      </div>
      <div className="setting">
        <span>When you walk</span>
        <div className="group" role="group" aria-label="When you walk">
          {WALKS.map(([id, name, about]) => (
            <button key={id} aria-pressed={prefs.walk === id} title={about} onClick={() => onPrefs({ ...prefs, walk: id })}>
              {name}
            </button>
          ))}
        </div>
      </div>
      <label className="check">
        <input type="checkbox" checked={guide} onChange={(e) => onGuide(e.target.checked)} /> Guide beside a new map in Beginner
      </label>
      {tick("news", "Tell me when there is a new version")}
      <h3>Checks while you work</h3>
      {tick("look", "Look for holes in the map")}
      {tick("tell", "Tell me when a change opens the map", !prefs.look)}
      {tick("warn", "Warn me when the map is nearly full")}
      <div className="setting">
        <span>Those panels show</span>
        <div className="group" role="group" aria-label="Panels">
          {PANELS.map(([id, name]) => (
            <button key={id} aria-pressed={prefs.panels === id} onClick={() => onPrefs({ ...prefs, panels: id })}>
              {name}
            </button>
          ))}
        </div>
      </div>
      <div className="setting">
        <span>Show room left as</span>
        <div className="group" role="group" aria-label="Show room left as">
          <button aria-pressed={as === "percent"} onClick={() => onAs("percent")}>
            Percent
          </button>
          <button aria-pressed={as === "number"} onClick={() => onAs("number")}>
            Numbers
          </button>
        </div>
      </div>
      <div className="setting">
        <button onClick={onKeys}>Change keys</button>
        <button disabled={fresh} onClick={() => (onPrefs(PREFS), onGuide(true), onAs("percent"))}>
          Back to how it was
        </button>
      </div>
    </section>
  );
}
