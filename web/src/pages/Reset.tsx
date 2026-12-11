import { type FormEvent, useState } from "react";
import { Link, useNavigate } from "react-router";
import { ApiError, messageOf, post } from "../api";
import { useSession } from "../session";

/** Opened from the "Reset your Charmed password" email. The token is after the #, so it never reaches server logs. */
export function Reset() {
  const { refresh } = useSession();
  const navigate = useNavigate();
  const [token] = useState(() => window.location.hash.slice(1));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ApiError | string>("");

  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const password = new FormData(e.currentTarget).get("password");
    setBusy(true);
    setError("");
    try {
      await post("/auth/reset", { token, password });
      await refresh();
      navigate("/", { replace: true });
    } catch (err) {
      setError(err instanceof ApiError ? err : messageOf(err));
      setBusy(false);
    }
  }

  if (error instanceof ApiError && error.code === "bad_link") {
    return (
      <main className="notice">
        <title>Link expired | Charmed</title>
        <h1>That link has expired</h1>
        <p>Reset links work once, for one hour. Ask for a new one from the login page.</p>
        <Link className="primary" to="/login">Log in</Link>
      </main>
    );
  }
  return (
    <main className="notice">
      <title>Choose a new password | Charmed</title>
      <h1>Choose a new password</h1>
      <form className="narrow" onSubmit={submit}>
        <label>New password (8 characters or more)
          <input name="password" type="password" autoComplete="new-password" minLength={8} maxLength={200} required autoFocus />
        </label>
        {error && <p className="problem" role="alert">{typeof error === "string" ? error : error.message}</p>}
        <button className="primary" disabled={busy}>{busy ? "Saving…" : "Save and log in"}</button>
        <p className="small">You'll be logged out everywhere else.</p>
      </form>
    </main>
  );
}
