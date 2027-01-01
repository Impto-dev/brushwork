// The settings of a script, and its code.
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Icon, iconOr } from "./Icon";
import { fileName } from "./map";
import { COMMANDS, indent, lineOf, readScript, saveScript, say, words, type Report, type Script, type Setting, type Values } from "./scripts";
import { Picture } from "./Shelf";

interface PanelProps {
  script: Script;
  values: Values;
  /** Name of the setting that waits for a click on the shelf. */
  picking: string;
  /** It has a spot and works there. */
  ready: boolean;
  /** What it would do, or why it cannot. */
  report: Report | string | null;
  /** Shares the column with the code. */
  short: boolean;
  onChange: (name: string, value: Values[string]) => void;
  onPick: (setting: Setting | null) => void;
  onPlace: () => void;
  onCode?: () => void;
  onShare: () => void;
  /** Takes it off the shelf. */
  onDrop: () => void;
}

export function ScriptPanel(p: PanelProps) {
  const { script, report } = p;
  const { tool } = script;
  return (
    <section className={`panel grow script ${p.short ? "short" : ""}`} aria-label="Script settings">
      <div className="bar title">
        <Icon name={iconOr(tool?.icon ?? "", "script")} /> {tool?.name ?? script.id}
        <span className="space" />
        {p.onCode && !p.short && (
          <button className="quiet" onClick={p.onCode}>
            {script.own ? "Edit script" : "See the code"}
          </button>
        )}
      </div>
      {tool?.about && !p.short && (
        <p className="about">
          {tool.about}
          {tool.by && ` By ${tool.by}.`}
        </p>
      )}
      {script.other && !p.short && (
        <div className="not-yours">
          <b>Someone else made this</b>
          It can only change this map, and one undo removes it. It can't reach your files or put code in the game.
        </div>
      )}
      {!!tool?.settings.length && (
        <div className="easy">
          {tool.settings.map((s) => (
            <Field key={s.name} setting={s} {...p} />
          ))}
        </div>
      )}
      <div className="foot">
        <button className="primary" disabled={!p.ready} onClick={p.onPlace}>
          Put it in the map
        </button>
        {typeof report === "string" ? (
          <p className="bad" role="alert">
            {report}
          </p>
        ) : report ? (
          <>
            <p role="status">
              {say(report)}
              {p.short && ` It took ${report.ms} ms.`}
            </p>
            {report.log.length > 0 && <pre className="prints">{report.log.join("\n")}</pre>}
          </>
        ) : (
          tool && <p>{tool.tip}.</p>
        )}
        {(script.own || script.other) && !p.short && (
          <div className="more">
            <button disabled={!!script.problem} onClick={p.onShare}>
              Share
            </button>
            {script.other && <button onClick={p.onDrop}>Take it off the shelf</button>}
          </div>
        )}
      </div>
    </section>
  );
}

function Field({ setting: s, values, picking, onChange, onPick }: { setting: Setting } & PanelProps) {
  const now = values[s.name] ?? s.default;
  switch (s.kind) {
    case "number":
      return (
        <label>
          <span>
            {s.name} <b>{Math.round(Number(now) * 1000) / 1000}</b>
          </span>
          <input type="range" min={s.low} max={s.high} step={s.step} value={Number(now)} onChange={(e) => onChange(s.name, Number(e.target.value))} />
        </label>
      );
    case "check":
      return (
        <label className="check">
          <input type="checkbox" checked={!!now} onChange={(e) => onChange(s.name, e.target.checked)} /> {s.name}
        </label>
      );
    case "choice":
      return (
        <label>
          {s.name}
          <select value={String(now)} onChange={(e) => onChange(s.name, e.target.value)}>
            {s.choices.map((c) => (
              <option key={c}>{c}</option>
            ))}
          </select>
        </label>
      );
    default: {
      const waits = picking === s.name;
      const name = String(now);
      return (
        <div className="named" role="group" aria-label={s.name}>
          <span>{s.name}</span>
          <div className="look">
            {name && <Picture kind={s.kind === "model" ? "prop" : "material"} name={name} />}
            <span className="path">{name ? fileName(name).replace(/\.mdl$/, "") : "None picked"}</span>
            <button aria-pressed={waits} onClick={() => onPick(waits ? null : s)} title={name}>
              {waits ? "Pick one below" : "Change"}
            </button>
          </div>
        </div>
      );
    }
  }
}

interface CodeProps {
  script: Script;
  /** Why it does not work, if it does not. */
  error: string;
  onSaved: () => void;
  /** Makes an own copy of a ready-made or borrowed script. */
  onCopy: () => void;
  onRun: () => void;
  onClose: () => void;
}

export function CodePanel({ script, error, onSaved, onCopy, onRun, onClose }: CodeProps) {
  const { id, own } = script;
  const [code, setCode] = useState("");
  const [state, setState] = useState<"Saved" | "Saving" | "Not saved">("Saved");
  const [commands, setCommands] = useState(false);
  const [trouble, setTrouble] = useState("");
  /** What still has to be written. */
  const waiting = useRef<string | null>(null);
  const timer = useRef(0);

  const write = useRef(async () => {});
  write.current = async () => {
    clearTimeout(timer.current);
    const text = waiting.current;
    if (text === null) return;
    waiting.current = null;
    try {
      await saveScript(id, text);
      if (waiting.current === null) setState("Saved");
      setTrouble("");
      onSaved();
    } catch (e) {
      waiting.current ??= text;
      setState("Not saved");
      setTrouble(String(e));
    }
  };
  useEffect(() => {
    // Another program may have changed it, unless there is something newer here.
    const load = () => void readScript(id).then((c) => waiting.current === null && setCode(c.replaceAll("\r\n", "\n")), (e) => setTrouble(String(e)));
    load();
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
      void write.current();
    };
  }, [id]);

  const change = (text: string) => {
    setCode(text);
    waiting.current = text;
    setState("Saving");
    clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void write.current(), 500);
  };
  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    const box = e.currentTarget;
    if (e.key === "Escape") return box.blur();
    if (e.key === "Enter" && e.ctrlKey) {
      e.preventDefault();
      return void write.current().then(onRun);
    }
    if (!own || e.ctrlKey || e.altKey || (e.key !== "Tab" && e.key !== "Enter")) return;
    e.preventDefault();
    const r = indent(box.value, box.selectionStart, box.selectionEnd, e.key === "Enter" ? "enter" : e.shiftKey ? "out" : "in");
    box.setSelectionRange(r.from, r.to);
    // The only way to change the text that Ctrl+Z still understands.
    document.execCommand(r.text ? "insertText" : "delete", false, r.text);
    box.setSelectionRange(...r.select);
  };
  const colours = useMemo(() => words(code), [code]);
  const lines = code.split("\n").length;
  const wrong = lineOf(error);
  return (
    <section className="panel grow" aria-label="Script code">
      <div className="bar">
        <Icon name="script" />
        <strong>{own ? `${id}.lua` : script.tool?.name}</strong>
        {own && <span className="muted">{state}</span>}
        <span className="space" />
        <button aria-pressed={commands} onClick={() => setCommands(!commands)}>
          Commands
        </button>
        <button aria-label="Close the code" title="Close the code" onClick={onClose}>
          <Icon name="close" size={11} />
        </button>
      </div>
      {!own && (
        <div className="own">
          <span>{script.other ? "Someone else made this one, so it stays as it is." : "This one comes with Brushwork, so it stays as it is."}</span>
          <button className="primary" onClick={onCopy}>
            Make my own copy
          </button>
        </div>
      )}
      {trouble && <p className="own" role="alert">{trouble}</p>}
      {commands ? (
        <div className="commands">
          {COMMANDS.map((g) => (
            <div key={g.title}>
              <h3>{g.title}</h3>
              {g.rows.map(([what, about]) => (
                <div key={what}>
                  <code>{what}</code>
                  <p>{about}</p>
                </div>
              ))}
            </div>
          ))}
        </div>
      ) : (
        <div className="code">
          <div className="lines" aria-hidden="true">
            {Array.from({ length: lines }, (_, i) => (i + 1 === wrong ? <b key={i}>{`${i + 1}\n`}</b> : `${i + 1}\n`))}
          </div>
          <div className="text">
            <pre aria-hidden="true">
              {colours.map(([text, kind], i) => (kind ? <span key={i} className={kind}>{text}</span> : text))}
              {"\n"}
            </pre>
            <textarea value={code} readOnly={!own} spellCheck={false} autoCapitalize="off" autoComplete="off" aria-label="Code. Press Escape to leave" onChange={(e) => change(e.target.value)} onKeyDown={onKey} />
          </div>
        </div>
      )}
    </section>
  );
}
