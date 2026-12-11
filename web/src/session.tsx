import { createContext, type ReactNode, useCallback, useContext, useEffect, useState } from "react";
import { ApiError, get, type Me, messageOf } from "./api";
import { applyLook } from "./look";

type Session = {
  /** The signed-in member, or null when logged out. */
  me: Me | null;
  refresh: () => Promise<Me | null>;
  clear: () => void;
};

const Context = createContext<Session | null>(null);

export function useSession() {
  const session = useContext(Context);
  if (!session) throw new Error("useSession needs a SessionProvider");
  return session;
}

/** For pages that only members can reach. */
export function useMe() {
  const { me } = useSession();
  if (!me) throw new Error("This page needs a signed-in member");
  return me;
}

export function SessionProvider({ children }: { children: ReactNode }) {
  const [me, setMe] = useState<Me | null>();
  const [error, setError] = useState("");

  const refresh = useCallback(async () => {
    const now = await get<Me>("/me").catch((e) => {
      if (e instanceof ApiError && e.code === "logged_out") return null;
      throw e;
    });
    setMe(now);
    setError("");
    return now;
  }, []);
  const clear = useCallback(() => setMe(null), []);

  useEffect(() => {
    refresh().catch((e) => setError(messageOf(e)));
  }, [refresh]);
  const look = me?.appearance;
  useEffect(() => {
    if (look) applyLook(look);
  }, [look]);

  if (me === undefined) {
    return error ? (
      <main className="notice">
        <h1>Charmed isn't answering</h1>
        <p>{error}</p>
        <button className="primary" onClick={() => refresh().catch((e) => setError(messageOf(e)))}>
          Try again
        </button>
      </main>
    ) : null;
  }
  return <Context value={{ me, refresh, clear }}>{children}</Context>;
}

/** Loads something from the API, and logs out here if the session has ended. */
export function useLoad<T>(path: string) {
  const { clear } = useSession();
  const [state, setState] = useState<{ path: string; data?: T; error?: ApiError }>({ path });
  useEffect(() => {
    const abort = new AbortController();
    get<T>(path, abort.signal)
      .then((data) => setState({ path, data }))
      .catch((e) => {
        if (abort.signal.aborted) return;
        if (e instanceof ApiError && e.code === "logged_out") clear();
        else setState({ path, error: e instanceof ApiError ? e : new ApiError("internal", messageOf(e)) });
      });
    return () => abort.abort();
  }, [path, clear]);
  // Never show the previous page's data under a new address.
  return state.path === path ? state : { path };
}
