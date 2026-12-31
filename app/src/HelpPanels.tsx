// The Help menu, the window to report a problem, and what is shown when the editor itself breaks.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Component, useEffect, useRef, useState, type ReactNode } from "react";
import { broke, computer, details, filled, whole, type Facts } from "./log";
import { useAway } from "./useAway";

/** A newer version, when there is one. */
export interface Newer {
  tag: string;
  about: string;
}

export function useNewer(ask: boolean): Newer | null {
  const [newer, setNewer] = useState<Newer | null>(null);
  useEffect(() => {
    if (!ask) return setNewer(null);
    let here = true;
    invoke<Newer | null>("new_version").then((n) => here && setNewer(n), () => {});
    return () => void (here = false);
  }, [ask]);
  return newer;
}

interface Props {
  version: string;
  newer: Newer | null;
  onReport: () => void;
  onGuide: () => void;
  onKeys: () => void;
  onOpen: (what: string, given?: Record<string, string>) => void;
  onClose: () => void;
}

export function HelpMenu({ version, newer, onReport, onGuide, onKeys, onOpen, onClose }: Props) {
  const box = useRef<HTMLElement>(null);
  useAway(box, ".help-button", onClose);
  const item = (name: string, run: () => void) => <button onClick={() => (onClose(), run())}>{name}</button>;
  return (
    <section className="look-menu help-menu" aria-label="Help" ref={box}>
      {newer && (
        <div className="newer">
          <i className="live" />
          <p>
            <b>Version {newer.tag.replace(/^v/, "")} is out</b>
            {newer.about && <small>{newer.about}</small>}
          </p>
          {item("See what's new", () => onOpen("open_version", { tag: newer.tag }))}
        </div>
      )}
      <div className="list">
        {item("Report a problem", onReport)}
        {item("Your first map, step by step", onGuide)}
        {item("Keys", onKeys)}
        <hr />
        {item("Licences of others", () => onOpen("open_licences"))}
        {item("Source code", () => onOpen("open_source"))}
      </div>
      <small>
        Brushwork Editor {version}, free and open source.
        <br />
        Not connected to Facepunch or Valve.
      </small>
    </section>
  );
}

export function ReportWindow({ facts, onClose }: { facts: Omit<Facts, "windows" | "graphics">; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  const [what, setWhat] = useState("");
  const [note, setNote] = useState("");
  // How it was when the window opened.
  const [along, setAlong] = useState(() => details({ ...facts, windows: "Windows", graphics: "" }));
  useEffect(() => {
    if (!box.current?.open) box.current?.showModal();
    void computer().then((c) => setAlong(details({ ...facts, ...c })), () => {});
  }, []);
  const copy = () => navigator.clipboard.writeText(whole(what, along));
  const send = async () => {
    const { text, cut } = filled(what, along);
    if (cut) await copy();
    await invoke("open_report", { filled: text });
    setNote(cut ? "Your text is too long to fill in. All of it is copied, so paste it on the page." : "The page is open in your browser. Press Submit there.");
  };
  const say = (job: Promise<unknown>, done?: string) => void job.then(() => done && setNote(done), (e) => setNote(String(e)));
  return (
    <dialog className="report" ref={box} aria-labelledby="report" onCancel={onClose} onKeyDown={(e) => e.stopPropagation()}>
      <h2 id="report">Report a problem</h2>
      <label>
        What went wrong?
        <textarea autoFocus rows={5} value={what} placeholder="What did you do, and what happened?" onChange={(e) => (setWhat(e.target.value), setNote(""))} />
      </label>
      <b>This goes along</b>
      <small>Nothing else. Not your maps, your name or your folders.</small>
      <pre tabIndex={0}>{along}</pre>
      <p>It opens a page on GitHub with this filled in. You press Submit there, and everybody can read it. No GitHub account? Copy it and send it any other way.</p>
      <p className="note-line" role="status">
        {note}
      </p>
      <div className="buttons">
        <button onClick={onClose}>{note ? "Close" : "Cancel"}</button>
        <span className="space" />
        <button onClick={() => say(copy(), "Copied.")}>Copy</button>
        <button className="primary" disabled={!what.trim()} title={what.trim() ? "" : "Say what went wrong first"} onClick={() => say(send())}>
          Open GitHub
        </button>
      </div>
    </dialog>
  );
}

/** Stands in for the whole window when something in it breaks. The map itself is kept outside the window. */
export class Guard extends Component<{ children: ReactNode }, { broken: boolean; report: boolean; version: string }> {
  state = { broken: false, report: false, version: "" };
  static getDerivedStateFromError = () => ({ broken: true });
  componentDidCatch(e: unknown) {
    broke(e);
    invoke<string>("app_version").then((version) => this.setState({ version }), () => {});
    // Nobody is left to ask about unsaved work, so it is kept for the next time.
    void listen("close-asked", () => void invoke("quit", { keep: true }));
  }
  render() {
    if (!this.state.broken) return this.props.children;
    return (
      <main className="broken">
        <h1>Something broke</h1>
        <p>Your map is still here. Start the window again to go on where you were.</p>
        <div>
          <button className="primary" autoFocus onClick={() => location.reload()}>
            Start again
          </button>
          <button onClick={() => this.setState({ report: true })}>Report a problem</button>
        </div>
        {this.state.report && <ReportWindow facts={{ version: this.state.version, mode: "", map: null, size: "", gmod: null }} onClose={() => this.setState({ report: false })} />}
      </main>
    );
  }
}
