import { type ReactNode, useEffect, useRef, useState } from "react";
import { useBlocker, useNavigate } from "react-router";
import { ApiError, get, type Kind, type Me, messageOf, photoUrl, post, put, remove } from "../api";
import { DRINKING, GENDER_NAMES, GENDERS, GOALS, HOBBIES, KIDS, MAX_HOBBIES, MAX_PHOTOS, PETS, PLATFORMS, SHELF_LIMIT, TITLES } from "../options";
import { KINDS, spines, themeOf } from "../profile";
import { useMe, useSession } from "../session";
import { shrink } from "../shrink";
import themes from "../themes.json";
import { ProfileView, themeColors } from "./ProfilePage";

/** What the Save button saves. Photos are separate: they're saved as soon as you add them. */
type Draft = Omit<Me, "id" | "age" | "miles" | "photos">;
const draftOf = ({ id: _, age: __, miles: ___, photos: ____, ...draft }: Me): Draft => draft;

export function EditProfile() {
  const me = useMe();
  const { refresh } = useSession();
  const navigate = useNavigate();
  const [draft, setDraft] = useState(() => draftOf(me));
  const [isNew] = useState(!me.city);
  const [preview, setPreview] = useState(false);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ text: string; problem?: boolean }>();
  const unsaved = JSON.stringify(draft) !== JSON.stringify(draftOf(me));
  const saved = useRef(false);

  const change = (part: Partial<Draft>) => {
    setDraft((d) => ({ ...d, ...part }));
    setNote(undefined);
  };
  useWarnBeforeLeaving(unsaved, saved);

  async function save() {
    setBusy(true);
    try {
      await put("/me", draft);
      const now = await refresh();
      if (!now) return;
      if (isNew) {
        saved.current = true;
        navigate("/");
        return;
      }
      setDraft(draftOf(now));
      setNote({ text: "Profile saved." });
    } catch (e) {
      setNote({ text: messageOf(e), problem: true });
    } finally {
      setBusy(false);
    }
  }

  const bar = (
    <div className="savebar">
      <div className="wrap">
        <p role="status" className={note?.problem ? "problem" : ""}>{note?.text ?? (unsaved && !isNew ? "You have unsaved changes." : "")}</p>
        <button className="secondary" onClick={() => { setPreview(!preview); window.scrollTo(0, 0); }}>{preview ? "Keep editing" : "Preview"}</button>
        <button className="primary" disabled={busy} onClick={save}>{busy ? "Saving…" : isNew ? "Save and see people" : "Save"}</button>
      </div>
    </div>
  );

  if (preview) {
    return (
      <>
        <ProfileView p={{ ...me, ...draft }} above="How others will see you" />
        {bar}
      </>
    );
  }
  return (
    <>
      <main className="edit">
        <title>Edit profile | Charmed</title>
        <div className="heading" style={themeColors(draft.theme)}>
          <div className="wrap">
            <h1>{isNew ? `Hi ${me.name}, let's set up your profile` : "Edit profile"}</h1>
            <p>{isNew ? "Only your city and what you're looking for are required. You can change everything later." : "This is what people see when they find you."}</p>
          </div>
        </div>
        <div className="wrap two">
          <div>
            <PhotoEditor />
            <Section title="About you">
              <div className="row">
                <label>First name<input value={draft.name} maxLength={40} autoComplete="given-name" onChange={(e) => change({ name: e.target.value })} /></label>
                <Select label="I am a" blank="Prefer not to say" options={GENDERS} value={draft.gender} onChange={(gender) => change({ gender })} />
              </div>
              <CityPicker value={draft.city} onChange={(city) => change({ city })} />
              <label>Bio
                <textarea rows={5} maxLength={1000} value={draft.bio} placeholder="What are you playing, and what would you like someone to ask you about?" onChange={(e) => change({ bio: e.target.value })} />
              </label>
              <div className="row">
                <Select label="Pets" options={PETS} value={draft.pets} onChange={(pets) => change({ pets })} />
                <Select label="Kids" options={KIDS} value={draft.kids} onChange={(kids) => change({ kids })} />
                <Select label="Drinking" options={DRINKING} value={draft.drinking} onChange={(drinking) => change({ drinking })} />
              </div>
            </Section>
            <Section title="Looking for">
              <Choices label="Looking for" options={GOALS} value={draft.looking_for} onChange={(looking_for) => change({ looking_for })} />
              <h3>Interested in</h3>
              <Choices label="Interested in" options={GENDERS} names={GENDER_NAMES} value={draft.interested_in} onChange={(interested_in) => change({ interested_in })} />
              <p className="small">Only you can see who you're interested in.</p>
            </Section>
            <HobbyEditor value={draft.hobbies} onChange={(hobbies) => change({ hobbies })} />
          </div>
          <div>
            <ShelfEditor shelf={draft.shelf} theme={draft.theme} onChange={(shelf) => change({ shelf })} />
            <Section title="You play on">
              <Choices label="You play on" options={PLATFORMS} value={draft.platforms} onChange={(platforms) => change({ platforms })} />
            </Section>
            <ThemePicker value={draft.theme} onChange={(theme) => change({ theme })} />
          </div>
        </div>
      </main>
      {bar}
    </>
  );
}

function useWarnBeforeLeaving(unsaved: boolean, saved: { current: boolean }) {
  const blocker = useBlocker(({ currentLocation, nextLocation }) => unsaved && !saved.current && currentLocation.pathname !== nextLocation.pathname);
  useEffect(() => {
    if (blocker.state !== "blocked") return;
    if (window.confirm("Leave without saving your changes?")) blocker.proceed();
    else blocker.reset();
  }, [blocker]);
  useEffect(() => {
    if (!unsaved) return;
    const warn = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [unsaved]);
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2>{title}</h2>
      {children}
    </section>
  );
}

function CityPicker({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [places, setPlaces] = useState<string[]>([]);
  const [typed, setTyped] = useState("");
  useEffect(() => {
    if (typed.trim().length < 2) return setPlaces([]);
    const abort = new AbortController();
    const timer = setTimeout(() => {
      get<string[]>(`/places?q=${encodeURIComponent(typed)}`, abort.signal).then(setPlaces).catch(() => {}); // Saving explains any problem.
    }, 150);
    return () => { clearTimeout(timer); abort.abort(); };
  }, [typed]);
  return (
    <div>
      <label>City
        <input value={value} maxLength={80} placeholder="Start typing, then pick yours" autoComplete="off" onChange={(e) => { onChange(e.target.value); setTyped(e.target.value); }} />
      </label>
      <div className="chips places" role="group" aria-label="Matching cities">
        {typed && places.map((p) => <Chip key={p} on={false} onClick={() => { onChange(p); setTyped(""); }}>{p}</Chip>)}
      </div>
      <p className="small">People see your city and roughly how far away it is, never where you are.</p>
    </div>
  );
}

function Select({ label, options, value, onChange, blank = "Prefer not to say" }: {
  label: string; options: string[]; value: string | null; onChange: (v: string | null) => void; blank?: string;
}) {
  return (
    <label>{label}
      <select value={value ?? ""} onChange={(e) => onChange(e.target.value || null)}>
        <option value="">{blank}</option>
        {options.map((o) => <option key={o}>{o}</option>)}
      </select>
    </label>
  );
}

function Chip({ on, onClick, children }: { on: boolean; onClick: () => void; children: ReactNode }) {
  return <button type="button" className="chip" aria-pressed={on} onClick={onClick}>{children}</button>;
}

/** Pick any number from a fixed list. Keeps the list's order, as the API does. */
function Choices({ label, options, value, onChange, names = {} }: {
  label: string; options: string[]; value: string[]; onChange: (v: string[]) => void; names?: Record<string, string>;
}) {
  return (
    <div className="chips" role="group" aria-label={label}>
      {options.map((o) => {
        const on = value.includes(o);
        return <Chip key={o} on={on} onClick={() => onChange(options.filter((x) => (x === o ? !on : value.includes(x))))}>{names[o] ?? o}</Chip>;
      })}
    </div>
  );
}

const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

function HobbyEditor({ value, onChange }: { value: string[]; onChange: (v: string[]) => void }) {
  const [text, setText] = useState("");
  const full = value.length >= MAX_HOBBIES;
  function add() {
    const hobby = text.trim();
    // Typing one that's in the list picks it, with the list's spelling.
    if (hobby && !full && !value.some((v) => same(v, hobby))) onChange([...value, HOBBIES.find((h) => same(h, hobby)) ?? hobby]);
    setText("");
  }
  return (
    <Section title="Hobbies">
      <div className="chips" role="group" aria-label="Hobbies">
        {[...HOBBIES, ...value.filter((v) => !HOBBIES.includes(v))].map((h) => {
          const on = value.includes(h);
          return <Chip key={h} on={on} onClick={() => (on ? onChange(value.filter((v) => v !== h)) : !full && onChange([...value, h]))}>{h}</Chip>;
        })}
      </div>
      {full ? <p className="hint">That's all {MAX_HOBBIES}. Tap one to swap it.</p> : (
        <form className="add" onSubmit={(e) => { e.preventDefault(); add(); }}>
          <input aria-label="Add your own hobby" placeholder="Add your own" maxLength={24} value={text} onChange={(e) => setText(e.target.value)} />
          <button className="secondary" disabled={!text.trim()}>Add</button>
        </form>
      )}
    </Section>
  );
}

function ShelfEditor({ shelf, theme, onChange }: { shelf: Me["shelf"]; theme: string; onChange: (v: Me["shelf"]) => void }) {
  const [kind, setKind] = useState<Kind>("games");
  const [text, setText] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const one = { games: "game", movies: "movie", shows: "TV show", books: "book" };
  const mine = shelf[kind];
  const limit = SHELF_LIMIT[kind];
  const query = text.trim();
  const matches = TITLES[kind].filter((t) => !mine.includes(t) && t.toLowerCase().includes(query.toLowerCase())).slice(0, 8);
  const canAddOwn = query && ![...TITLES[kind], ...mine].some((t) => same(t, query));

  const choose = (k: Kind) => { setKind(k); setText(""); };
  function add(title: string) {
    if (mine.length < limit) onChange({ ...shelf, [kind]: [...mine, title] });
    setText("");
    input.current?.focus();
  }
  return (
    <Section title="Your shelf">
      <div className="shelfbox" style={themeColors(theme)}>
        <div className="shelf">
          {KINDS.map((k, i) => {
            const before = KINDS.slice(0, i).reduce((n, x) => n + shelf[x.id].length, 0);
            const empty = SHELF_LIMIT[k.id] - shelf[k.id].length;
            return (
              <div key={k.id}>
                <ul aria-label={k.label}>
                  {spines(shelf[k.id], k.height, themeOf(theme), before).map((s) => (
                    <li key={s.title}>
                      <button type="button" className="spine" aria-label={`Take ${s.title} off your shelf`} style={{ height: s.height, background: s.bg, color: s.fg, fontSize: s.size }}
                        onClick={() => onChange({ ...shelf, [k.id]: shelf[k.id].filter((t) => t !== s.title) })}>{s.title}</button>
                    </li>
                  ))}
                  {Array.from({ length: empty }, (_, n) => (
                    <li key={n}>
                      <button type="button" className="spine empty" aria-label={`Empty spot: add a ${one[k.id]}`} style={{ height: k.height - 14 }}
                        onClick={() => { choose(k.id); requestAnimationFrame(() => input.current?.focus()); }} />
                    </li>
                  ))}
                </ul>
                <span>{k.label}, {shelf[k.id].length} of {SHELF_LIMIT[k.id]}</span>
              </div>
            );
          })}
        </div>
      </div>
      <p className="small">Tap something to take it off, or an empty spot to fill it.</p>
      <div className="chips" role="group" aria-label="Add to">
        {KINDS.map((k) => <Chip key={k.id} on={k.id === kind} onClick={() => choose(k.id)}>{k.label}</Chip>)}
      </div>
      {mine.length >= limit ? <p className="hint">That's all {limit}. Take one off to swap it.</p> : (
        <>
          <form className="add" onSubmit={(e) => { e.preventDefault(); const first = matches[0] ?? (canAddOwn ? query : ""); if (query && first) add(first); }}>
            <input ref={input} aria-label={`Find a ${one[kind]} to add`} placeholder={`Find a ${one[kind]} to add`} maxLength={26} value={text} onChange={(e) => setText(e.target.value)} />
          </form>
          <div className="chips">
            {matches.map((t) => <Chip key={t} on={false} onClick={() => add(t)}>{t}</Chip>)}
            {canAddOwn && <button type="button" className="chip own" onClick={() => add(query)}>Add “{query}”</button>}
          </div>
        </>
      )}
    </Section>
  );
}

function ThemePicker({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [mode, setMode] = useState("All");
  return (
    <section>
      <div className="split">
        <h2>Profile theme</h2>
        <div className="chips" role="group" aria-label="Show">
          {["All", "Light", "Dark"].map((m) => <Chip key={m} on={m === mode} onClick={() => setMode(m)}>{m}</Chip>)}
        </div>
      </div>
      <p className="small">Your whole profile page wears it. Now: <b>{themeOf(value).name}</b></p>
      <div className="themes" role="group" aria-label="Themes">
        {themes.filter((t) => mode === "All" || t.mode === mode).map((t) => (
          <button type="button" key={t.name} aria-pressed={t.name === value} style={themeColors(t.name)} onClick={() => onChange(t.name)}>
            <b>{t.name}</b>
            <span aria-hidden="true">{t.spines.map(([bg], i) => <i key={i} style={{ background: bg, height: [26, 20, 30, 23, 28, 19, 25][i % 7] }} />)}</span>
          </button>
        ))}
      </div>
    </section>
  );
}

function PhotoEditor() {
  const { photos } = useMe();
  const { refresh } = useSession();
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");

  async function run(label: string, action: () => Promise<void>) {
    setBusy(label);
    setError("");
    try {
      await action();
    } catch (e) {
      setError(messageOf(e));
    }
    await refresh().catch(() => {});
    setBusy("");
  }
  const add = (files: File[]) =>
    run("Adding…", async () => {
      const room = files.slice(0, MAX_PHOTOS - photos.length);
      for (const [i, file] of room.entries()) {
        if (room.length > 1) setBusy(`Adding ${i + 1} of ${room.length}…`);
        const photo = await shrink(file);
        if (photo.size > 10 * 1024 * 1024) throw new ApiError("too_large", "That photo is over 10 MB. Try a smaller copy of it.");
        await post("/me/photos", photo);
        await refresh();
      }
    });

  return (
    <Section title="Photos">
      <div className="photos" aria-busy={!!busy}>
        {photos.map((id, i) => (
          <div key={id}>
            <button type="button" className="pick" disabled={!!busy} aria-label={i ? `Make photo ${i + 1} your main photo` : "Your main photo"}
              onClick={() => i && run("Saving…", () => put("/me/photos", [id, ...photos.filter((p) => p !== id)]))}>
              <img src={photoUrl(id, i ? "small" : "large")} alt="" />
            </button>
            <button type="button" className="x" disabled={!!busy} aria-label={`Remove photo ${i + 1}`}
              onClick={() => window.confirm("Remove this photo? It will be deleted for good.") && run("Removing…", () => remove(`/me/photos/${id}`))}>
              <svg viewBox="0 0 18 18" width="18" height="18" aria-hidden="true"><path d="M4 4 14 14M14 4 4 14" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" /></svg>
            </button>
            {i === 0 && <span>Main photo</span>}
          </div>
        ))}
        {Array.from({ length: MAX_PHOTOS - photos.length }, (_, n) => (
          <label key={n} className="slot">
            {n === 0 && busy ? busy : <><b aria-hidden="true">+</b>Add</>}
            {/* Naming these types makes iPhones convert their own format to JPEG. */}
            <input type="file" accept="image/jpeg,image/png,image/webp" multiple disabled={!!busy} aria-label="Add photos"
              onChange={(e) => { const files = [...(e.target.files ?? [])]; e.target.value = ""; if (files.length) add(files); }} />
          </label>
        ))}
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
      <p className="small">Tap a photo to make it your main one. Photos are saved right away, and we remove the location data that phones hide inside them.</p>
    </Section>
  );
}
