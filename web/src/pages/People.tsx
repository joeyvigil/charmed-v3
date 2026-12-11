import { Link } from "react-router";
import { type Profile, photoUrl } from "../api";
import { goalText, playText, themeOf } from "../profile";
import { useLoad, useMe } from "../session";

export function People() {
  const me = useMe();
  const { data, error } = useLoad<Profile[]>("/people");
  return (
    <main className="wrap people">
      <title>People | Charmed</title>
      <h1>People</h1>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {!me.city && <p className="hint">Nobody can see you yet. <Link to="/me/edit">Set up your profile</Link></p>}
      {data?.length === 0 && <p>Nobody else is here yet.</p>}
      <ul>
        {data?.map((p) => {
          const theme = themeOf(p.theme);
          return (
            <li key={p.id}>
              <Link to={`/people/${p.id}`}>
                <span className="photo" style={{ background: theme.band, color: theme.onBand }} aria-hidden="true">
                  {p.photos[0] ? <img src={photoUrl(p.photos[0], "small")} alt="" loading="lazy" /> : p.name[0]}
                </span>
                <b>{p.name}, {p.age}</b>
                <span className="soft">{p.city}</span>
                <span className="goal">{goalText(p)}</span>
                <span>{playText(p, me)}</span>
              </Link>
            </li>
          );
        })}
      </ul>
    </main>
  );
}
