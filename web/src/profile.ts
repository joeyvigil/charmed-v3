import type { Kind, Profile } from "./api";
import themes from "./themes.json";

export type Theme = {
  name: string;
  mode: string;
  bg: string;
  fg: string;
  soft: string;
  band: string;
  onBand: string;
  /** Pairs of background and text color. */
  spines: string[][];
};

const fallback = themes[0] as Theme;
export const themeOf = (name: string): Theme => themes.find((t) => t.name === name) ?? fallback;

export const KINDS: { id: Kind; label: string; height: number }[] = [
  { id: "games", label: "Games", height: 164 },
  { id: "movies", label: "Movies", height: 146 },
  { id: "shows", label: "TV shows", height: 136 },
  { id: "books", label: "Books", height: 154 },
  { id: "hobbies", label: "Hobbies", height: 140 },
  { id: "sports", label: "Sports", height: 158 },
];

export type Spine = { title: string; bg: string; fg: string; height: number; size: number };

/** Turns titles into boxes on a shelf. Long titles get a taller box first, then smaller letters. */
export function spines(titles: string[], height: number, theme: Theme, from: number): Spine[] {
  return titles.map((title, i) => {
    const [bg = theme.band, fg = theme.onBand] = theme.spines[(from + i) % theme.spines.length] ?? [];
    const varied = height + ((title.charCodeAt(0) + title.length) % 4) * 8;
    const h = Math.round(Math.max(varied, Math.min(212, title.length * 8.6 + 26)));
    return { title, bg, fg, height: h, size: Math.max(13, Math.min(18, (h - 22) / (title.length * 0.53))) };
  });
}

export function list(words: string[], joiner = "and") {
  return words.length < 2 ? words.join("") : `${words.slice(0, -1).join(", ")} ${joiner} ${words.at(-1)}`;
}

export const goalText = (p: Profile) =>
  p.looking_for.length ? `Looking for ${list(p.looking_for.map((g) => g.toLowerCase()), "or")}` : "";

export const whereText = (p: Profile) =>
  [p.gender === "Nonbinary" ? "Nonbinary person" : p.gender, p.city].filter(Boolean).join(" in ");

export function playText(p: Profile, me: Profile) {
  const shared = p.id === me.id ? [] : p.shelf.games.filter((g) => me.shelf.games.includes(g));
  if (shared.length) return `You both play ${list(shared)}`;
  return p.shelf.games.length ? `Plays ${list(p.shelf.games)}` : "";
}

export function loveText(p: Profile, me: Profile) {
  if (p.id === me.id) return "";
  const shared = (["movies", "shows", "books", "hobbies", "sports"] as const).flatMap((k) => p.shelf[k].filter((t) => me.shelf[k].includes(t)));
  return shared.length ? `You both love ${list([...new Set(shared)])}` : "";
}

/** One line for a search result: what you share if there is anything, games first, or else what they play. */
export function shortText(p: Profile, me: Profile) {
  const play = playText(p, me);
  const { hobbies, sports } = p.shelf;
  return (play.startsWith("You both") ? play : loveText(p, me) || play) || (hobbies.length + sports.length ? `Into ${list([...sports, ...hobbies])}` : "");
}
