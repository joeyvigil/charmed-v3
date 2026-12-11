import { type FormEvent, useState } from "react";
import { Link } from "react-router";
import { ApiError, messageOf, post } from "../api";
import { spines, themeOf } from "../profile";
import { useSession } from "../session";

export function Welcome({ mode }: { mode: "signup" | "login" }) {
  const [sentTo, setSentTo] = useState("");
  const [forgot, setForgot] = useState(false);
  return (
    <main className="welcome">
      <title>{mode === "signup" ? "Charmed: dating for people who play games" : "Log in | Charmed"}</title>
      <div className="wrap">
        <div className="pitch">
          <h1>Find your player two</h1>
          <p>Meet people who love the games you love. Go on a date, make a friend, or find someone to play with tonight.</p>
          <Display />
        </div>
        <div className="card">
          {sentTo ? <Sent email={sentTo} /> : mode === "signup" ? <SignUp onSent={setSentTo} /> : forgot ? <Forgot onBack={() => setForgot(false)} /> : <LogIn onSent={setSentTo} onForgot={() => setForgot(true)} />}
        </div>
      </div>
    </main>
  );
}

function Display() {
  const titles = ["Stardew Valley", "Hades", "Catan", "Baldur's Gate 3", "Mario Kart", "D&D", "Overcooked"];
  return (
    <div className="display" aria-hidden="true">
      {spines(titles, 170, themeOf("Dracula"), 0).map((s) => (
        <div key={s.title} className="spine" style={{ height: s.height, background: s.bg, color: s.fg, fontSize: s.size }}>
          {s.title}
        </div>
      ))}
    </div>
  );
}

/** Runs a form's request, keeping its button and error message in step. */
function useForm(action: (data: Record<string, string>) => Promise<void>) {
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const data = Object.fromEntries(new FormData(e.currentTarget)) as Record<string, string>;
    setBusy(true);
    setError("");
    try {
      await action(data);
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  }
  return { error, busy, submit };
}

function SignUp({ onSent }: { onSent: (email: string) => void }) {
  const { error, busy, submit } = useForm(async (data) => {
    await post("/auth/signup", data);
    onSent(data.email ?? "");
  });
  return (
    <form onSubmit={submit}>
      <h2>Create your account</h2>
      <label>First name<input name="name" autoComplete="given-name" maxLength={40} required /></label>
      <label>Email<input name="email" type="email" autoComplete="email" required /></label>
      <label>Password (8 characters or more)<input name="password" type="password" autoComplete="new-password" minLength={8} maxLength={200} required /></label>
      <label>Birthday<input name="birthdate" type="date" autoComplete="bday" min="1900-01-01" required /></label>
      {error && <p className="problem" role="alert">{error}</p>}
      <button className="primary" disabled={busy}>{busy ? "Creating…" : "Create account"}</button>
      <p className="small">
        You must be 18 or older. Others see your age, never your birthday. By creating an account, you agree to the{" "}
        <Link to="/terms">terms</Link> and <Link to="/privacy">privacy policy</Link>.
      </p>
    </form>
  );
}

function LogIn({ onSent, onForgot }: { onSent: (email: string) => void; onForgot: () => void }) {
  const { refresh } = useSession();
  const { error, busy, submit } = useForm(async (data) => {
    try {
      await post("/auth/login", data);
    } catch (e) {
      if (!(e instanceof ApiError && e.code === "unverified")) throw e;
      onSent(data.email ?? "");
      return;
    }
    await refresh();
  });
  return (
    <form onSubmit={submit}>
      <h2>Welcome back</h2>
      <label>Email<input name="email" type="email" autoComplete="email" required /></label>
      <label>Password<input name="password" type="password" autoComplete="current-password" required /></label>
      {error && <p className="problem" role="alert">{error}</p>}
      <button className="primary" disabled={busy}>{busy ? "Logging in…" : "Log in"}</button>
      <p className="small"><button type="button" className="text" onClick={onForgot}>Forgot your password?</button></p>
      <p className="small">New here? <Link to="/">Create an account</Link></p>
    </form>
  );
}

function Forgot({ onBack }: { onBack: () => void }) {
  const [sentTo, setSentTo] = useState("");
  const { error, busy, submit } = useForm(async (data) => {
    await post("/auth/forgot", data);
    setSentTo(data.email ?? "");
  });
  if (sentTo) {
    return (
      <div className="sent">
        <h2>Check your email</h2>
        <p>If there's an account for <b>{sentTo}</b>, we sent it a link to choose a new password. It works for one hour.</p>
        {import.meta.env.DEV && <p className="small">Development: the email is printed where the API is running.</p>}
        <button type="button" className="text" onClick={onBack}>Back to logging in</button>
      </div>
    );
  }
  return (
    <form onSubmit={submit}>
      <h2>Forgot your password?</h2>
      <p>Enter your email and we'll send you a link to choose a new one.</p>
      <label>Email<input name="email" type="email" autoComplete="email" required /></label>
      {error && <p className="problem" role="alert">{error}</p>}
      <button className="primary" disabled={busy}>{busy ? "Sending…" : "Send the link"}</button>
      <button type="button" className="text" onClick={onBack}>Back to logging in</button>
    </form>
  );
}

function Sent({ email }: { email: string }) {
  const [note, setNote] = useState("");
  return (
    <div className="sent">
      <h2>Check your email</h2>
      <p>We sent a link to <b>{email}</b>. Open it to confirm your address and log in.</p>
      {import.meta.env.DEV && <p className="small">Development: the email is printed where the API is running.</p>}
      <button
        className="text"
        onClick={() =>
          post("/auth/resend", { email }).then(
            () => setNote("Sent again. It can take a minute to arrive."),
            (e) => setNote(messageOf(e)),
          )
        }
      >
        Send it again
      </button>
      {note && <p role="status">{note}</p>}
    </div>
  );
}
