// Putting the map on the Steam Workshop: a guide for Beginner, a panel for Advanced, and a window
// for a map that is there already.
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import type { Problem } from "./Build";
import { Icon, type IconName } from "./Icon";
import type { Viewport } from "./viewport/scene";
import { alsoNeeded, chosen, ICON, megabytes, MOST_TAGS, news, plain, shareBuild, sharePage, shareSave, shareState, shareUpload, square, TAGS, THUMB, titleFor, type Group, type Sent, type Sharing } from "./share";

type Look = "update" | "all";
interface Picture {
  icon: string;
  thumb: string;
}

export interface Share {
  open: boolean;
  /** Which window: a short one for a map that is on the Workshop, or everything. */
  look: Look;
  setLook: (look: Look) => void;
  state: Sharing | null;
  title: string;
  setTitle: (title: string) => void;
  tags: string[];
  setTags: (tags: string[]) => void;
  along: string[];
  setAlong: (along: string[]) => void;
  picture: Picture | null;
  setPicture: (picture: Picture | null) => void;
  /** The view shows what the picture will be. */
  photo: boolean;
  setPhoto: (on: boolean) => void;
  /** Takes the picture for the short window, and comes back to it. */
  another: () => void;
  take: () => void;
  step: number;
  setStep: (step: number) => void;
  /** What it is doing now, and how much of that is done. */
  doing: { text: string; percent: number | null } | null;
  building: boolean;
  problems: Problem[];
  error: string;
  saved: string;
  sent: Sent | null;
  /** Upload it as another page. */
  asNew: boolean;
  setAsNew: (on: boolean) => void;
  text: string;
  setText: (text: string) => void;
  start: () => void;
  close: () => void;
  build: () => Promise<boolean>;
  save: () => void;
  upload: () => void;
}

const BUILDING: Record<string, string> = { shapes: "Building the shapes", sight: "Working out what is visible", light: "Working out the light" };

/** `version` is different after every change to the map. */
export function useShare(view: RefObject<Viewport | null>, path: string | null, version: number, assets: number): Share {
  const [open, setOpen] = useState(false);
  const [look, setLook] = useState<Look>("all");
  const [state, setState] = useState<Sharing | null>(null);
  const [title, setTitle] = useState("");
  const [tags, setTags] = useState<string[]>([]);
  const [along, setAlong] = useState<string[]>([]);
  const [picture, setPicture] = useState<Picture | null>(null);
  const [photo, setPhoto] = useState(false);
  const [step, setStep] = useState(0);
  const [doing, setDoing] = useState<Share["doing"]>(null);
  const [building, setBuilding] = useState(false);
  const [problems, setProblems] = useState<Problem[]>([]);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState("");
  const [sent, setSent] = useState<Sent | null>(null);
  const [asNew, setAsNew] = useState(false);
  const [text, setText] = useState("");
  const busy = useRef(false);
  const seen = useRef<Set<string>>(new Set());

  const back = useRef(false);
  useEffect(() => {
    if (photo || !back.current) return;
    back.current = false;
    setLook("update");
  }, [photo]);
  const another = () => {
    back.current = true;
    setLook("all");
    setStep(2);
    setPhoto(true);
  };

  const close = useCallback(() => {
    setOpen(false);
    setPhoto(false);
  }, []);

  const read = useCallback(async (first: boolean) => {
    const s = await shareState();
    setState(s);
    if (first) {
      setTitle(s.known?.title ?? titleFor(s.name));
      setTags(s.known?.tags ?? []);
      setAlong(chosen(s.uses.groups, s.known));
    } else {
      // Only what is new gets the usual choice. The rest stays as you left it.
      const fresh = s.uses.groups.filter((g) => !seen.current.has(g.id));
      setAlong((a) => [...a, ...chosen(fresh, s.known)]);
    }
    seen.current = new Set(s.uses.groups.map((g) => g.id));
    return s;
  }, []);

  // Another map starts over.
  useEffect(() => {
    close();
    setPicture(null);
    setState(null);
    setStep(0);
    setSent(null);
    setAsNew(false);
    setText("");
    setProblems([]);
  }, [path, close]);

  const start = useCallback(() => {
    setOpen(true);
    setError("");
    setSaved("");
    setSent(null);
    setAsNew(false);
    setLook(state?.known?.when ? "update" : "all");
    // Once it is on the Workshop, the short window comes first.
    read(state === null).then(
      (s) => setLook(s.known?.when ? "update" : "all"),
      (e) => setError(String(e)),
    );
  }, [read, state]);

  // The map or the game's files changed while this is open.
  const opened = useRef(false);
  useEffect(() => {
    if (open && opened.current && !busy.current) read(false).catch((e) => setError(String(e)));
    opened.current = open;
  }, [open, version, assets, read]);

  useEffect(() => {
    const steps = listen<{ step: string; tenths: number }>("building", ({ payload: p }) => busy.current && setDoing({ text: BUILDING[p.step] ?? p.step, percent: p.tenths * 10 }));
    const words = listen<{ text: string; percent: number | null }>("sharing", (e) => busy.current && setDoing(e.payload));
    return () => {
      void steps.then((stop) => stop());
      void words.then((stop) => stop());
    };
  }, []);

  /** One job at a time. Says whether it went well. */
  const work = useCallback(async (words: string, job: () => Promise<boolean>) => {
    if (busy.current) return false;
    busy.current = true;
    setError("");
    setSaved("");
    setDoing({ text: words, percent: null });
    try {
      return await job();
    } catch (e) {
      if (String(e) !== "Stopped.") setError(String(e));
      return false;
    } finally {
      busy.current = false;
      setDoing(null);
      setBuilding(false);
    }
  }, []);

  const make = useCallback(async () => {
    setBuilding(true);
    setProblems([]);
    const done = await shareBuild();
    setProblems(done.problems);
    setBuilding(false);
    const s = await read(false);
    return !!done.map && s.built !== null;
  }, [read]);
  const build = useCallback(() => work("Starting", make), [work, make]);

  const ask = { title, tags, with: along };
  const save = () =>
    void work("Packing", async () => {
      if (!state?.built && !(await make())) return false;
      const done = await shareSave(ask, picture?.thumb ?? "");
      if (done) setSaved(`Saved, ${megabytes(done.size)}.`);
      return !!done;
    });
  const upload = () =>
    void work("Starting", async () => {
      if (!state?.built && !(await make())) return false;
      const number = asNew ? null : (state?.known?.number ?? null);
      const done = await shareUpload(ask, picture?.icon ?? null, picture?.thumb ?? "", number, text);
      // Read first: a page that was made but stayed empty must be filled by the next try.
      await read(false);
      if (done.number) setAsNew(false);
      if (done.error) {
        setSent(done.agree ? done : null);
        throw done.error;
      }
      setSent(done);
      setText("");
      setPicture(null);
      return true;
    });
  const take = () => {
    const v = view.current;
    if (!v) return;
    setPicture({ icon: v.takePhoto(ICON, "jpeg"), thumb: v.takePhoto(THUMB, "png") });
    setPhoto(false);
  };
  return { open, look, setLook, state, title, setTitle, tags, setTags, along, setAlong, picture, setPicture, photo, setPhoto, another, take, step, setStep, doing, building, problems, error, saved, sent, asNew, setAsNew, text, setText, start, close, build, save, upload };
}

interface Props {
  share: Share;
  onGoTo: (p: { keys: number[]; leak: boolean }) => void;
  /** What there is to say about its reflections. */
  shine?: string;
}

/** The square in the view, and the button that takes the picture. */
export function PhotoFrame({ share }: { share: Share }) {
  return (
    <>
      <div className="photo" aria-hidden="true" />
      <p className="say">Fly to a nice spot. What is in the square becomes the picture</p>
      <div className="photo-buttons">
        <button className="primary" onClick={share.take}>
          <Icon name="camera" /> Take the picture
        </button>
        <OwnPicture share={share} />
        <button onClick={() => share.setPhoto(false)}>Cancel</button>
      </div>
    </>
  );
}

function OwnPicture({ share }: { share: Share }) {
  const file = useRef<HTMLInputElement>(null);
  const [bad, setBad] = useState(false);
  return (
    <>
      <button onClick={() => file.current?.click()}>{bad ? "That is not a picture. Try another" : "Use my own"}</button>
      <input
        ref={file}
        type="file"
        accept="image/*"
        hidden
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = "";
          if (!f) return;
          square(f).then(
            (p) => {
              setBad(false);
              share.setPicture(p);
              share.setPhoto(false);
            },
            () => setBad(true),
          );
        }}
      />
    </>
  );
}

const Line = ({ icon, bad, children, end }: { icon?: IconName; bad?: boolean; children: ReactNode; end?: ReactNode }) => (
  <div className={`line ${bad ? "bad" : ""}`}>
    <Icon name={icon ?? (bad ? "warn" : "ok")} />
    <span>{children}</span>
    <i>{end}</i>
  </div>
);

const Hidden = () => (
  <p className="aside">
    <Icon name="eye" />
    <span>Only you can see it at first. You make it public on its Steam page, where you also write the description.</span>
  </p>
);

function Tags({ share: { tags, setTags } }: { share: Share }) {
  return (
    <div className="tags" role="group" aria-label={`Tags, up to ${MOST_TAGS}`}>
      {TAGS.map((t) => {
        const id = t.toLowerCase();
        const on = tags.includes(id);
        return (
          <button key={id} aria-pressed={on} disabled={!on && tags.length >= MOST_TAGS} onClick={() => setTags(on ? tags.filter((x) => x !== id) : [...tags, id])}>
            {t}
          </button>
        );
      })}
    </div>
  );
}

function Shot({ share: { picture, state, setPhoto }, size }: { share: Share; size: number }) {
  if (picture) return <img className="shot" src={picture.icon} alt="Picture of your map" style={{ width: size }} />;
  return (
    <button className="shot" style={{ width: size }} onClick={() => setPhoto(true)}>
      <Icon name="camera" size={22} />
      {state?.known?.when ? "Stays the same" : "Take a picture"}
    </button>
  );
}

function Doing({ share: { doing, building } }: { share: Share }) {
  if (!doing) return null;
  return (
    <div className="doing" role="status">
      <span>{doing.percent ? `${doing.text}, ${doing.percent}%` : `${doing.text}…`}</span>
      {building && <button onClick={() => void invoke("stop_build")}>Stop</button>}
      <progress max={100} value={doing.percent ?? undefined} aria-label={doing.text} />
    </div>
  );
}

function Problems({ share: { state, problems, error, sent, saved }, onGoTo }: Props) {
  // The list of files names these already.
  const lost = (state?.uses.missing ?? []).map((m) => m.name.replace(/^materials\/|\.vmt$/g, ""));
  return (
    <>
      {problems.filter((p) => !lost.some((name) => p.title.endsWith(name))).map((p) => (
        <div className="trouble" key={p.title + p.help}>
          <Line bad end={(p.keys.length > 0 || p.leak) && <button onClick={() => onGoTo(p)}>Show</button>}>
            {p.title}
          </Line>
          <p>{p.help}</p>
        </div>
      ))}
      {error && (
        <div className="trouble" role="alert">
          <Line bad end={sent?.agree && <button onClick={() => void sharePage(null)}>Read them</button>}>
            {error}
          </Line>
        </div>
      )}
      {saved && <Line>{saved}</Line>}
    </>
  );
}

/** After a good upload. */
function Done({ share }: { share: Share }) {
  const { sent, state, along, close } = share;
  if (!sent?.number || sent.error) return null;
  const more = alsoNeeded(state?.uses.groups ?? [], along);
  return (
    <div className="share-body">
      <Line>
        <strong>Your map is on the Workshop</strong>
      </Line>
      <ol className="next">
        <li>Open its page. Only you can see it for now.</li>
        <li>Write a description and add more pictures there.</li>
        {more.length > 0 && (
          <li>
            Add {more.length === 1 ? "this addon" : "these addons"} under "Required items", or players see pink squares and errors:
            {more.map((g) => (
              <button key={g.id} className="quiet" onClick={() => void sharePage(g.number)}>
                {g.name}
              </button>
            ))}
          </li>
        )}
        <li>Set its visibility to public when you are happy with it.</li>
      </ol>
      <div className="ends">
        <button onClick={close}>Close</button>
        <button className="primary" onClick={() => void sharePage(sent.number)}>
          Open its page
        </button>
      </div>
    </div>
  );
}

const NOTES: Record<Group["whose"], string> = {
  own: "",
  folder: "From your addons folder",
  workshop: "Someone else's addon",
  server: "From a server you joined",
  game: "Not every player has this game",
};

/** Whose files go along. */
function Files({ share, onGoTo, shine }: Props) {
  const { state, along, setAlong } = share;
  if (!state) return null;
  const { groups, missing } = state.uses;
  const size = state.size + groups.filter((g) => along.includes(g.id) && g.whose !== "game").reduce((n, g) => n + g.size, 0);
  const theirs = groups.some((g) => ["folder", "workshop", "server"].includes(g.whose) && along.includes(g.id));
  const show = (keys: number[]) => keys.length > 0 && { onClick: () => onGoTo({ keys, leak: false }), title: "Show where it is used" };
  return (
    <div>
      <div className="files-head">
        <strong>What goes along</strong>
        <span>{state.built ? megabytes(size) : ""}</span>
      </div>
      <table>
        <tbody>
          <tr>
            <td>
              {state.name}.bsp
              <small>{state.built ? `Best light, built ${new Date(state.built * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}${shine ? `, ${shine}` : ""}` : `Has to be built first${shine === "without reflections" ? ". It has no reflections yet" : ""}`}</small>
            </td>
            <td />
            <td>{state.built ? megabytes(state.size) : ""}</td>
          </tr>
          {groups.map((g) => (
            <tr key={g.id}>
              <td>
                <button className="quiet" {...show(g.keys)} disabled={!g.keys.length}>
                  {g.name}
                </button>
                <small>{[NOTES[g.whose], g.what].filter(Boolean).join(", ")}</small>
              </td>
              <td>
                {g.whose !== "game" && (
                  <select aria-label={g.name} value={along.includes(g.id) ? "pack" : "leave"} onChange={(e) => setAlong(e.target.value === "pack" ? [...along, g.id] : along.filter((a) => a !== g.id))}>
                    <option value="pack">Pack</option>
                    <option value="leave">{g.whose === "workshop" ? "Players add it" : "Leave out"}</option>
                  </select>
                )}
              </td>
              <td className={along.includes(g.id) ? "" : "out"}>{g.whose === "game" ? <Icon name="warn" /> : megabytes(g.size)}</td>
            </tr>
          ))}
          {missing.map((m) => (
            <tr key={m.name}>
              <td colSpan={2}>
                <button className="quiet" {...show(m.keys)} disabled={!m.keys.length}>
                  {m.name.split("/").at(-1)}
                </button>
                <small>Nowhere to be found: {m.name}</small>
              </td>
              <td>
                <Icon name="warn" />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {theirs && (
        <p className="aside warn">
          <Icon name="warn" />
          <span>Only pack someone else's work if they allow it.</span>
        </p>
      )}
    </div>
  );
}

const ready = (s: Share) => !s.doing && !!s.title.trim() && (!!s.picture || !!(s.state?.known?.when && !s.asNew));
const whyNot = (s: Share) => (!s.title.trim() ? "Give your map a name first" : !ready(s) && !s.doing ? "Take a picture first" : undefined);
const Close = ({ share }: { share: Share }) => (
  <button className="quiet" aria-label="Close" onClick={share.close}>
    <Icon name="close" size={12} />
  </button>
);

/** Advanced: everything at once. */
export function SharePanel({ share, onGoTo, shine }: Props) {
  const { state, title, setTitle, doing } = share;
  const update = !!state?.known && !share.asNew;
  return (
    <section className="panel grow share" aria-label="Workshop">
      <div className="bar title">
        <Icon name="share" /> Workshop
        <span className="space" />
        <Close share={share} />
      </div>
      {share.sent?.number && !share.sent.error ? (
        <Done share={share} />
      ) : (
        <div className="share-body">
          <div className="share-top">
            <Shot share={share} size={104} />
            <div>
              <label>
                Name
                <input value={title} maxLength={128} onChange={(e) => setTitle(e.target.value)} />
              </label>
              <div className="ends start">
                {share.picture && (
                  <button onClick={() => share.setPhoto(true)}>
                    <Icon name="camera" size={14} /> New picture
                  </button>
                )}
                {!share.picture && <OwnPicture share={share} />}
              </div>
            </div>
          </div>
          <div>
            <p>Tags, up to {MOST_TAGS}</p>
            <Tags share={share} />
          </div>
          <Files share={share} onGoTo={onGoTo} shine={shine} />
          {update && <News share={share} />}
          <Problems share={share} onGoTo={onGoTo} />
          {!update && <Hidden />}
          <Doing share={share} />
          <div className="ends">
            <button disabled={!!doing || !title.trim()} onClick={share.save} title="Keep it as a file and upload it some other way">
              Save .gma
            </button>
            <span className="space" />
            {!state?.built && (
              <button disabled={!!doing} onClick={() => void share.build()} title="With the best light. This can take minutes">
                Build the map
              </button>
            )}
            <button className="primary" disabled={!ready(share)} title={whyNot(share)} onClick={share.upload}>
              {update ? "Update" : "Upload"}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}

function News({ share: { text, setText } }: { share: Share }) {
  return (
    <label>
      What is new? Players can read this
      <textarea rows={3} value={text} onChange={(e) => setText(e.target.value)} />
      {!plain(text) && <small className="warn">Steam only keeps plain English letters here. With others the text gets lost.</small>}
    </label>
  );
}

/** Beginner: one thing after the other. */
export function ShareGuide({ share, onGoTo, shine }: Props) {
  const { state, step, setStep, doing, title, setTitle, along, setAlong, picture, photo, setPhoto } = share;
  const { groups = [], missing = [] } = state?.uses ?? {};
  const addons = groups.filter((g) => g.whose === "workshop" || g.whose === "server");
  const games = groups.filter((g) => g.whose === "game");
  const fine = !missing.length && !games.length;
  const update = !!state?.known && !share.asNew;
  const go = (n: number) => {
    setPhoto(n === 2 && !picture);
    setStep(n);
  };
  const steps: { title: string; end?: string; done: boolean; body: ReactNode }[] = [
    {
      title: "Build it with the best light",
      done: !!state?.built,
      body: (
        <>
          <p>This takes longer than when you press Play, but it looks better. It can take minutes for a big map.</p>
          {shine && <p>{shine === "without reflections" ? "It has no reflections yet. Press Play first, and then Make reflections." : `It goes ${shine}.`}</p>}
          {!doing && !state?.built && (
            <button className="primary" onClick={() => void share.build().then((ok) => ok && setStep(1))}>
              Build my map
            </button>
          )}
        </>
      ),
    },
    {
      title: "Check that nothing is missing",
      end: !state ? "" : fine ? "All fine" : "Look here",
      done: fine,
      body: (
        <>
          {fine && <p>Every texture, prop and sound was found. Your own files go along by themselves.</p>}
          {missing.map((m) => (
            <Line key={m.name} bad end={m.keys.length > 0 && <button onClick={() => onGoTo({ keys: m.keys, leak: false })}>Show</button>}>
              {m.name.split("/").at(-1)} is nowhere to be found
            </Line>
          ))}
          {games.map((g) => (
            <Line key={g.id} bad end={g.keys.length > 0 && <button onClick={() => onGoTo({ keys: g.keys, leak: false })}>Show</button>}>
              {g.what} from {g.name}. Players without that game see pink squares or errors
            </Line>
          ))}
          {addons.map((g) => (
            <div key={g.id}>
              <p>
                You used {g.what} from <b>{g.name}</b>.{g.whose === "workshop" && !along.includes(g.id) && " Players will need that addon too."}
              </p>
              <label className="check">
                <input type="checkbox" checked={along.includes(g.id)} onChange={(e) => setAlong(e.target.checked ? [...along, g.id] : along.filter((a) => a !== g.id))} /> Pack it with my map. Its maker allows that
              </label>
            </div>
          ))}
        </>
      ),
    },
    {
      title: "Take a picture",
      done: !!picture || (update && !!state?.known?.when),
      body: picture ? (
        <>
          <Shot share={share} size={200} />
          <button onClick={() => setPhoto(true)}>
            <Icon name="camera" size={14} /> Take another
          </button>
        </>
      ) : (
        <>
          <p>People see this first in the Workshop. A bright place that shows what your map is about works best.</p>
          {!photo && <button onClick={() => setPhoto(true)}>Show the square</button>}
        </>
      ),
    },
    {
      title: "Name and tags",
      done: !!title.trim() && step > 3,
      body: (
        <>
          <label>
            Name
            <input value={title} maxLength={128} onChange={(e) => setTitle(e.target.value)} />
          </label>
          <p>Pick up to {MOST_TAGS} that fit</p>
          <Tags share={share} />
        </>
      ),
    },
    {
      title: update ? "Update it" : "Upload it",
      done: false,
      body: (
        <>
          {update ? <News share={share} /> : <Hidden />}
          <button className="primary" disabled={!ready(share)} title={whyNot(share)} onClick={share.upload}>
            {update ? "Update my map" : "Upload to the Workshop"}
          </button>
          {whyNot(share) && <p>{whyNot(share)}.</p>}
        </>
      ),
    },
  ];
  return (
    <section className="panel grow share" aria-label="Share your map">
      <div className="bar title">
        <Icon name="share" /> Share your map
        <span className="space" />
        <Close share={share} />
      </div>
      {share.sent?.number && !share.sent.error ? (
        <Done share={share} />
      ) : (
        <div className="share-body">
          <ol className="guide">
            {steps.map((s, i) => (
              <li key={s.title} className={i === step ? "now" : s.done && i < step ? "done" : ""} aria-current={i === step ? "step" : undefined}>
                <i>{s.done && i < step ? <Icon name="ok" size={13} /> : i + 1}</i>
                <div>
                  {s.title}
                  {s.end && i < step && <small>{s.end}</small>}
                  {i === step && <div className="now-body">{s.body}</div>}
                </div>
              </li>
            ))}
          </ol>
          <Problems share={share} onGoTo={onGoTo} />
          <Doing share={share} />
          <div className="ends">
            {step > 0 && (
              <button disabled={!!doing} onClick={() => go(step - 1)}>
                Back
              </button>
            )}
            <span className="space" />
            {step < 4 && (
              <button className={steps[step].done || step === 1 ? "primary" : ""} disabled={!!doing || (step !== 1 && step !== 3 && !steps[step].done) || (step === 3 && !title.trim())} onClick={() => go(step + 1)}>
                Next
              </button>
            )}
          </div>
        </div>
      )}
    </section>
  );
}

/** For a map that is on the Workshop already. */
export function UpdateWindow({ share, onGoTo }: Props) {
  const { state, doing } = share;
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (!box.current?.open) box.current?.showModal();
    box.current?.querySelector("textarea")?.focus();
  }, []);
  const known = state?.known;
  if (!state || !known?.when) return null;
  const done = share.sent?.number && !share.sent.error;
  const more = (then: () => void) => {
    share.setLook("all");
    then();
  };
  return (
    <dialog
      ref={box}
      className="share update"
      aria-labelledby="update"
      onCancel={(e) => {
        e.preventDefault();
        if (!doing) share.close();
      }}
    >
      <h2 id="update">
        <Icon name="share" /> Update your map
        <span className="space" />
        {!doing && <Close share={share} />}
      </h2>
      {done ? (
        <div className="share-body">
          <Line>Everyone who has your map gets the new version.</Line>
          <div className="ends">
            <button onClick={() => void sharePage(known.number)}>Open its page</button>
            <button className="primary" onClick={share.close}>
              Close
            </button>
          </div>
        </div>
      ) : (
        <div className="share-body">
          <div className="share-top">
            {share.picture && <Shot share={share} size={84} />}
            <div>
              <strong>{known.title}</strong>
              <p>On the Workshop, last uploaded {new Date(known.when * 1000).toLocaleDateString([], { day: "numeric", month: "long" })}</p>
            </div>
            <button onClick={() => void sharePage(known.number)}>Open its page</button>
          </div>
          <div>
            <Line bad={!state.built} icon={state.built ? "ok" : "light"} end={state.built ? "Ready" : "First, when you press Update"}>
              Build it again with the best light
            </Line>
            <Line end={news(state.uses.groups, share.along, known)}>Textures, props and sounds</Line>
            {state.uses.missing.length > 0 && <Line bad end={<button onClick={() => more(() => {})}>Look</button>}>Some files are nowhere to be found</Line>}
            <Line end={share.picture ? "A new one" : "Stays the same"}>Picture</Line>
          </div>
          <News share={share} />
          <p className="aside">
            <Icon name="warn" />
            <span>Everyone who has your map gets this version.</span>
          </p>
          <Problems share={share} onGoTo={(p) => more(() => onGoTo(p))} />
          <Doing share={share} />
          <div className="ends">
            <button className="quiet" disabled={!!doing} onClick={() => more(() => (share.setAsNew(true), share.setStep(0)))}>
              Upload as a new map instead
            </button>
            <span className="space" />
            <button disabled={!!doing} onClick={share.another}>
              New picture
            </button>
            <button className="primary" disabled={!ready(share)} onClick={share.upload}>
              Update
            </button>
          </div>
        </div>
      )}
    </dialog>
  );
}
