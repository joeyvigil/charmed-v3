import { type FormEvent, type KeyboardEvent, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Link, useLocation, useNavigate, useParams } from "react-router";
import { ApiError, type Conversation, get, type Message, messageOf, photoUrl, post, type Profile, type Thread } from "../api";
import { useLive } from "../live";
import { playText, themeOf } from "../profile";
import { useLoad, useMe, useSession } from "../session";
import { whenText } from "../time";
import { themeColors } from "./ProfilePage";

export function Messages() {
  const { id } = useParams();
  const [tab, setTab] = useState<"inbox" | "requests">("inbox");
  const { list, reload } = useConversations();
  const requests = list?.filter((c) => c.request) ?? [];
  const inbox = list?.filter((c) => !c.request) ?? [];
  const open = list?.find((c) => c.id === id);
  // Opening a request shows the Requests tab, so it's clear where it came from.
  useEffect(() => {
    if (open) setTab(open.request ? "requests" : "inbox");
  }, [open?.id, open?.request]);
  const shown = tab === "requests" ? requests : inbox;

  return (
    <main className={id ? "messages reading" : "messages"}>
      <title>Messages | Charmed</title>
      <div className="wrap">
        <div className="list">
          <h1>Messages</h1>
          <div className="tabs" role="group" aria-label="Show">
            <button type="button" aria-pressed={tab === "inbox"} onClick={() => setTab("inbox")}>Inbox</button>
            <button type="button" aria-pressed={tab === "requests"} onClick={() => setTab("requests")}>
              {requests.length ? `Requests (${requests.length})` : "Requests"}
            </button>
          </div>
          {tab === "requests" && <p className="small">New people who wrote to you. Reply to move them to your inbox.</p>}
          {list && !shown.length && (
            <p className="hint">{tab === "requests" ? "No requests right now." : <>Nothing here yet. <Link to="/">Find someone to say hi to</Link></>}</p>
          )}
          <ul>{shown.map((c) => <Row key={c.id} c={c} open={c.id === id} />)}</ul>
        </div>
        {id ? <ThreadView key={id} id={id} onChange={reload} /> : <div className="choose">Pick a conversation</div>}
      </div>
    </main>
  );
}

function useConversations() {
  const { listen } = useLive();
  const [list, setList] = useState<Conversation[]>();
  const reload = useCallback(() => {
    get<Conversation[]>("/messages").then(setList).catch(() => {});
  }, []);
  useEffect(() => {
    reload();
    return listen(reload);
  }, [reload, listen]);
  return { list, reload };
}

function Row({ c, open }: { c: Conversation; open: boolean }) {
  const t = themeOf(c.theme);
  const last = c.last ? `${c.last.mine ? "You: " : ""}${c.last.body}` : "";
  return (
    <li>
      <Link to={`/messages/${c.id}`} className={c.unread ? "convo unread" : "convo"} aria-current={open ? "page" : undefined}>
        <span className="face" style={{ background: t.band, color: t.onBand }} aria-hidden="true">
          {c.photo ? <img src={photoUrl(c.photo, "small")} alt="" /> : c.name[0]}
        </span>
        <span className="words">
          <span className="first"><b>{c.name}</b>{c.last && <span className="small">{whenText(c.last.at)}</span>}</span>
          <span className="last">{c.unread ? <span className="sr">Unread: </span> : null}{last}</span>
        </span>
      </Link>
    </li>
  );
}

function ThreadView({ id, onChange }: { id: string; onChange: () => void }) {
  const me = useMe();
  const { clear } = useSession();
  const { listen, refreshUnread } = useLive();
  const navigate = useNavigate();
  const { state } = useLocation();
  const person = useLoad<Profile>(`/people/${id}`);
  const [thread, setThread] = useState<Thread>();
  const [draft, setDraft] = useState("");
  const [photo, setPhoto] = useState<string | null>(state?.photo ?? null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  // Blocked, or the account was deleted, maybe while the conversation was open.
  const [gone, setGone] = useState(false);
  const log = useRef<HTMLDivElement>(null);
  const stick = useRef(true);

  // The newest messages, added to any older ones already loaded.
  const load = useCallback(() => {
    get<Thread>(`/messages/${id}`)
      .then((now) => {
        setThread((before) => ({ ...now, messages: merge(before?.messages ?? [], now.messages), more: before?.more ?? now.more }));
        // Opening it marked it as read.
        refreshUnread();
        onChange();
      })
      .catch((e) => {
        if (!(e instanceof ApiError)) return;
        if (e.code === "logged_out") clear();
        if (e.code === "not_found") setGone(true);
      });
  }, [id, refreshUnread, clear, onChange]);
  useEffect(() => {
    load();
    return listen((e) => {
      if (e.type === "changed" || e.with === id) load();
    });
  }, [load, listen, id]);

  // Stays at the bottom as messages arrive, unless you've scrolled up to read.
  useLayoutEffect(() => {
    if (stick.current && log.current) log.current.scrollTop = log.current.scrollHeight;
  }, [thread?.messages.length]);

  async function older() {
    const first = thread?.messages[0];
    if (!first) return;
    const box = log.current;
    const from = box ? box.scrollHeight - box.scrollTop : 0;
    const page = await get<Thread>(`/messages/${id}?before=${first.id}`);
    stick.current = false;
    setThread((t) => t && { ...t, messages: merge(page.messages, t.messages), more: page.more });
    requestAnimationFrame(() => { if (box) box.scrollTop = box.scrollHeight - from; });
  }

  async function send(e?: FormEvent) {
    e?.preventDefault();
    if (!draft.trim() || busy) return;
    setBusy(true);
    setError("");
    try {
      const sent = await post<Message>(`/messages/${id}`, { body: draft, photo });
      stick.current = true;
      setThread((t) => t && { ...t, messages: merge(t.messages, [sent]) });
      setDraft("");
      setPhoto(null);
      onChange();
      load();
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  }
  const enter = (e: KeyboardEvent) => {
    // Enter sends, Shift+Enter starts a new line. Phones have no Shift, so there it's a new line.
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing && matchMedia("(pointer: fine)").matches) {
      e.preventDefault();
      send();
    }
  };

  async function act(path: string, question: string) {
    if (!window.confirm(question)) return;
    try {
      await post(path);
      onChange();
      navigate("/messages", { replace: true });
    } catch (err) {
      setError(messageOf(err));
    }
  }

  if (person.error || gone) {
    return (
      <section className="thread gone">
        <h2>This conversation isn't here</h2>
        <p>The person may have left Charmed.</p>
        <Link to="/messages">Back to messages</Link>
      </section>
    );
  }
  const p = person.data;
  if (!p || !thread) return <section className="thread" aria-busy="true" />;
  const t = themeOf(p.theme);
  return (
    <section className="thread" aria-label={`Conversation with ${p.name}`} style={themeColors(p.theme)}>
      <title>{`${p.name} | Messages | Charmed`}</title>
      <div className="head">
        <Link to="/messages" className="back" aria-label="Back to messages">
          <svg viewBox="0 0 20 20" width="22" height="22" aria-hidden="true"><path d="M12 4 6 10l6 6" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" /></svg>
        </Link>
        <span className="face" style={{ background: t.bg, color: t.fg }} aria-hidden="true">
          {p.photos[0] ? <img src={photoUrl(p.photos[0], "small")} alt="" /> : p.name[0]}
        </span>
        <div><b>{p.name}, {p.age}</b><span>{p.city}</span></div>
        <Link to={`/people/${p.id}`} className="view">View profile</Link>
      </div>
      <div className="log" ref={log} onScroll={(e) => { const b = e.currentTarget; stick.current = b.scrollHeight - b.scrollTop - b.clientHeight < 80; }}>
        {thread.more && <button type="button" className="secondary older" onClick={older}>Show older messages</button>}
        {!thread.messages.length && (
          <div className="fresh">
            <b>Say hi to {p.name}</b>
            <span>{playText(p, me) ? `${playText(p, me)}. That's a good place to start.` : "Ask about something on their profile."}</span>
          </div>
        )}
        {thread.messages.map((m) => (
          <div key={m.id} className={m.mine ? "said mine" : "said"}>
            <div className="bubble">
              {m.photo && <img src={photoUrl(m.photo, "small")} alt={`${m.mine ? p.name : "Your"} photo this is about`} />}
              {m.body}
            </div>
            <span className="small">{whenText(m.at)}</span>
          </div>
        ))}
      </div>
      {thread.request && (
        <div className="note">
          <span>Reply to start chatting with {p.name}.</span>
          <button type="button" className="secondary" onClick={() => act(`/messages/${id}/decline`, `Decline ${p.name}'s request? It will be removed.`)}>Decline</button>
          <button type="button" className="secondary" onClick={() => act(`/people/${id}/block`, `Block ${p.name}? You won't see each other anywhere on Charmed.`)}>Block</button>
        </div>
      )}
      {thread.waiting && <div className="note">Your message goes to {p.name}'s Requests until {p.name} replies.</div>}
      {thread.ended ? (
        <div className="note">This conversation has ended.</div>
      ) : (
        <form className="compose" onSubmit={send}>
          {error && <p className="problem" role="alert">{error}</p>}
          {photo && (
            <div className="quote">
              <img src={photoUrl(photo, "small")} alt="" />
              <b>Asking about this photo</b>
              <button type="button" className="text" onClick={() => setPhoto(null)}>Remove</button>
            </div>
          )}
          <div className="line">
            <textarea rows={1} maxLength={2000} aria-label="Write a message" placeholder="Write a message" value={draft}
              onChange={(e) => setDraft(e.target.value)} onKeyDown={enter} />
            <button className="primary" disabled={busy || !draft.trim()}>Send</button>
          </div>
        </form>
      )}
    </section>
  );
}

function merge(a: Message[], b: Message[]) {
  const all = new Map([...a, ...b].map((m) => [m.id, m]));
  return [...all.values()].sort((x, y) => x.id - y.id);
}
