// Opening a map from the Workshop, and bringing back what a map is missing.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { bringMap, isLink, lookAtMap, reached, stepsFor, things, type Brought, type Doing, type From, type Seen } from "./finished";
import { Icon } from "./Icon";
import { fileName } from "./map";
import { megabytes } from "./share";

interface Job {
  seen: Seen | null;
  looking: boolean;
  doing: Doing | null;
  /** The step that is the furthest so far. */
  at: number;
  error: string;
  start: (which?: string) => void;
  stop: () => void;
}

/** Looks at a map as soon as it is known, and brings it when asked. `files` is for its textures and models only. */
function useJob(from: From | null, files: boolean, onDone: (b: Brought) => void): Job {
  const [seen, setSeen] = useState<Seen | null>(null);
  const [looking, setLooking] = useState(false);
  const [doing, setDoing] = useState<Doing | null>(null);
  const [at, setAt] = useState(0);
  const [error, setError] = useState("");
  const key = JSON.stringify(from);
  const done = useRef(onDone);
  done.current = onDone;
  const busy = useRef(false);
  useEffect(() => {
    setSeen(null);
    setError("");
    setLooking(!!from);
    if (!from) return;
    let here = true;
    const timer = setTimeout(
      () =>
        void lookAtMap(from, files)
          .then((s) => here && setSeen(s), (e) => here && setError(String(e)))
          .finally(() => here && setLooking(false)),
      "string" === typeof from || "file" in from ? 0 : 300,
    );
    return () => {
      here = false;
      clearTimeout(timer);
    };
    // The key says everything about it.
  }, [key, files]);
  const steps = useRef(stepsFor(null, files));
  steps.current = stepsFor(seen, files);
  useEffect(() => {
    const heard = listen<Doing>("bringing", (e) => {
      if (!busy.current) return;
      setDoing(e.payload);
      setAt((a) => reached(steps.current, e.payload.step, a));
    });
    return () => void heard.then((stop) => stop());
  }, []);
  const start = (which?: string) => {
    if (!from || busy.current) return;
    busy.current = true;
    setError("");
    setAt(0);
    setDoing({ step: steps.current[0][0], percent: null });
    bringMap(from, files, which ?? null)
      .then((b) => done.current(b), (e) => String(e) !== "Stopped." && setError(String(e)))
      .finally(() => {
        busy.current = false;
        setDoing(null);
      });
  };
  // Nobody waits for it when the window is gone.
  useEffect(() => () => void (busy.current && invoke("stop_bring")), []);
  return { seen, looking, doing, at, error, start, stop: () => void invoke("stop_bring") };
}

function Progress({ job, files }: { job: Job; files: boolean }) {
  const { doing, at } = job;
  if (!doing) return null;
  return (
    <div className="bring-steps" role="status">
      {stepsFor(job.seen, files).map(([id, name], i) => (
        <div key={id} className={i < at ? "done" : i === at ? "now" : ""}>
          <Icon name={i < at ? "ok" : "right"} size={14} />
          <span>{i === at && doing.step === "tool" && id !== "tool" ? "Getting the next free program" : name}</span>
          {i === at && <progress max={100} value={doing.percent ?? undefined} aria-label={name} />}
        </div>
      ))}
      <button onClick={job.stop}>Stop</button>
    </div>
  );
}

/** What gets downloaded, before it is. Nobody should be surprised by it. */
function Needs({ seen }: { seen: Seen }) {
  if (!seen.needs.length) return null;
  const { needs } = seen;
  return (
    <div className="bring-needs">
      <b>{needs.length === 1 ? "This needs one free program" : `This needs ${needs.length} free programs`}</b>
      {needs.map((t) => (
        <p key={t.name}>
          {t.name} by {t.maker}
          <small>
            {t.about}. {t.download} MB to download, {t.disk} MB on your disk
          </small>
        </p>
      ))}
      <p className="muted">Brushwork gets {needs.length === 1 ? "it" : "them"} once, from {needs.length === 1 ? "its maker" : "their makers"}, and checks that the {needs.length === 1 ? "file is" : "files are"} the right {needs.length === 1 ? "one" : "ones"}.</p>
    </div>
  );
}

function About({ seen }: { seen: Seen }) {
  const { item } = seen;
  if (!item) return null;
  return (
    <div className="bring-item">
      {item.picture ? <img src={item.picture} alt="" /> : <span />}
      <div>
        <b>{item.title}</b>
        <small>{item.here ? "Already on this computer" : megabytes(item.size)}</small>
      </div>
    </div>
  );
}

const get = (seen: Seen | null, then: string) => (!seen?.needs.length ? then[0].toUpperCase() + then.slice(1) : `Get ${seen.needs.length === 1 ? "it" : "them"} and ${then}`);

export interface Opening {
  link?: string;
  file?: string;
}

interface OpenProps {
  opening: Opening;
  onFile: () => void;
  onOpened: (file: string, guarded: boolean) => void;
  onClose: () => void;
}

export function OpenWindow({ opening, onFile, onOpened, onClose }: OpenProps) {
  const box = useRef<HTMLDialogElement>(null);
  const [link, setLink] = useState(opening.link ?? "");
  const [maps, setMaps] = useState<string[]>([]);
  const { file } = opening;
  const from: From | null = file ? { file } : isLink(link) ? { link: link.trim() } : null;
  const job = useJob(from, false, (b) => {
    if (b.file) onOpened(b.file, b.guarded);
    else setMaps(b.maps);
  });
  const { seen, looking, doing, error } = job;
  useEffect(() => {
    if (!box.current?.open) box.current?.showModal();
    // The window itself would pick the first button.
    box.current?.querySelector("input")?.focus();
  }, []);
  useEffect(() => setMaps([]), [link, file]);
  // You picked the file already, so there is nothing left to ask.
  const start = useRef(job.start);
  start.current = job.start;
  const ready = !!file && !!seen && !seen.needs.length;
  useEffect(() => {
    if (ready) start.current();
  }, [ready]);
  return (
    <dialog ref={box} className="open-map" aria-labelledby="open-map" onCancel={onClose} onClose={onClose}>
      <h2 id="open-map">
        <Icon name="open" /> {file ? `Open ${fileName(file)}` : "Open a map"}
        <span className="space" />
        <button onClick={onClose}>Close</button>
      </h2>
      {!file && (
        <label>
          <b>Paste a Workshop link</b>
          <input value={link} disabled={!!doing} placeholder="https://steamcommunity.com/sharedfiles/filedetails/?id=…" spellCheck={false} onChange={(e) => setLink(e.target.value)} onKeyDown={(e) => e.key === "Enter" && seen && !maps.length && job.start()} />
        </label>
      )}
      {!file && link.trim() && !from && <p className="warn">That is not a link to a Workshop page.</p>}
      {looking && <p role="status">Looking…</p>}
      {seen && <About seen={seen} />}
      {seen && !doing && !maps.length && <Needs seen={seen} />}
      <Progress job={job} files={false} />
      {error && (
        <p className="warn" role="alert">
          {error}
        </p>
      )}
      {maps.length > 0 && !doing && (
        <div className="bring-maps">
          <b>Which map?</b>
          {maps.map((m) => (
            <button key={m} onClick={() => job.start(m)}>
              {m}
            </button>
          ))}
        </div>
      )}
      {seen && !doing && !maps.length && (!ready || error) && (
        <button className="primary" onClick={() => job.start()}>
          {error ? "Try again" : get(seen, "open the map")}
        </button>
      )}
      {(seen || file) && <p className="muted">It opens as a copy in Documents\Brushwork. Somebody else made it, so ask them before you share a changed one.</p>}
      {!file && !doing && (
        <div className="bring-file">
          <span className="muted">Or open a .vmf, .bsp or .gma file. You can also drop one here.</span>
          <button onClick={onFile}>Choose a file</button>
        </div>
      )}
    </dialog>
  );
}

export interface Offer {
  name: string;
  has: number;
}

interface FixProps {
  /** Names of what shows purple or not at all. */
  missing: string[];
  offer: Offer | null;
  searching: boolean;
  onDone: () => void;
  onClose: () => void;
}

/** What a map is missing, and where to get it. */
export function FixPanel({ missing, offer, searching, onDone, onClose }: FixProps) {
  const [from, setFrom] = useState<From | null>(null);
  const [other, setOther] = useState(false);
  const [link, setLink] = useState("");
  const [all, setAll] = useState(false);
  const chosen: From | null = from ?? (isLink(link) ? { link: link.trim() } : offer && !other ? "found" : null);
  const job = useJob(chosen, true, () => {
    setFrom(null);
    setLink("");
    setOther(false);
    onDone();
  });
  const { seen, doing } = job;
  const elsewhere = other || (!offer && !searching);
  const n = missing.length;
  const ask = useCallback(() => void invoke<string | null>("ask_finished").then((file) => file && setFrom({ file })), []);
  return (
    <section className="panel grow" aria-label="Missing things">
      <div className="bar title">
        <Icon name="warn" /> Missing things
        <span className="space" />
        <button className="quiet" onClick={onClose}>
          Close
        </button>
      </div>
      <div className="easy bring-fix">
        <b>{n === 1 ? "1 texture or model is missing" : `${n} textures and models are missing`}</b>
        <p className="muted">Your game does not have them, so they show purple or not at all. Finished maps often bring their own.</p>
        {searching && <p role="status">Looking on this computer…</p>}
        {offer && !other && (
          <p className="bring-good">
            <Icon name="ok" />
            <span>
              {offer.has >= n ? (n === 1 ? "It is" : `All ${n} are`) : `${offer.has} of ${n} are`} in {offer.name}
            </span>
          </p>
        )}
        {elsewhere && !doing && (
          <>
            {!offer && <p>No map on this computer has them. Where did this map come from?</p>}
            <label>
              Workshop link of the finished map
              <input value={link} spellCheck={false} placeholder="https://steamcommunity.com/…" onChange={(e) => (setFrom(null), setLink(e.target.value))} />
            </label>
            <button onClick={ask}>Choose a .bsp or .gma file</button>
            {from && typeof from === "object" && "file" in from && <span className="path">{fileName(from.file)}</span>}
          </>
        )}
        {seen && <About seen={seen} />}
        {seen && !doing && <Needs seen={seen} />}
        <Progress job={job} files />
        {job.error && (
          <p className="warn" role="alert">
            {job.error}
          </p>
        )}
        {chosen && !doing && (
          <button className="primary" disabled={!seen} onClick={() => job.start()}>
            {get(seen, "fix it")}
          </button>
        )}
        <p className="muted">They stay in Brushwork. Nothing in your game changes. When you press Play, the ones your map uses go inside it.</p>
        {offer && !doing && (
          <button className="quiet" onClick={() => (setOther(!other), setFrom(null), setLink(""))}>
            {other ? `Back to ${offer.name}` : "Look somewhere else"}
          </button>
        )}
        <button className="quiet" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? "Hide the list" : "Show the list"}
        </button>
        {all && (
          <ul>
            {missing.map((m) => (
              <li key={m}>{m}</li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}

/** Shown once, as soon as it is known how to help. */
export function FixNote({ count, offer, onFix, onClose }: { count: number; offer: Offer; onFix: () => void; onClose: () => void }) {
  return (
    <p className="note" role="status">
      <Icon name="warn" />
      <span>
        <b>{things(count)} missing.</b> {offer.name} has {offer.has >= count ? (count === 1 ? "it" : "all of them") : `${offer.has} of them`}.
      </span>
      <button className="primary" onClick={onFix}>
        Fix it
      </button>
      <button aria-label="Close message" onClick={onClose}>
        <Icon name="close" size={11} />
      </button>
    </p>
  );
}
