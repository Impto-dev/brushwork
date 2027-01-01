import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import type { Question } from "./Ask";
import { Icon } from "./Icon";
import type { Vec3 } from "./map";
import type { Count } from "./room";

export type Quality = "quick" | "best";
export const readQuality = (): Quality => (localStorage.getItem("quality") === "best" ? "best" : "quick");

export interface Problem {
  /** `stop` means it can't be played like this. */
  level: "stop" | "warn";
  title: string;
  help: string;
  keys: number[];
  /** A kind of entity that would solve it. */
  add: string | null;
  leak: boolean;
  /** The map has too many corners for the game. */
  corners: boolean;
}

interface Result {
  /** What the game calls the map, when it was finished. */
  name: string | null;
  problems: Problem[];
  leak: Vec3[];
  packed: number;
  /** What the game counted in the finished map. */
  counted: Count[];
  log: string;
}

const STEPS = [
  ["shapes", "Shapes"],
  ["sight", "What is visible"],
  ["light", "Light"],
] as const;
interface Progress {
  step: (typeof STEPS)[number][0];
  tenths: number;
}

export interface Build {
  step: Progress | null;
  result: Result | null;
  error: string;
  /** The game was asked to load the map. */
  playing: boolean;
  start: (quality: Quality, anyway: boolean) => Promise<void>;
  play: (name: string) => Promise<void>;
  /** Builds without playing. Says whether there is a map to play. */
  stay: (quality: Quality) => Promise<boolean>;
  /** Whether the game may load a map. Asks when somebody may be playing. */
  allow: () => Promise<boolean>;
  forget: () => void;
}

export function useBuild(ask: (q: Question) => void): Build {
  const [step, setStep] = useState<Progress | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [error, setError] = useState("");
  const [playing, setPlaying] = useState(false);
  const busy = useRef(false);
  /** Once you said yes, trying again in the open game needs no question. */
  const allowed = useRef(false);

  useEffect(() => {
    const heard = listen<Progress>("building", (e) => busy.current && setStep(e.payload));
    return () => void heard.then((stop) => stop());
  }, []);

  const allow = useCallback(async () => {
    // We start this one ourselves, so loading the next map in it is fine.
    if (!(await invoke<boolean>("game_open"))) allowed.current = true;
    if (allowed.current) return true;
    return new Promise<boolean>((answer) =>
      ask({
        title: "Load the map in the open game?",
        text: "Garry's Mod is open. It will leave what you are playing now.",
        choices: [
          { label: "Not now", run: () => answer(false) },
          {
            label: "Load the map",
            main: true,
            run: () => {
              allowed.current = true;
              answer(true);
            },
          },
        ],
      }),
    );
  }, [ask]);

  const play = useCallback(
    async (name: string) => {
      if (!(await allow())) return;
      try {
        await invoke("play_map", { name });
        setPlaying(true);
      } catch (e) {
        setError(String(e));
      }
    },
    [allow],
  );

  const make = useCallback(
    async (quality: Quality, anyway: boolean, then: (name: string) => Promise<void>) => {
      if (busy.current) return false;
      busy.current = true;
      setResult(null);
      setError("");
      setPlaying(false);
      setStep({ step: "shapes", tenths: 0 });
      try {
        const done = await invoke<Result>("build_map", { full: quality === "best", anyway });
        setResult(done);
        if (done.name) await then(done.name);
        return !!done.name;
      } catch (e) {
        setError(String(e));
        return false;
      } finally {
        busy.current = false;
        setStep(null);
      }
    },
    [],
  );
  const start = useCallback((quality: Quality, anyway: boolean) => make(quality, anyway, async (name) => void play(name)).then(() => {}), [make, play]);
  const stay = useCallback((quality: Quality) => make(quality, false, async () => {}), [make]);

  const forget = useCallback(() => {
    setResult(null);
    setError("");
  }, []);
  return { step, result, error, playing, start, play, stay, allow, forget };
}

interface CardProps {
  build: Build;
  onGoTo: (p: Problem) => void;
  onAdd: (kind: string) => void;
  onPlayAnyway: () => void;
  /** Makes a map with too many corners fit. */
  onFit: () => void;
  /** The compiler's own words, for Advanced mode. */
  showLog: boolean;
  /** Goes with a map that is ready. */
  offer?: ReactNode;
}

/** What the build is doing, and then what it found. */
export function BuildCard({ build: { step, result, error, playing, play, forget }, onGoTo, onAdd, onPlayAnyway, onFit, showLog, offer }: CardProps) {
  const [log, setLog] = useState(false);
  useEffect(() => setLog(false), [result]);
  if (step) {
    const at = STEPS.findIndex(([id]) => id === step.step);
    return (
      <section className="build" aria-label="Build">
        <header>
          <strong>Building the map</strong>
          <button onClick={() => void invoke("stop_build")}>Stop</button>
        </header>
        <div className="steps">
          {STEPS.map(([id, name], i) => (
            <div key={id} aria-current={i === at ? "step" : undefined}>
              {name}
              <progress max={10} value={i < at ? 10 : i > at ? 0 : step.tenths} aria-label={name} />
            </div>
          ))}
        </div>
      </section>
    );
  }
  if (!result && !error) return null;
  const stopped = error || !result?.name;
  const leak = result?.problems.some((p) => p.leak);
  const title = error || (stopped ? "The map can't be played yet" : playing ? `Garry's Mod is loading ${result.name}` : `${result.name} is ready`);
  return (
    <section className="build" aria-label="Build result">
      <header className={stopped ? "stop" : "done"} role={stopped ? "alert" : "status"}>
        <Icon name={stopped ? "warn" : "ok"} />
        <strong>{title}</strong>
        <button aria-label="Close" onClick={forget}>
          <Icon name="close" size={11} />
        </button>
      </header>
      {result && result.problems.length > 0 && (
        <ul>
          {result.problems.map((p) => (
            <li key={p.title + p.help} className={p.level}>
              <div>
                <Icon name="warn" />
                <strong>{p.keys.length > 1 ? `${p.title} (${p.keys.length})` : p.title}</strong>
                {p.corners && <button onClick={onFit}>Make it fit</button>}
                {p.add && <button onClick={() => onAdd(p.add!)}>Place one</button>}
                {(p.keys.length > 0 || p.leak) && <button onClick={() => onGoTo(p)}>Show</button>}
              </div>
              <p>{p.help}</p>
            </li>
          ))}
        </ul>
      )}
      {result && result.packed > 0 && result.name && (
        <ul>
          <li>
            <p>{result.packed} Workshop files were put inside the map, because the compiler needs them. Check their makers' rules before you publish it.</p>
          </li>
        </ul>
      )}
      {!stopped && offer}
      {log && showLog && result && <pre>{result.log.replace(/\n{2,}/g, "\n").trim()}</pre>}
      {result && ((showLog && result.log) || !stopped || (leak && !result.name)) && (
        <footer>
          {showLog && result.log && <button onClick={() => setLog(!log)}>{log ? "Hide log" : "Show log"}</button>}
          {leak && !result.name && <button onClick={onPlayAnyway}>Play anyway</button>}
          {result.name && <button onClick={() => void play(result.name!)}>{playing ? "Load again" : "Play"}</button>}
        </footer>
      )}
    </section>
  );
}
