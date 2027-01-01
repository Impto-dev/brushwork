// Trying a map without the game: what you see over the map, and what happened.
import { useEffect, useRef } from "react";
import { Icon } from "./Icon";
import { kindOf, seconds } from "./links";
import type { Playing } from "./play";
import type { Logic } from "./useLogic";

/** How much time fits on the line, before and after now. */
const SPAN = [5, 5] as const;

export function TryBar({ logic, play, walking }: { logic: Logic; play: Playing; walking: boolean }) {
  const { paused, slow } = logic;
  const [from, to] = [play.time - SPAN[0], play.time + SPAN[1]];
  const x = (t: number) => `${((t - from) / (to - from)) * 100}%`;
  const past = play.log.filter((h) => h.time >= from && h.kind !== "game").map((h) => ({ time: h.time, text: h.text, done: true }));
  const next = play.coming().filter((c) => c.time <= to && c.time > play.time).map((c) => ({ ...c, done: false }));
  // What happens at one moment shares a dot, and words never run into each other.
  const dots: { time: number; text: string; done: boolean; more: number }[] = [];
  for (const h of [...past, ...next]) {
    const last = dots.at(-1);
    if (last && last.done === h.done && h.time - last.time < 0.05) last.more++;
    else dots.push({ ...h, more: 0 });
  }
  let free = -Infinity;
  return (
    <>
      <div className="try-note" role="status">
        <Icon name="play" />
        <span>
          <b>Trying it out.</b> {play.stuck ? "It got stuck." : play.usable().length ? walking ? "Walk into the green zones, and press E at doors and buttons." : "Click what is green. Your map stays the same." : "There is nothing to press or walk into here."}
        </span>
        <button onClick={logic.quit}>Stop</button>
      </div>
      <div className="try-bar">
        <div className="row-of">
          <button onClick={() => logic.setPaused(!paused)} disabled={play.stuck}>
            <Icon name={paused ? "play" : "pause"} size={12} /> {paused ? "Go on" : "Pause"}
          </button>
          <button onClick={logic.start} title="From the start again">
            <Icon name="undo" size={13} /> Start over
          </button>
          <strong>{play.time.toFixed(1)} seconds</strong>
          <span className="space" />
          <div className="group" role="group" aria-label="Speed">
            <button aria-pressed={slow} onClick={() => logic.setSlow(true)}>
              Slow
            </button>
            <button aria-pressed={!slow} onClick={() => logic.setSlow(false)}>
              Normal
            </button>
          </div>
        </div>
        <div className="time-line" aria-hidden="true">
          <i className="done" style={{ left: x(Math.max(0, from)), right: "50%" }} />
          <i className="now" />
          {dots.map((d, i) => {
            const wide = d.time - free > 1.9;
            if (wide) free = d.time;
            return (
              <span key={i} className={d.done ? "dot past" : "dot"} style={{ left: x(d.time) }}>
                {wide && <small>{d.more ? `${d.text} +${d.more}` : d.text}</small>}
              </span>
            );
          })}
        </div>
      </div>
    </>
  );
}

export function TryPanel({ logic, play, onPlay }: { logic: Logic; play: Playing; onPlay?: () => void }) {
  const end = useRef<HTMLDivElement>(null);
  const count = play.log.length;
  useEffect(() => {
    // It can give a promise back, which is not a way to clean up.
    void end.current?.scrollIntoView({ block: "nearest" });
  }, [count]);
  const next = play.coming()[0];
  const items = logic.wiring!.items;
  return (
    <section className="panel grow" aria-label="Try it out">
      <div className="bar title">
        <Icon name="play" /> What happened
      </div>
      <div className="easy tried" aria-live="polite">
        {!count && <p className="muted">Nothing yet. Use something green in the map.</p>}
        {play.log.slice(-120).map((h, i) => {
          const item = items.get(h.key);
          return (
            <div className={`use ${h.kind === "nothing" ? "no" : ""} ${h.kind === "game" ? "game" : ""}`} key={count - Math.min(count, 120) + i}>
              <Icon name={item ? kindOf(item.label).icon : "entity"} />
              <span>
                <b>{h.text}</b>
                {h.hint && <small>{h.hint}</small>}
              </span>
              <small className="time">{h.time.toFixed(1)} s</small>
            </div>
          );
        })}
        <div ref={end} />
      </div>
      <div className="easy foot">
        {next && next.time > play.time && (
          <p>
            Next: {next.text}, in {seconds(Math.ceil(next.time - play.time))}
          </p>
        )}
        <p className="muted">This knows doors, buttons, lamps, sounds, texts, zones, timers and counters. Lamps say On or Off, the light itself does not change. The rest needs the real game.</p>
        {onPlay && (
          <button className="primary" onClick={onPlay}>
            <Icon name="play" size={12} /> Play in GMod
          </button>
        )}
      </div>
    </section>
  );
}
