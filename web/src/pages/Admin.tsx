import { useCallback, useEffect, useState } from "react";
import { Link } from "react-router";
import { get, messageOf, photoUrl, post, remove } from "../api";
import { whenText } from "../time";

type Case = {
  person: { id: string; name: string; age: number; city: string; bio: string; photos: string[] };
  reports: { reason: string; note: string; at: string; reporter: string | null; reporter_name: string | null }[];
  messages: { to: string; body: string; at: string }[];
};
type Suspended = { id: string; name: string; age: number; city: string; reason: string; at: string };

/** Reports to review. Only admins see this page. */
export function Admin() {
  const [tab, setTab] = useState<"reports" | "suspended">("reports");
  const [cases, setCases] = useState<Case[]>();
  const [suspended, setSuspended] = useState<Suspended[]>();
  const [error, setError] = useState("");
  const reload = useCallback(() => {
    get<Case[]>("/admin/reports").then(setCases).catch((e) => setError(messageOf(e)));
    get<Suspended[]>("/admin/suspended").then(setSuspended).catch((e) => setError(messageOf(e)));
  }, []);
  useEffect(reload, [reload]);

  return (
    <main className="wrap admin">
      <title>Admin | Charmed</title>
      <h1>Admin</h1>
      <div className="tabs" role="group" aria-label="Show">
        <button type="button" aria-pressed={tab === "reports"} onClick={() => setTab("reports")}>
          {cases?.length ? `Reports (${cases.length})` : "Reports"}
        </button>
        <button type="button" aria-pressed={tab === "suspended"} onClick={() => setTab("suspended")}>Suspended</button>
      </div>
      {error && <p className="problem" role="alert">{error}</p>}
      {tab === "reports" ? (
        <>
          {cases?.length === 0 && <p className="hint">No reports to review.</p>}
          {cases?.map((c) => <CaseCard key={c.person.id} c={c} onDone={reload} />)}
        </>
      ) : (
        <>
          {suspended?.length === 0 && <p className="hint">Nobody is suspended.</p>}
          <ul className="suspended">
            {suspended?.map((s) => <SuspendedRow key={s.id} s={s} onDone={reload} />)}
          </ul>
        </>
      )}
    </main>
  );
}

function CaseCard({ c, onDone }: { c: Case; onDone: () => void }) {
  const { person: p } = c;
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function act(action: () => Promise<unknown>) {
    setBusy(true);
    setError("");
    try {
      await action();
      onDone();
    } catch (e) {
      setError(messageOf(e));
    } finally {
      setBusy(false);
    }
  }
  const decide = (kind: "resolve" | "suspend", text: string) => act(() => post(`/admin/people/${p.id}/${kind}`, { note: text }));

  return (
    <section className="case" aria-label={`Reports about ${p.name}`}>
      <div className="who">
        <h2>{p.name}, {p.age}</h2>
        <p className="small">{p.city} · <Link to={`/people/${p.id}`}>Profile</Link></p>
        {p.bio && <p className="quoted">{p.bio}</p>}
        {p.photos.length > 0 && (
          <ul className="shots">
            {p.photos.map((id, i) => (
              <li key={id}>
                <a href={photoUrl(id, "large")} target="_blank" rel="noreferrer"><img src={photoUrl(id, "small")} alt={`${p.name}'s photo ${i + 1}`} /></a>
                <button type="button" className="secondary" disabled={busy}
                  onClick={() => window.confirm(`Delete ${p.name}'s photo ${i + 1} for good?`) && act(() => remove(`/admin/photos/${id}`))}>Remove</button>
              </li>
            ))}
          </ul>
        )}
      </div>
      <div className="what">
        <h3>{c.reports.length === 1 ? "1 report" : `${c.reports.length} reports`}</h3>
        <ul>
          {c.reports.map((r, i) => (
            <li key={i}>
              <b>{r.reason}</b> <span className="small">from {r.reporter_name ?? "someone who has left"}, {whenText(r.at)}</span>
              {r.note && <p className="quoted">{r.note}</p>}
            </li>
          ))}
        </ul>
        {c.messages.length > 0 && (
          <>
            <h3>What {p.name} wrote to them</h3>
            <ul>
              {c.messages.map((m, i) => (
                <li key={i}><span className="small">To {m.to}, {whenText(m.at)}</span><p className="quoted">{m.body}</p></li>
              ))}
            </ul>
          </>
        )}
        <label>Note
          <input value={note} maxLength={200} placeholder="What you found, or why you're suspending" onChange={(e) => setNote(e.target.value)} />
        </label>
        {error && <p className="problem" role="alert">{error}</p>}
        <div className="actions">
          <button type="button" className="secondary" disabled={busy} onClick={() => decide("resolve", note.trim() || "No problem found")}>
            Close reports
          </button>
          <button type="button" className="primary" disabled={busy || !note.trim()}
            onClick={() => window.confirm(`Suspend ${p.name}? They'll be logged out and hidden from everyone.`) && decide("suspend", note)}>
            Suspend {p.name}
          </button>
        </div>
        <p className="small">Suspending needs a note. Closing without one records "No problem found".</p>
      </div>
    </section>
  );
}

function SuspendedRow({ s, onDone }: { s: Suspended; onDone: () => void }) {
  const [error, setError] = useState("");
  return (
    <li>
      <div>
        <b>{s.name}, {s.age}</b> <span className="small">{s.city}, suspended {whenText(s.at)}</span>
        <p>{s.reason}</p>
        {error && <p className="problem" role="alert">{error}</p>}
      </div>
      <button type="button" className="secondary"
        onClick={() => window.confirm(`Let ${s.name} back in?`) && post(`/admin/people/${s.id}/unsuspend`).then(onDone, (e) => setError(messageOf(e)))}>
        Undo
      </button>
    </li>
  );
}
