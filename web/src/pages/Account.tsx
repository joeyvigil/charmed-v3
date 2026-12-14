import { type FormEvent, useState } from "react";
import { Link, useNavigate } from "react-router";
import { LogOut } from "../App";
import { messageOf, post, put } from "../api";
import { applyLook, type Look, LOOKS } from "../look";
import { useMe, useSession } from "../session";

export function Account() {
  const me = useMe();
  return (
    <main className="wrap account">
      <title>Account | Charmed</title>
      <h1>Account</h1>
      <section>
        <h2>Email</h2>
        <p>{me.email}</p>
        <p className="small">Only you see this.</p>
      </section>
      <Appearance />
      <Emails />
      <ChangePassword />
      <section>
        <h2>Log out</h2>
        <p>Logs you out on this device.</p>
        <div><LogOut /></div>
      </section>
      <DeleteAccount />
    </main>
  );
}

function useAction(action: (data: Record<string, string>) => Promise<void>) {
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ text: string; problem?: boolean }>();
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = e.currentTarget;
    setBusy(true);
    setNote(undefined);
    try {
      await action(Object.fromEntries(new FormData(form)) as Record<string, string>);
      form.reset();
    } catch (err) {
      setNote({ text: messageOf(err), problem: true });
    } finally {
      setBusy(false);
    }
  }
  return { busy, note, setNote, submit };
}

function Appearance() {
  const me = useMe();
  const { refresh } = useSession();
  const [look, setLook] = useState(me.appearance);
  const [problem, setProblem] = useState("");
  async function choose(next: Look) {
    const before = look;
    setLook(next);
    setProblem("");
    applyLook(next);
    try {
      await put("/me/appearance", { appearance: next });
      await refresh();
    } catch (err) {
      setLook(before);
      applyLook(before);
      setProblem(messageOf(err));
    }
  }
  return (
    <section>
      <h2 id="appearance">Appearance</h2>
      <p>How Charmed looks to you, on every device you use. Profiles keep the theme their owner picked.</p>
      <div className="looks" role="radiogroup" aria-labelledby="appearance">
        {LOOKS.map((l) => (
          <label key={l.id}>
            <input type="radio" name="look" value={l.id} checked={look === l.id} onChange={() => choose(l.id)} />
            <span className={`swatch ${l.id}`} aria-hidden="true" />
            <b>{l.name}</b>
            <span className="small">{l.about}</span>
          </label>
        ))}
      </div>
      {problem && <p className="problem" role="alert">{problem}</p>}
    </section>
  );
}

function Emails() {
  const me = useMe();
  const { refresh } = useSession();
  const [on, setOn] = useState(me.message_emails);
  const [problem, setProblem] = useState("");
  async function change(next: boolean) {
    setOn(next);
    setProblem("");
    try {
      await put("/me/message-emails", { on: next });
      await refresh();
    } catch (err) {
      setOn(!next);
      setProblem(messageOf(err));
    }
  }
  return (
    <section>
      <h2>Emails</h2>
      <label className="check">
        <input type="checkbox" checked={on} onChange={(e) => change(e.target.checked)} />
        Email me when someone writes and I'm not on Charmed
      </label>
      <p className="small">
        At most one an hour, and one per conversation until you've read it. They say who wrote, never what. Emails
        about your account, like password resets, always come.
      </p>
      {problem && <p className="problem" role="alert">{problem}</p>}
    </section>
  );
}

function ChangePassword() {
  const { busy, note, setNote, submit } = useAction(async (data) => {
    await put("/me/password", data);
    setNote({ text: "Password changed. You've been logged out everywhere else." });
  });
  return (
    <section>
      <h2>Change password</h2>
      <form onSubmit={submit}>
        <label>Current password<input name="current" type="password" autoComplete="current-password" required /></label>
        <label>New password (8 characters or more)<input name="new" type="password" autoComplete="new-password" minLength={8} maxLength={200} required /></label>
        {note && <p className={note.problem ? "problem" : "hint"} role={note.problem ? "alert" : "status"}>{note.text}</p>}
        <div><button className="secondary" disabled={busy}>{busy ? "Changing…" : "Change password"}</button></div>
      </form>
    </section>
  );
}

function DeleteAccount() {
  const { clear } = useSession();
  const navigate = useNavigate();
  const { busy, note, submit } = useAction(async (data) => {
    if (!window.confirm("Delete your account for good? This can't be undone.")) return;
    await post("/me/delete", data);
    navigate("/goodbye", { replace: true });
    clear();
  });
  return (
    <section className="danger">
      <h2>Delete account</h2>
      <p>
        This deletes your profile, photos and messages, including your side of every conversation, right away and for
        good. Anyone you've written to will no longer see your messages.
      </p>
      <form onSubmit={submit}>
        <label>Your password<input name="password" type="password" autoComplete="current-password" required /></label>
        {note && <p className="problem" role="alert">{note.text}</p>}
        <div><button className="primary" disabled={busy}>{busy ? "Deleting…" : "Delete my account"}</button></div>
      </form>
    </section>
  );
}

export function Goodbye() {
  return (
    <main className="notice">
      <title>Account deleted | Charmed</title>
      <h1>Your account is deleted</h1>
      <p>Everything in it is gone. Thanks for trying Charmed.</p>
      <Link className="primary" to="/">Back to the start</Link>
    </main>
  );
}
