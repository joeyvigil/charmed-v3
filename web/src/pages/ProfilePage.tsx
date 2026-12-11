import type { CSSProperties } from "react";
import { Link, useParams } from "react-router";
import type { Profile } from "../api";
import { goalText, KINDS, list, loveText, playText, spines, themeOf, whereText } from "../profile";
import { useLoad, useMe } from "../session";

export function MyProfile() {
  return <ProfileView p={useMe()} />;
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
  return data ? <ProfileView p={data} /> : <main />;
}

function ProfileView({ p }: { p: Profile }) {
  const me = useMe();
  const mine = p.id === me.id;
  const t = themeOf(p.theme);
  const colors = { "--bg": t.bg, "--fg": t.fg, "--soft": t.soft, "--band": t.band, "--on-band": t.onBand } as CSSProperties;
  const facts = [["Plays on", list(p.platforms)], ["Pets", p.pets], ["Kids", p.kids], ["Drinking", p.drinking]].filter(([, v]) => v);
  const love = loveText(p, me);

  return (
    <main className="profile" style={colors}>
      <title>{`${p.name} | Charmed`}</title>
      <div className="wrap">
        <p className="above">{mine ? "How others see you" : <Link to="/">Back to people</Link>}</p>
        <div className="columns">
          <div className="photo" role="img" aria-label={`${p.name} has no photo yet`}>{p.name[0]}</div>
          <div className="about">
            <div className="intro">
              <h1>{p.name}, {p.age}</h1>
              {whereText(p) && <p>{whereText(p)}</p>}
              {goalText(p) && <p><b>{goalText(p)}</b></p>}
            </div>
            {mine && !p.city && <p>Your profile is still empty. Editing it is the next part of the site to be built.</p>}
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
