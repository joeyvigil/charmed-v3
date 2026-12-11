import { createContext, type ReactNode, useCallback, useContext, useEffect, useState } from "react";
import { ApiError, get, messageOf, type Profile } from "./api";

type Session = {
  /** The signed-in member, or null when logged out. */
  me: Profile | null;
  refresh: () => Promise<void>;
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
  const [me, setMe] = useState<Profile | null>();
  const [error, setError] = useState("");

  const refresh = useCallback(async () => {
    try {
      setMe(await get<Profile>("/me"));
    } catch (e) {
      if (!(e instanceof ApiError && e.code === "logged_out")) throw e;
      setMe(null);
    }
    setError("");
  }, []);
  const clear = useCallback(() => setMe(null), []);

  useEffect(() => {
    refresh().catch((e) => setError(messageOf(e)));
  }, [refresh]);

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
