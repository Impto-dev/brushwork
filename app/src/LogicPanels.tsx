// What sets off what: as sentences, as a list, and one link with everything about it.
import { useEffect, useRef, useState } from "react";
import { Icon, type IconName } from "./Icon";
import { aimLink, called, canDo, doesWords, doing, idOf, kindOf, MAKES, rename, seconds, SOUNDS, whenSentence, whenWords, type Choice, type Link, type Problem } from "./links";
import type { Item } from "./map";
import { Text } from "./Properties";
import { useAway } from "./useAway";
import type { Logic } from "./useLogic";

const WAITS = [0, 0.5, 1, 2, 3, 5, 10, 30, 60];
const later = (n: number) => (n ? `${seconds(n)} later` : "right away");
const capital = (t: string) => t.charAt(0).toUpperCase() + t.slice(1);
/** "The door", and its name when it has one. */
const the = (item: Item) => `The ${kindOf(item.label).name.toLowerCase()}`;
const value = (item: Item, key: string) => item.values.find(([k]) => k.toLowerCase() === key)?.[1] ?? "";
const plain = (item: Item) => item.kind === "brush";

/** What a thing can do or tell, the usual ones first and the rest under it. */
function Choose({ choices, now, label, words, onPick }: { choices: { all: Choice[]; usual: number }; now: string; label: string; words: (c: Choice) => string; onPick: (name: string) => void }) {
  const { all, usual } = choices;
  const known = all.find((c) => c.name.toLowerCase() === now.toLowerCase());
  const list = (some: Choice[]) =>
    some.map((c) => (
      <option key={c.name} value={c.name} title={c.about}>
        {words(c)}
      </option>
    ));
  return (
    <select value={known?.name ?? now} aria-label={label} title={known?.about} onChange={(e) => onPick(e.target.value)}>
      {!known && <option value={now}>{now || "Pick one"}</option>}
      {usual ? list(all.slice(0, usual)) : list(all)}
      {usual > 0 && usual < all.length && <optgroup label="More">{list(all.slice(usual))}</optgroup>}
    </select>
  );
}

function Wait({ link, onWait }: { link: Link; onWait: (n: number) => void }) {
  return (
    <select value={link.wait} aria-label="When it happens" onChange={(e) => onWait(Number(e.target.value))}>
      {[...new Set([...WAITS, link.wait])].sort((a, b) => a - b).map((n) => (
        <option key={n} value={n}>
          {later(n)}
        </option>
      ))}
    </select>
  );
}

export function Problems({ logic, list }: { logic: Logic; list: Problem[] }) {
  if (!list.length) return null;
  return (
    <>
      {list.slice(0, 30).map((w) => (
        <div className="use no" key={idOf(w.link)}>
          <Icon name="warn" />
          <button className="quiet" onClick={() => logic.pick(w.link)}>
            <b>{w.text}</b>
            <small>{w.hint}</small>
          </button>
          {w.fix && <button onClick={() => logic.change(w.link, w.fix!)}>Fix</button>}
        </div>
      ))}
      {list.length > 30 && <p className="muted">And {list.length - 30} more.</p>}
    </>
  );
}

// Sentences

/** "When this button is pressed: the door opens". */
export function SayPanel({ logic, onTry, onPickTool }: { logic: Logic; onTry?: () => void; onPickTool?: () => void }) {
  const { thing, wiring } = logic;
  if (!wiring) return null;
  return (
    <section className="panel grow" aria-label="Make it work">
      <div className="bar title">
        <Icon name="nodes" /> Make it work
        <span className="space" />
        {onTry && (
          <button onClick={onTry} title="See what happens, without the game">
            <Icon name="play" size={12} /> Try it
          </button>
        )}
      </div>
      <div className="easy">{!thing ? <Start logic={logic} /> : plain(thing) ? <MakeIt logic={logic} item={thing} /> : <Sentences key={thing.key} logic={logic} item={thing} onPickTool={onPickTool} />}</div>
    </section>
  );
}

function Start({ logic }: { logic: Logic }) {
  const starts = [...new Set(logic.wiring!.links.map((l) => l.from))].map((k) => logic.wiring!.items.get(k)!);
  return (
    <>
      <strong className="big">Click something in the map</strong>
      <p className="muted">A button, a door, a lamp or a zone. A plain block can become one of those.</p>
      {starts.length > 0 && <strong>Already works</strong>}
      {starts.slice(0, 40).map((i) => (
        <Thing key={i.key} item={i} note={says(logic, i)} onClick={() => logic.select({ keys: [i.key], faces: [] })} />
      ))}
      {starts.length > 40 && <p className="muted">And {starts.length - 40} more.</p>}
      {logic.wrong.length > 0 && <strong>Does not work yet</strong>}
      <Problems logic={logic} list={logic.wrong} />
    </>
  );
}

/** What it sets off, in a few words. */
function says(logic: Logic, item: Item) {
  const w = logic.wiring!;
  const all = w.from(item.key).map((l) => {
    const [to] = w.reached(l);
    return to ? `${called(to)} ${doing(doesWords(to.label, l.does))}` : l.to;
  });
  return all.length > 2 ? `${all.slice(0, 2).join(", ")} and ${all.length - 2} more` : all.join(", ");
}

function Thing({ item, note, onClick }: { item: Item; note: string; onClick: () => void }) {
  return (
    <button className="use" onClick={onClick}>
      <Icon name={kindOf(item.label).icon} />
      <span>
        <b>{item.name || kindOf(item.label).name}</b>
        <small>{note}</small>
      </span>
    </button>
  );
}

function MakeIt({ logic, item }: { logic: Logic; item: Item }) {
  return (
    <>
      <strong className="big">What should this block be?</strong>
      {MAKES.map((m) => (
        <button className="use" key={m.id} onClick={() => logic.make([item.key], m)}>
          <Icon name={m.icon} />
          <span>
            <b>{m.name}</b>
            <small>{m.about}</small>
          </span>
        </button>
      ))}
    </>
  );
}

function Sentences({ logic, item, onPickTool }: { logic: Logic; item: Item; onPickTool?: () => void }) {
  const w = logic.wiring!;
  const mine = w.from(item.key);
  const { all, usual } = logic.whens(item);
  const [chosen, setChosen] = useState("");
  const [more, setMore] = useState(false);
  const usualWhens = all.slice(0, usual).map((c) => c.name);
  const whens = [...new Map([...usualWhens, ...mine.map((l) => l.when)].map((n) => [n.toLowerCase(), n])).values()];
  const own = logic.link?.from === item.key ? logic.link.when : "";
  const when = own || chosen || mine[0]?.when || whens[0] || all.find((c) => !/^OnUser/i.test(c.name))?.name || "";
  const links = mine.filter((l) => l.when.toLowerCase() === when.toLowerCase());
  const wrong = logic.wrong.filter((x) => x.link.from === item.key);
  const into = w.into(item.key).filter((l) => l.from !== item.key);
  const inWords = (n: string) => whenSentence({ ...item, name: "" }, n).replace(/^the (?!map|first)/, "this ");
  const pickWhen = (n: string) => (setChosen(n), logic.close());
  const aiming = logic.aiming?.from === item.key;
  return (
    <>
      {when && (
        <>
          {whens.length > 1 ? (
            <label className="when">
              <strong className="big">When</strong>
              <select value={whens.find((n) => n.toLowerCase() === when.toLowerCase()) ?? when} aria-label="When" onChange={(e) => pickWhen(e.target.value)}>
                {whens.map((n) => (
                  <option key={n} value={n}>
                    {inWords(n)}
                    {mine.some((l) => l.when.toLowerCase() === n.toLowerCase()) ? " •" : ""}
                  </option>
                ))}
              </select>
            </label>
          ) : (
            <strong className="big">When {inWords(when)}</strong>
          )}
          {links.map((l) => (
            <Deed key={idOf(l)} logic={logic} link={l} />
          ))}
          {aiming ? (
            <div className="use at" role="status">
              <Icon name="select" />
              <span>
                <b>Click it in the map</b>
                <small>A door, a lamp, or anything else</small>
              </span>
              <button onClick={logic.stopAiming}>Stop</button>
            </div>
          ) : (
            <button className="primary" onClick={() => (onPickTool?.(), setMore(false), logic.aim(item.key, when))}>
              <Icon name="plus" size={13} /> {links.length ? "Something else happens" : "Pick what happens"}
            </button>
          )}
          <div className="buttons">
            <button onClick={() => logic.addMore(item, when, "sound")}>
              <Icon name="sound" /> Play a sound
            </button>
            <button onClick={() => logic.addMore(item, when, "text")}>
              <Icon name="text" /> Show a text
            </button>
          </div>
          {links.length > 0 && (
            <div className="named">
              <span>This works</span>
              <div className="group" role="group" aria-label="How often">
                <button aria-pressed={links.every((l) => l.times < 0)} onClick={() => logic.often(links, -1)}>
                  Again and again
                </button>
                <button aria-pressed={links.every((l) => l.times === 1)} onClick={() => logic.often(links, 1)}>
                  Only once
                </button>
              </div>
            </div>
          )}
        </>
      )}
      {!when && <strong className="big">{the(item)}</strong>}
      {!when && !into.length && <p className="muted">It waits for something else to set it off. Click a button, a zone or a door, and pick this one there.</p>}
      {into.length > 0 && (
        <>
          <hr />
          <strong>Set off by</strong>
          {into.slice(0, 12).map((l) => (
            <Thing key={idOf(l)} item={w.items.get(l.from)!} note={`${capital(whenWords(l.when))}: ${doing(doesWords(item.label, l.does))}${l.wait ? `, ${later(l.wait)}` : ""}`} onClick={() => logic.pick(l)} />
          ))}
        </>
      )}
      {wrong.length > 0 ? (
        <Problems logic={logic} list={wrong} />
      ) : (
        links.length > 0 && (
          <p className="good">
            <Icon name="ok" /> Everything it needs is in the map
          </p>
        )
      )}
      {!more ? (
        <button className="quiet more" onClick={() => setMore(true)}>
          More about {the(item).toLowerCase()}
        </button>
      ) : (
        <div className="field">
          <span>Name</span>
          <Text value={item.name} label="Name" onDone={(n) => logic.command(rename(w, item, n.trim()))} />
          {all.length > whens.length && (
            <>
              <span>Other moments</span>
              <select value="" aria-label="Other moments" onChange={(e) => pickWhen(e.target.value)}>
                <option value="">Pick one</option>
                {all.filter((c) => !whens.some((n) => n.toLowerCase() === c.name.toLowerCase())).map((c) => (
                  <option key={c.name} value={c.name} title={c.about}>
                    {c.words}
                  </option>
                ))}
              </select>
            </>
          )}
        </div>
      )}
    </>
  );
}

/** One thing that happens. */
function Deed({ logic, link }: { logic: Logic; link: Link }) {
  const w = logic.wiring!;
  const all = w.reached(link);
  const [to] = all;
  const choices = to ? canDo(w, to) : { all: [], usual: 0 };
  const needs = choices.all.find((c) => c.name.toLowerCase() === link.does.toLowerCase())?.value;
  const kind = to?.label.toLowerCase();
  const message = to ? value(to, "message") : "";
  const say = (t: string) => logic.command({ do: "setValues", keys: [to.key], values: [["message", t]] });
  return (
    <div className={`deed ${logic.link && idOf(logic.link) === idOf(link) ? "at" : ""} ${logic.bad.has(idOf(link)) ? "no" : ""}`}>
      <div className="row-of">
        <Icon name={to ? kindOf(to.label).icon : link.to.startsWith("!") ? "player" : "warn"} />
        <button className="quiet" onClick={() => logic.pick(link)} title="Show it in the map">
          <b>{to ? the(to) : /^!(activator|player|pvsplayer)$/i.test(link.to) ? "The player" : link.to || "Nothing"}</b>
          {to?.name && <small>{all.length > 1 ? `${link.to}, ${all.length} of them` : to.name}</small>}
        </button>
        <button className="quiet" aria-label="Remove" title="Remove" onClick={() => logic.drop([link])}>
          <Icon name="close" size={11} />
        </button>
      </div>
      {to ? (
        <Choose choices={choices} now={link.does} label="What it does" words={(c) => doing(c.words)} onPick={(does) => logic.change(link, { does })} />
      ) : (
        <span className="muted">{doesWords("", link.does)}</span>
      )}
      {needs && <Text value={link.value} label="How much" hint="Number or text" onDone={(t) => logic.change(link, { value: t })} />}
      {kind === "ambient_generic" && (
        <select value={message} aria-label="Which sound" onChange={(e) => say(e.target.value)}>
          {!SOUNDS.some(([s]) => s === message) && <option value={message}>{message || "No sound yet"}</option>}
          {SOUNDS.map(([s, name]) => (
            <option key={s} value={s}>
              {name}
            </option>
          ))}
        </select>
      )}
      {kind === "game_text" && <Text value={message} label="Text" hint="What it says" onDone={say} />}
      <div className="row-of">
        <span className="muted">When</span>
        <Wait link={link} onWait={(wait) => logic.change(link, { wait })} />
      </div>
    </div>
  );
}

// The list and one link, for Advanced

function byWhen(links: Link[]): Link[][] {
  const out = new Map<string, Link[]>();
  for (const l of links) out.set(l.when.toLowerCase(), [...(out.get(l.when.toLowerCase()) ?? []), l]);
  return [...out.values()];
}

export function LinksPanel({ logic, onTry }: { logic: Logic; onTry?: () => void }) {
  const { wiring: w, thing, link } = logic;
  if (!w) return null;
  const wrong = logic.wrong;
  const groups = thing ? byWhen(w.from(thing.key)) : [];
  const into = thing ? w.into(thing.key).filter((l) => l.from !== thing.key) : [];
  return (
    <>
      {link && <LinkPanel logic={logic} link={link} />}
      <section className="panel grow" aria-label="Links">
        <div className="bar title">
          <Icon name="nodes" /> Links
          <span className="space" />
          {onTry && (
            <button onClick={onTry} title="See what happens, without the game">
              <Icon name="play" size={12} /> Try it
            </button>
          )}
        </div>
        <div className="easy">
          {!thing && <p className="muted">{w.links.length ? "Click something to see its links, or drag from one thing to another." : "Nothing sets anything off yet. Drag from one thing to another."}</p>}
          {thing && plain(thing) && <MakeIt logic={logic} item={thing} />}
          {groups.map((list) => (
            <div className="links" key={list[0].when}>
              <strong>{capital(whenSentence(thing!, list[0].when))}</strong>
              {list.map((l) => (
                <LinkRow key={idOf(l)} logic={logic} link={l} />
              ))}
            </div>
          ))}
          {thing && !plain(thing) && !groups.length && <p className="muted">{called(thing)} sets nothing off.</p>}
          {thing && !plain(thing) && (
            <div className="links">
              <strong>Comes in</strong>
              {into.length ? into.map((l) => <LinkRow key={idOf(l)} logic={logic} link={l} back />) : <p className="muted">Nothing sets off {called(thing)}.</p>}
            </div>
          )}
          {wrong.length > 0 && (
            <div className="links">
              <strong>
                Problems <span className="muted">{wrong.length}</span>
              </strong>
              <Problems logic={logic} list={wrong} />
            </div>
          )}
        </div>
      </section>
    </>
  );
}

function LinkRow({ logic, link, back }: { logic: Logic; link: Link; back?: boolean }) {
  const w = logic.wiring!;
  const [to] = w.reached(link);
  const from = w.items.get(link.from)!;
  const show = back ? from : to;
  const icon: IconName = show ? kindOf(show.label).icon : link.to.startsWith("!") ? "player" : "warn";
  const does = doing(doesWords(to?.label ?? "", link.does));
  return (
    <div className={`use ${logic.link && idOf(logic.link) === idOf(link) ? "at" : ""} ${logic.bad.has(idOf(link)) ? "no" : ""}`}>
      <Icon name={icon} />
      <button className="quiet" onClick={() => logic.pick(link)}>
        <b>{back ? `${called(from)} ${whenWords(link.when)}` : `${to ? called(to) : link.to} ${does}`}</b>
        <small>
          {back ? `${does}, ` : ""}
          {link.wait ? `after ${seconds(link.wait)}` : "right away"}
          {link.times > 0 ? `, ${link.times === 1 ? "only once" : `${link.times} times`}` : ""}
        </small>
      </button>
      <button className="quiet" aria-label="Remove link" title="Remove link" onClick={() => logic.drop([link])}>
        <Icon name="close" size={11} />
      </button>
    </div>
  );
}

const NAMED = "By name: ";

/** Everything about one link. */
function LinkPanel({ logic, link }: { logic: Logic; link: Link }) {
  const w = logic.wiring!;
  const from = w.items.get(link.from)!;
  const reached = w.reached(link);
  const [to] = reached;
  const all = [...w.items.values()];
  const named = (i: Item) => `${i.name || `#${i.id}`} (${i.label})`;
  // Thousands of props that do nothing would only be in the way.
  const starts = all.filter((i) => i.key === from.key || i.name || w.from(i.key).length).sort((a, b) => named(a).localeCompare(named(b)));
  const ends = [...new Set(all.map((i) => i.name).filter(Boolean))].sort();
  const self = /^!self$/i.test(link.to);
  return (
    <section className="panel" style={{ flex: "none", maxHeight: "62%" }} aria-label="Link">
      <div className="bar title">
        <Icon name="nodes" /> Link
        <span className="space" />
        <button className="quiet" aria-label="Close link" onClick={() => logic.pick(null)}>
          <Icon name="close" size={11} />
        </button>
      </div>
      <div className="props">
        <h2>
          When {whenSentence(from, link.when)}, {to ? called(to) : link.to || "nothing"} {doing(doesWords(to?.label ?? "", link.does))}
        </h2>
        <div className="field">
          <span>From</span>
          <select value={link.from} aria-label="From" onChange={(e) => logic.change(link, { from: Number(e.target.value) })}>
            {starts.map((i) => (
              <option key={i.key} value={i.key}>
                {named(i)}
              </option>
            ))}
          </select>
          <span>When</span>
          <Choose choices={logic.whens(from)} now={link.when} label="When" words={(c) => c.words} onPick={(when) => logic.change(link, { when })} />
          <span>To</span>
          <select
            value={self ? "!self" : link.to}
            aria-label="To"
            onChange={(e) => {
              const [first] = w.named(e.target.value);
              // Another kind of thing may not know what the first one could do.
              if (first && first.label !== to?.label) logic.command(aimLink(w, link, first));
              else logic.change(link, { to: e.target.value });
            }}
          >
            {!self && !ends.includes(link.to) && <option value={link.to}>{link.to ? `${NAMED}${link.to}` : "Pick one"}</option>}
            <option value="!self">itself</option>
            <option value="!activator">who set it off (player)</option>
            {ends.map((n) => {
              const list = w.named(n);
              return (
                <option key={n} value={n}>
                  {n} ({list.length > 1 ? `${list.length} things` : list[0].label})
                </option>
              );
            })}
          </select>
          <span>Do</span>
          {to ? <Choose choices={canDo(w, to)} now={link.does} label="Do" words={(c) => c.words} onPick={(does) => logic.change(link, { does })} /> : <Text value={link.does} label="Do" onDone={(does) => logic.change(link, { does })} />}
          <span>Extra value</span>
          <Text value={link.value} label="Extra value" onDone={(t) => logic.change(link, { value: t })} />
          <span>Wait, seconds</span>
          <Text value={String(link.wait)} label="Wait in seconds" onDone={(t) => Number(t) >= 0 && t.trim() !== "" && logic.change(link, { wait: Number(t) })} />
          <span>How often</span>
          <select value={link.times} aria-label="How often" onChange={(e) => logic.change(link, { times: Number(e.target.value) })}>
            <option value={-1}>every time</option>
            {[...new Set([1, 2, 3, 5, 10, link.times])].filter((n) => n > 0).sort((a, b) => a - b).map((n) => (
              <option key={n} value={n}>
                {n === 1 ? "only once" : `${n} times`}
              </option>
            ))}
          </select>
        </div>
        {reached.length > 1 && <p className="muted">Reaches {reached.length} things with this name.</p>}
        <p className="muted">
          In GMod: {[link.when, link.to, link.does, link.value, link.wait || ""].filter((t) => t !== "").join(", ")}
        </p>
        <Problems logic={logic} list={logic.wrong.filter((x) => idOf(x.link) === idOf(link))} />
      </div>
    </section>
  );
}

// The menu after you drag from one thing to another

export function LinkMenu({ logic }: { logic: Logic }) {
  const box = useRef<HTMLDivElement>(null);
  const [more, setMore] = useState(false);
  const { asking, wiring: w } = logic;
  useAway(box, ".nothing", logic.close);
  useEffect(() => setMore(false), [asking]);
  useEffect(() => {
    box.current?.querySelector("button")?.focus({ preventScroll: true });
  }, [asking]);
  if (!asking || !w) return null;
  const at = { position: "fixed" as const, left: `min(${Math.round(asking.x + 10)}px, 100vw - 246px)`, top: `min(${Math.round(asking.y)}px, 100vh - 320px)` };
  if (asking.ask === "make")
    return (
      <div className="act-menu" role="menu" aria-label="What should this block be?" style={at} ref={box}>
        <strong>What should this block be?</strong>
        {MAKES.map((m) => (
          <button key={m.id} role="menuitem" title={m.about} onClick={() => logic.make([asking.key], m)}>
            <Icon name={m.icon} /> {m.name}
          </button>
        ))}
        <p className="muted">Then drag again to link it.</p>
      </div>
    );
  const to = w.items.get(asking.to);
  if (!to || !w.items.has(asking.from)) return null;
  const { all, usual } = canDo(w, to);
  const first = Math.min(6, usual || 6);
  return (
    <div className="act-menu" role="menu" aria-label={`${the(to)} should`} style={at} ref={box}>
      <strong>{the(to)} should</strong>
      <div>
        {(more ? all : all.slice(0, first)).map((c) => (
          <button key={c.name} role="menuitem" title={c.about} onClick={() => logic.add(asking.from, asking.when, to, c.name)}>
            {c.words} <small>{c.name}</small>
          </button>
        ))}
        {!more && all.length > first && (
          <button className="muted" onClick={() => setMore(true)}>
            {all.length - first} more
          </button>
        )}
      </div>
    </div>
  );
}
