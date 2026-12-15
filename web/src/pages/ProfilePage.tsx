import { type CSSProperties, type ReactNode, useState } from "react";
import { Link, useLocation, useNavigate, useParams } from "react-router";
import { LogOut } from "../App";
import { messageOf, post, type Profile, photoUrl } from "../api";
import { goalText, KINDS, list, loveText, playText, spines, themeOf, whereText } from "../profile";
import { distanceText } from "../search";
import { useLoad, useMe } from "../session";

export function MyProfile() {
  return <ProfileView p={useMe()} above={<><span className="caption">How others see you</span><MyLinks /></>} />;
}

function MyLinks() {
  const me = useMe();
  return (
    <span className="links">
      {me.admin && <Link to="/admin">Admin</Link>}
      <Link to="/me/edit">Edit profile</Link>
      <Link to="/account">Account</Link>
      <LogOut className="text" />
    </span>
  );
}

export function PersonProfile() {
  const { id } = useParams();
  const { data, error } = useLoad<Profile>(`/people/${id}`);
  if (error) {
    return (
      <main className="notice">
        <title>Not found | Charmed</title>
        <h1>{error.code === "not_found" ? "This profile isn't here" : "That didn't work"}</h1>
        <p>{error.code === "not_found" ? "The person may have left Charmed." : error.message}</p>
        <Link className="primary" to="/">See people</Link>
      </main>
    );
  }
  return data ? <ProfileView key={data.id} p={data} above={<><Back /><ReportOrBlock p={data} /></>} /> : <main />;
}

/** Back to the same search, if that's where you came from. */
function Back() {
  const { state } = useLocation();
  const navigate = useNavigate();
  return <Link to="/" onClick={(e) => { if (state?.fromSearch) { e.preventDefault(); navigate(-1); } }}>Back to people</Link>;
}

export function themeColors(name: string) {
  const t = themeOf(name);
  return { "--bg": t.bg, "--fg": t.fg, "--soft": t.soft, "--band": t.band, "--on-band": t.onBand } as CSSProperties;
}

export function ProfileView({ p, above }: { p: Profile; above: ReactNode }) {
  const me = useMe();
  const facts = [["Plays on", list(p.platforms)], ["Pets", p.pets], ["Kids", p.kids], ["Drinking", p.drinking]].filter(([, v]) => v);
  const love = loveText(p, me);

  return (
    <main className="profile" style={themeColors(p.theme)}>
      <title>{`${p.name} | Charmed`}</title>
      <div className="wrap">
        <div className="above">{above}</div>
        <div className="columns">
          <Photos p={p} />
          <div className="about">
            <div className="intro">
              <h1>{p.name}, {p.age}</h1>
              {whereText(p) && <p>{whereText(p)}{p.id !== me.id && p.miles !== null && `, ${p.miles < 10 ? "" : "about "}${distanceText(p.miles)} away`}</p>}
              {goalText(p) && <p><b>{goalText(p)}</b></p>}
              {p.id !== me.id && <div><Link className="message" to={`/messages/${p.id}`}>Message {p.name}</Link></div>}
            </div>
            {p.bio && <p className="bio">{p.bio}</p>}
            <Shelf p={p} />
            {(playText(p, me) || love) && <p className="shared">{playText(p, me)}{love && <><br />{love}</>}</p>}
            {p.hobbies.length > 0 && (
              <section>
                <h2>Hobbies</h2>
                <ul className="tags">{p.hobbies.map((h) => <li key={h}>{h}</li>)}</ul>
              </section>
            )}
            {facts.length > 0 && <dl>{facts.map(([k, v]) => <div key={k}><dt>{k}</dt><dd>{v}</dd></div>)}</dl>}
          </div>
        </div>
      </div>
    </main>
  );
}

const REASONS = ["Fake profile", "Unwanted messages", "Offensive photo or text", "Seems under 18", "Something else"];

function ReportOrBlock({ p }: { p: Profile }) {
  const navigate = useNavigate();
  const [open, setOpen] = useState(false);
  const [reported, setReported] = useState(false);
  const [error, setError] = useState("");
  async function report(reason: string) {
    try {
      await post(`/people/${p.id}/report`, { reason });
      setReported(true);
    } catch (e) {
      setError(messageOf(e));
    }
  }
  async function block() {
    if (!window.confirm(`Block ${p.name}? You won't see each other anywhere on Charmed.`)) return;
    try {
      await post(`/people/${p.id}/block`);
      navigate("/", { replace: true, state: { note: `You blocked ${p.name}.` } });
    } catch (e) {
      setError(messageOf(e));
    }
  }
  return (
    <div className="menu">
      <button type="button" className="text" aria-expanded={open} onClick={() => setOpen(!open)}>Report or block</button>
      {open && (
        <div className="panel">
          {reported ? <p><b>Thanks for telling us.</b> We'll review this profile, and {p.name} won't know who reported it.</p> : (
            <>
              <b>What's wrong with this profile?</b>
              {REASONS.map((r) => <button type="button" key={r} className="chip" onClick={() => report(r)}>{r}</button>)}
            </>
          )}
          {error && <p className="problem" role="alert">{error}</p>}
          <button type="button" className="primary" onClick={block}>Block {p.name}</button>
        </div>
      )}
    </div>
  );
}

function Photos({ p }: { p: Profile }) {
  const me = useMe();
  const [picked, setPicked] = useState(0);
  const shown = p.photos[picked] ?? p.photos[0];
  if (!shown) return <div className="photo" role="img" aria-label={`${p.name} has no photo yet`}>{p.name[0]}</div>;
  return (
    <div>
      <div className="photo">
        <img src={photoUrl(shown, "large")} alt={`${p.name}, photo ${p.photos.indexOf(shown) + 1} of ${p.photos.length}`} />
        {p.id !== me.id && <Link className="ask" to={`/messages/${p.id}`} state={{ photo: shown }}>Ask about this photo</Link>}
      </div>
      {p.photos.length > 1 && (
        <div className="thumbs">
          {p.photos.map((id, i) => (
            <button key={id} aria-label={`Show photo ${i + 1}`} aria-pressed={id === shown} onClick={() => setPicked(i)}>
              <img src={photoUrl(id, "small")} alt="" />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function Shelf({ p }: { p: Profile }) {
  const theme = themeOf(p.theme);
  const kinds = KINDS.filter((k) => p.shelf[k.id].length);
  if (!kinds.length) return null;
  return (
    <section>
      <h2>On the shelf</h2>
      <div className="shelf">
        {kinds.map((k, i) => {
          // Colors carry on from the previous kind, so neighbors differ.
          const before = kinds.slice(0, i).reduce((n, x) => n + p.shelf[x.id].length, 0);
          return (
            <div key={k.id}>
              <ul aria-label={k.label}>
                {spines(p.shelf[k.id], k.height, theme, before).map((s) => (
                  <li key={s.title} className="spine" style={{ height: s.height, background: s.bg, color: s.fg, fontSize: s.size }}>{s.title}</li>
                ))}
              </ul>
              <span aria-hidden="true">{k.label}</span>
            </div>
          );
        })}
      </div>
    </section>
  );
}
