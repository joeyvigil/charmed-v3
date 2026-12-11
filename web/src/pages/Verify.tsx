import { useEffect, useState } from "react";
import { Link, useNavigate } from "react-router";
import { messageOf, post } from "../api";
import { useSession } from "../session";

// Links work once, and React runs effects twice in development, so each token is only ever sent once.
const sent = new Map<string, Promise<void>>();
function confirm(token: string) {
  const request = sent.get(token) ?? post("/auth/verify", { token });
  sent.set(token, request);
  return request;
}

export function Verify() {
  const { refresh } = useSession();
  const navigate = useNavigate();
  const [token] = useState(() => window.location.hash.slice(1));
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    confirm(token)
      .then(refresh)
      .then((me) => current && navigate(me?.city ? "/me" : "/me/edit", { replace: true }))
      .catch((e) => current && setError(messageOf(e)));
    return () => {
      current = false;
    };
  }, [token, refresh, navigate]);

  return (
    <main className="notice">
      <title>Confirm your email | Charmed</title>
      {error ? (
        <>
          <h1>That didn't work</h1>
          <p role="alert">{error} Log in, and we'll send you a new link if you still need one.</p>
          <Link className="primary" to="/login">Log in</Link>
        </>
      ) : (
        <h1>Confirming your email…</h1>
      )}
    </main>
  );
}
