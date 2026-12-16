import type { Look } from "./look";
export type Kind = "games" | "movies" | "shows" | "books" | "hobbies" | "sports";

export type Profile = {
  id: string;
  name: string;
  age: number;
  gender: string | null;
  city: string;
  /** From your city to theirs. Null if you haven't picked a city yet. */
  miles: number | null;
  bio: string;
  looking_for: string[];
  platforms: string[];
  pets: string | null;
  kids: string | null;
  drinking: string | null;
  theme: string;
  shelf: Record<Kind, string[]>;
  /** The main photo comes first. */
  photos: string[];
};

/** Your own profile, with the part only you can see. */
export type Me = Profile & { interested_in: string[]; email: string; appearance: Look; message_emails: boolean; admin: boolean };

export const photoUrl = (id: string, size: "small" | "large") => `/photos/${id}${size === "small" ? "-small" : ""}.jpg`;

export type Message = { id: number; mine: boolean; body: string; photo: string | null; at: string };

/** Where a conversation stands for you. */
type Standing = {
  /** They wrote first and you haven't replied: it's in your Requests. */
  request: boolean;
  /** You wrote first and they haven't replied. */
  waiting: boolean;
  /** They declined your request. */
  ended: boolean;
};

/** One row of your messages. `id` is the other person's. */
export type Conversation = Standing & {
  id: string;
  name: string;
  age: number;
  theme: string;
  photo: string | null;
  /** How the newest message starts: up to 200 characters. */
  last: { mine: boolean; body: string; at: string } | null;
  unread: boolean;
};

export type Thread = Standing & { messages: Message[]; more: boolean };

/** `message` is written for people and can be shown as it is. */
export class ApiError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

/** Sends files as they are, and anything else as JSON. */
async function call<T>(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
  const file = body instanceof Blob;
  let res: Response;
  try {
    res = await fetch(`/api${path}`, {
      method,
      signal,
      headers: body === undefined ? undefined : { "Content-Type": file ? body.type : "application/json" },
      body: body === undefined ? undefined : file ? body : JSON.stringify(body),
    });
  } catch (e) {
    if (signal?.aborted) throw e;
    throw new ApiError("offline", "We can't reach Charmed. Check your connection and try again.");
  }
  const text = await res.text();
  let data: unknown;
  try {
    data = text ? JSON.parse(text) : undefined;
  } catch {
    data = undefined;
  }
  if (res.ok) return data as T;
  const error = data as { code?: string; message?: string } | undefined;
  throw new ApiError(error?.code ?? "internal", error?.message ?? "Something went wrong. Try again in a moment.");
}

export const get = <T>(path: string, signal?: AbortSignal) => call<T>("GET", path, undefined, signal);
export const post = <T = void>(path: string, body: unknown = {}) => call<T>("POST", path, body);
export const put = (path: string, body: unknown) => call<void>("PUT", path, body);
export const remove = (path: string) => call<void>("DELETE", path);

export const messageOf = (e: unknown) => (e instanceof ApiError ? e.message : "Something went wrong. Try again in a moment.");
