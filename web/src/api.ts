export type Kind = "games" | "movies" | "shows" | "books";

export type Profile = {
  id: string;
  name: string;
  age: number;
  gender: string | null;
  city: string;
  bio: string;
  looking_for: string[];
  platforms: string[];
  hobbies: string[];
  pets: string | null;
  kids: string | null;
  drinking: string | null;
  theme: string;
  shelf: Record<Kind, string[]>;
};

/** `message` is written for people and can be shown as it is. */
export class ApiError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

async function call<T>(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`/api${path}`, {
      method,
      signal,
      headers: body === undefined ? undefined : { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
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
export const post = (path: string, body: unknown = {}) => call<void>("POST", path, body);

export const messageOf = (e: unknown) => (e instanceof ApiError ? e.message : "Something went wrong. Try again in a moment.");
