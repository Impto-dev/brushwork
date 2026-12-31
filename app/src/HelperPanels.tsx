import { useEffect, useRef, useState } from "react";
import { beforeAll, isUndone, keepUpTo, type HelperState, type HelperStep, type Versions } from "./helper";
import { Icon, iconOr } from "./Icon";

/** After this long without a word from it, the helper is probably done. */
const QUIET = 60_000;

interface Props {
  state: HelperState;
  versions: Versions;
  onStop: (stop: boolean) => void;
  /** Goes back to a version of the map. `stop` also holds the helper back. */
  onBack: (version: number, stop: boolean) => void;
}

/** Whether the helper is at work right now, as far as we can tell. */
export function useAtWork(state: HelperState): boolean {
  const [quiet, setQuiet] = useState(false);
  useEffect(() => {
    setQuiet(false);
    if (state.working.length) return;
    const timer = setTimeout(() => setQuiet(true), QUIET);
    return () => clearTimeout(timer);
  }, [state]);
  return state.on && !state.stopped && !!state.who && !quiet;
}

const heading = (state: HelperState, busy: boolean) => (state.stopped ? `${state.who || "AI"} is stopped` : busy ? `${state.who} is building` : `${state.who} is done for now`);

function Buttons({ state, versions, onStop, onBack }: Props) {
  const back = beforeAll(state.steps, versions);
  return (
    <footer>
      <button disabled={back === null} onClick={() => back !== null && onBack(back, true)} title="Stops it, and takes back every change it made">
        Undo all of it
      </button>
      {state.stopped ? (
        <button className="primary" onClick={() => onStop(false)} title="It can work again when you ask it to">
          Let it go on
        </button>
      ) : (
        <button className="primary" onClick={() => onStop(true)} title="What is done stays. It can't do anything until you let it go on">
          <Icon name="stop" size={12} /> Stop
        </button>
      )}
    </footer>
  );
}

/** The small card in the view. */
export function HelperCard(p: Props & { busy: boolean; onOpen: () => void }) {
  const { state, busy, onOpen } = p;
  const now = state.working.at(-1);
  const last = state.steps.at(-1);
  const count = state.steps.length + state.working.length;
  if (!state.on || !count) return null;
  return (
    <section className="helper-card" aria-label="AI helper">
      <header>
        <Icon name="ai" />
        <strong role="status">{heading(state, busy)}</strong>
        <button className="quiet" onClick={onOpen} title="See everything it did">
          {count} {count === 1 ? "step" : "steps"}
        </button>
      </header>
      <p>{now ? `Now: ${now.text}` : last ? `Last: ${last.text}` : ""}</p>
      <Buttons {...p} />
    </section>
  );
}

function Row({ step, versions, now, onBack }: { step: HelperStep; versions: Versions; now?: boolean; onBack?: Props["onBack"] }) {
  const gone = isUndone(step, versions);
  const keep = keepUpTo(step, versions);
  return (
    <li className={now ? "now" : gone ? "gone" : ""}>
      <Icon name={iconOr(step.icon, "box")} />
      <div>
        {step.text}
        {(now || gone || step.detail) && <small>{now ? "Working…" : gone ? "Taken back" : step.detail}</small>}
      </div>
      {keep !== null && onBack && (
        <button className="quiet" onClick={() => onBack(keep, false)} title="Keeps this step and takes back everything after it">
          Undo to here
        </button>
      )}
    </li>
  );
}

/** Everything it did, and the switch. */
export function HelperPanel(p: Props & { onSwitch: (on: boolean) => void; onClose: () => void }) {
  const { state, versions, onSwitch, onClose, onBack } = p;
  const end = useRef<HTMLLIElement>(null);
  const count = state.steps.length + state.working.length;
  useEffect(() => {
    // It gives something back, which must not become the clean-up.
    void end.current?.scrollIntoView({ block: "nearest" });
  }, [count]);
  return (
    <section className="panel grow helper" aria-label="AI helper">
      <div className="bar title">
        <Icon name="ai" /> AI helper
        <span className="space" />
        <button aria-label="Close the AI helper" onClick={onClose}>
          <Icon name="close" size={11} />
        </button>
      </div>
      <label className="check">
        <input type="checkbox" checked={state.on} onChange={(e) => onSwitch(e.target.checked)} /> Let an AI work on this map
      </label>
      <p className="muted">
        {!state.on
          ? "Your own AI program, such as Claude Code or Codex, can build here while you watch. It needs Brushwork connected to it. Everything it does can be undone."
          : state.who
            ? `${state.who} is connected. It can change the open map. When it saves over a file, it keeps the old one.`
            : "Ready. Now ask your AI to build something in Brushwork. You will see each step here."}
      </p>
      {count > 0 && (
        <ol>
          {state.steps.map((s) => (
            <Row key={s.id} step={s} versions={versions} onBack={onBack} />
          ))}
          {state.working.map((s) => (
            <Row key={s.id} step={s} versions={versions} now />
          ))}
          <li ref={end} className="end" aria-hidden="true" />
        </ol>
      )}
      {state.on && count > 0 && <Buttons {...p} />}
    </section>
  );
}
