import { createContext, type ReactNode, useCallback, useContext, useEffect, useRef, useState } from "react";
import { ApiError, get, type Message } from "./api";
import { useSession } from "./session";

export type LiveEvent = { type: "message"; with: string; message: Message } | { type: "changed" };

type Live = {
  /** Conversations with something you haven't read. */
  unread: number;
  refreshUnread: () => void;
  /** Calls `listener` for every event until the returned function is called. */
  listen: (listener: (e: LiveEvent) => void) => () => void;
};

const Context = createContext<Live>({ unread: 0, refreshUnread: () => {}, listen: () => () => {} });
export const useLive = () => useContext(Context);

/** Keeps a WebSocket open while you're logged in, so new messages show up without reloading. */
export function LiveProvider({ children }: { children: ReactNode }) {
  const { me, clear } = useSession();
  const [unread, setUnread] = useState(0);
  const listeners = useRef(new Set<(e: LiveEvent) => void>());
  const refreshUnread = useCallback(() => {
    get<number>("/messages/unread")
      .then(setUnread)
      // Such as after being suspended: the page goes back to logging in.
      .catch((e) => e instanceof ApiError && e.code === "logged_out" && clear());
  }, [clear]);
  const listen = useCallback((listener: (e: LiveEvent) => void) => {
    listeners.current.add(listener);
    return () => void listeners.current.delete(listener);
  }, []);

  const id = me?.id;
  useEffect(() => {
    if (!id) return;
    let socket: WebSocket | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let tries = 0;
    let stopped = false;
    const tell = (e: LiveEvent) => {
      refreshUnread();
      for (const l of listeners.current) l(e);
    };
    function connect() {
      socket = new WebSocket(`${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/api/live`);
      socket.onopen = () => {
        // Anything could have happened while we weren't connected.
        if (tries > 0) tell({ type: "changed" });
        tries = 0;
      };
      socket.onmessage = (m) => tell(JSON.parse(m.data));
      socket.onclose = () => {
        if (stopped) return;
        // Waits longer each time, up to half a minute, so a server restart isn't flooded.
        timer = setTimeout(connect, Math.min(30_000, 1000 * 2 ** tries++));
      };
    }
    refreshUnread();
    connect();
    return () => {
      stopped = true;
      clearTimeout(timer);
      socket?.close();
    };
  }, [id, refreshUnread]);

  return <Context value={{ unread: id ? unread : 0, refreshUnread, listen }}>{children}</Context>;
}
