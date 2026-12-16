import { type InputHTMLAttributes, useEffect, useRef, useState } from "react";
import { Link, useLocation, useNavigationType, useSearchParams } from "react-router";
import { ApiError, get, type Kind, type Me, messageOf, type Profile, photoUrl } from "../api";
import { GENDER_NAMES, GENDERS, GOALS, OF_A_KIND, PLATFORMS, TITLES } from "../options";
import { goalText, KINDS, list, shortText, themeOf } from "../profile";
import { apiQuery, distanceText, filterCount, peopleCount, showOf, UP_TO, usualShow } from "../search";
import { useMe, useSession } from "../session";

export function People() {
  const me = useMe();
  const [filters, setFilters] = useSearchParams();
  const [open, setOpen] = useState(false);
  const { found, busy, error, more } = useSearch(apiQuery(filters, me), me.id);
  const active = filterCount(filters, me);
  const note: string | undefined = useLocation().state?.note;

  const change = (edit: (next: URLSearchParams) => void) =>
    setFilters((now) => { const next = new URLSearchParams(now); edit(next); return next; }, { replace: true, preventScrollReset: true });
  const set = (name: string, value: string) => change((next) => (value ? next.set(name, value) : next.delete(name)));
  const value = (name: string) => filters.get(name) ?? "";

  const show = showOf(filters, me);
  const usual = usualShow(me);
  return (
    <main className="people">
      <title>People | Charmed</title>
      <section className="search" role="search">
        <div className="wrap">
          <h1>Find your player two</h1>
          <div className="bar">
            <Typed type="search" aria-label="Search by name, place, game, sport or hobby" placeholder="Name, place, game or hobby" maxLength={100}
              value={value("q")} onType={(q) => set("q", q)} />
            <button type="button" className="toggle" aria-expanded={open} onClick={() => setOpen(!open)}>{active ? `Filters (${active})` : "Filters"}</button>
            <div className={open ? "filters open" : "filters"}>
              <label>Show
                <select value={show} onChange={(e) => set("show", e.target.value)}>
                  <option value="any">Everyone</option>
                  {usual.includes(",") && <option value={usual}>{list(usual.split(",").map((g) => GENDER_NAMES[g] ?? g))}</option>}
                  {GENDERS.map((g) => <option key={g} value={g}>{GENDER_NAMES[g]}</option>)}
                </select>
              </label>
              {me.city && (
                <label>Within
                  <select value={value("within")} onChange={(e) => set("within", e.target.value)}>
                    <option value="">Anywhere</option>
                    {[25, 50, 100, 500].map((m) => <option key={m} value={m}>{m} miles</option>)}
                  </select>
                </label>
              )}
              <label>Plays on
                <select value={value("on")} onChange={(e) => set("on", e.target.value)}>
                  <option value="">Anything</option>
                  {PLATFORMS.map((p) => <option key={p}>{p}</option>)}
                </select>
              </label>
              <label>Messages
                <select value={value("messages")} onChange={(e) => set("messages", e.target.value)}>
                  <option value="">All</option>
                  <option value="none">No messages</option>
                  <option value="inbox">Inbox</option>
                  <option value="requests">Requests</option>
                </select>
              </label>
              <div className="ages">Age
                <Typed inputMode="numeric" maxLength={2} aria-label="Youngest age" placeholder="18" value={value("min")} onType={(v) => set("min", v)} />
                to
                <Typed inputMode="numeric" maxLength={2} aria-label="Oldest age" placeholder="99" value={value("max")} onType={(v) => set("max", v)} />
              </div>
            </div>
          </div>
          <div className={open ? "filters open" : "filters"}>
            <div className="chips" role="group" aria-label="Looking for">
              <b>Looking for</b>
              {["", ...GOALS].map((g) => (
                <button type="button" key={g} className="chip" aria-pressed={value("for") === g} onClick={() => set("for", g)}>{g || "Anything"}</button>
              ))}
            </div>
            <Loves me={me} picked={filters.getAll("shelf")} onPick={(items) => change((next) => { next.delete("shelf"); for (const item of items) next.append("shelf", item); })} />
          </div>
        </div>
      </section>
      <div className="wrap results" aria-busy={busy}>
        {note && <p className="hint" role="status">{note}</p>}
        {!me.city && <p className="hint">Nobody can see you yet. <Link to="/me/edit">Set up your profile</Link></p>}
        {error && <p className="problem" role="alert">{error}</p>}
        <h2 aria-live="polite">{found && found.total > 0 && peopleCount(found.total)}</h2>
        {found?.total === 0 && (active || value("q") ? (
          <div className="nobody">
            <h3>Nobody matches all of that yet</h3>
            <p>{value("within") ? "Try searching anywhere. Plenty of people here are happy to play online first." : "Try fewer filters."}</p>
            <button type="button" className="primary" onClick={() => setFilters({ show: "any" }, { replace: true })}>Clear filters</button>
          </div>
        ) : <p>Nobody else is here yet.</p>)}
        <ul>{found?.people.map((p) => <Card key={p.id} p={p} me={me} />)}</ul>
        {found && found.people.length < found.total && <button type="button" className="secondary" disabled={busy} onClick={more}>Show more</button>}
        {found && found.people.length >= UP_TO && <p className="hint">That's the nearest {UP_TO.toLocaleString("en-US")} people. Add a filter to see others.</p>}
      </div>
    </main>
  );
}

/** Finds people by what's on their shelf: what's on yours of the kind you choose, or suggestions if there's nothing. */
function Loves({ me, picked, onPick }: { me: Me; picked: string[]; onPick: (items: string[]) => void }) {
  const [kind, setKind] = useState<Kind>("games");
  const mine = me.shelf[kind].length ? me.shelf[kind] : TITLES[kind].slice(0, OF_A_KIND);
  // What's picked stays in view, whichever kind is chosen.
  const items = [...new Set([...picked, ...mine.map((title) => `${kind}:${title}`)])];
  return (
    <div className="chips" role="group" aria-label="Loves">
      <label className="kind">Loves
        <select value={kind} onChange={(e) => setKind(e.target.value as Kind)}>
          {KINDS.map((k) => <option key={k.id} value={k.id}>{k.label}</option>)}
        </select>
      </label>
      {items.map((item) => {
        const on = picked.includes(item);
        return (
          <button type="button" key={item} className="chip" aria-pressed={on}
            onClick={() => onPick(on ? picked.filter((p) => p !== item) : [...picked, item])}>{item.slice(item.indexOf(":") + 1)}</button>
        );
      })}
    </div>
  );
}

function Card({ p, me }: { p: Profile; me: Me }) {
  const theme = themeOf(p.theme);
  return (
    <li>
      <Link to={`/people/${p.id}`} state={{ fromSearch: true }}>
        <span className="photo" style={{ background: theme.band, color: theme.onBand }} aria-hidden="true">
          {p.photos[0] ? <img src={photoUrl(p.photos[0], "small")} alt="" loading="lazy" /> : p.name[0]}
        </span>
        <b>{p.name}, {p.age}</b>
        <span className="soft">{[p.city, distanceText(p.miles).replace("miles", "mi")].filter(Boolean).join(", ")}</span>
        <span className="goal">{goalText(p)}</span>
        <span>{shortText(p, me)}</span>
      </Link>
    </li>
  );
}

/** A text box that passes on what you type once you pause, and follows its value when that changes elsewhere. */
function Typed({ value, onType, ...props }: { value: string; onType: (v: string) => void } & InputHTMLAttributes<HTMLInputElement>) {
  const [text, setText] = useState(value);
  const sent = useRef(value);
  useEffect(() => {
    if (value === sent.current) return;
    sent.current = value;
    setText(value);
  }, [value]);
  useEffect(() => {
    if (text === sent.current) return;
    const timer = setTimeout(() => { sent.current = text; onType(text); }, 300);
    return () => clearTimeout(timer);
  }, [text, onType]);
  return <input {...props} value={text} onChange={(e) => setText(e.target.value)} />;
}

type Found = { total: number; people: Profile[] };

/** The last search, so going back from a profile shows the same people in the same place. */
let last: { key: string; found: Found } | undefined;

function useSearch(query: string, myId: string) {
  const { clear } = useSession();
  const goingBack = useNavigationType() === "POP";
  const key = `${myId} ${query}`;
  // The previous people stay on screen until the new ones arrive.
  const [state, setState] = useState(() => (goingBack && last?.key === key ? last : undefined));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const loading = useRef<AbortController>(null);

  function load(before: Profile[]) {
    loading.current?.abort();
    const abort = (loading.current = new AbortController());
    setBusy(true);
    setError("");
    get<Found>(`/people?${query}${query && before.length ? "&" : ""}${before.length ? `from=${before.length}` : ""}`, abort.signal)
      .then(({ total, people }) => {
        // Someone may have joined since the last page, which moves everyone along.
        const all = [...before, ...people.filter((p) => !before.some((b) => b.id === p.id))];
        last = { key, found: { total: people.length ? total : all.length, people: all } };
        setState(last);
        setBusy(false);
      })
      .catch((e) => {
        if (abort.signal.aborted) return;
        if (e instanceof ApiError && e.code === "logged_out") return clear();
        setError(messageOf(e));
        setBusy(false);
      });
  }
  useEffect(() => {
    if (state?.key !== key) load([]);
    else setBusy(false); // Back to the search on screen before another one finished.
    return () => loading.current?.abort();
    // Only a different search starts over.
  }, [key]);

  return { found: state?.found, busy, error, more: () => load(state?.found.people ?? []) };
}
