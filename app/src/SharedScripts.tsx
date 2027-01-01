// Scripts from other people: a look before they go on the shelf, and giving your own away.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Icon, iconOr } from "./Icon";
import { scriptToShare, shareScript, type Script, type SeenScript } from "./scripts";

function Window({ title, name, children, onClose }: { title: string; name: string; children: ReactNode; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (!box.current?.open) box.current?.showModal();
    // Otherwise the cross is chosen, because it comes first.
    box.current?.querySelector<HTMLElement>("button.primary:enabled")?.focus();
  }, []);
  return (
    <dialog ref={box} className="shared-script" aria-labelledby={name} onCancel={onClose} onClose={onClose}>
      <h2 id={name}>
        {title}
        <span className="space" />
        <button aria-label="Close" onClick={onClose}>
          <Icon name="close" size={11} />
        </button>
      </h2>
      {children}
    </dialog>
  );
}

const CAN = ["Changes only the map that is open", "Can't reach your files or the internet", "Can't put code for the game in your map", "One undo removes all of it"];

export function AddScript({ seen, onAdd, onClose }: { seen: SeenScript; onAdd: () => void; onClose: () => void }) {
  const [code, setCode] = useState(false);
  const { tool, problem } = seen;
  return (
    <Window title="Add this script?" name="add-script" onClose={onClose}>
      <div className="who">
        <span className="big">
          <Icon name={problem ? "warn" : iconOr(tool?.icon ?? "", "script")} size={34} />
        </span>
        <div>
          <b>{tool?.name ?? seen.name}</b>
          {tool?.about && <p>{tool.about}</p>}
          <small>
            {seen.name}.lua{tool?.by && `, says it is by ${tool.by}`}
          </small>
        </div>
      </div>
      {problem ? (
        <p className="warn" role="alert">
          This script has a mistake, so it can't be added. {problem.line && `Line ${problem.line}: `}
          {problem.text}
        </p>
      ) : (
        <div className="can">
          <b>What it can do</b>
          {CAN.map((c) => (
            <span key={c}>
              <Icon name="ok" /> {c}
            </span>
          ))}
        </div>
      )}
      {code && (
        <pre tabIndex={0} aria-label="Code">
          {seen.code}
        </pre>
      )}
      <div className="buttons">
        <button aria-pressed={code} onClick={() => setCode(!code)}>
          {code ? "Hide the code" : "Look at the code"}
        </button>
        <span className="space" />
        <button onClick={onClose}>Cancel</button>
        <button className="primary" disabled={!!problem} onClick={onAdd}>
          Add it
        </button>
      </div>
    </Window>
  );
}

const NAME = "script name";

export function ShareScript({ script, onSaid, onClose }: { script: Script; onSaid: (text: string) => void; onClose: () => void }) {
  const [by, setBy] = useState(script.tool?.by || (localStorage.getItem(NAME) ?? ""));
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  // Somebody else's goes on as it is, with their name.
  const name = script.own ? by : null;
  useEffect(() => {
    let here = true;
    const timer = setTimeout(() => void scriptToShare(script.id, name).then((c) => here && setCode(c), (e) => here && setError(String(e))), code ? 200 : 0);
    return () => {
      here = false;
      clearTimeout(timer);
    };
  }, [script.id, name]);
  const give = async (how: () => Promise<string | null>) => {
    setError("");
    try {
      if (script.own) localStorage.setItem(NAME, by.trim());
      const said = await how();
      if (!said) return;
      onSaid(said);
      onClose();
    } catch (e) {
      setError(String(e));
    }
  };
  const save = () =>
    give(async () => {
      const file = await shareScript(script.id, name);
      return file && `Saved as ${file}. Anyone with Brushwork can drop it in the window.`;
    });
  const copy = () =>
    give(async () => {
      // With these marks a chat leaves the stars and lines in the code alone.
      await navigator.clipboard.writeText(`\`\`\`lua\n${(await scriptToShare(script.id, name)).trim()}\n\`\`\``);
      return "Copied. Others paste it into Brushwork with Ctrl+V.";
    });
  return (
    <Window title={`Share ${script.tool?.name ?? script.id}`} name="share-script" onClose={onClose}>
      <div className="ways">
        <div>
          <b>As a file</b>
          <p>Send it in a chat or put it on a site. Others drop it in Brushwork.</p>
          <button className="primary" onClick={() => void save()}>
            Save the file
          </button>
        </div>
        <div>
          <b>As text</b>
          <p>Paste it in a chat or a forum post. Others paste it into Brushwork.</p>
          <button onClick={() => void copy()}>Copy the text</button>
        </div>
      </div>
      <pre tabIndex={0} aria-label="Code">
        {code}
      </pre>
      {script.own ? (
        <label>
          Your name on it <input value={by} maxLength={60} onChange={(e) => setBy(e.target.value)} /> <small>Leave it empty if you like.</small>
        </label>
      ) : (
        <small>{script.tool?.by ? `It keeps the name of ${script.tool.by}.` : "It doesn't say who made it."} Ask them before you pass it on.</small>
      )}
      {error && (
        <p className="warn" role="alert">
          {error}
        </p>
      )}
    </Window>
  );
}
