import type { Me } from "./api";

/*
 * The filters live in the page's address, so going back, reloading or bookmarking keeps them:
 * q, show (genders with commas, or "any"), within, on, messages, for, min, max and any number of
 * shelf, such as "movies:Dune".
 */

/** Who to show until you pick something: the people you said you're interested in. */
export const usualShow = (me: Me) => (me.interested_in.length ? me.interested_in.join(",") : "any");

export const showOf = (filters: URLSearchParams, me: Me) => filters.get("show") ?? usualShow(me);

/** Ages that are still being typed, such as "2", are left out. */
function age(text: string | null) {
  const n = Number(text);
  return Number.isInteger(n) && n >= 18 && n <= 99 ? String(n) : "";
}

/** The same search in the API's words. */
export function apiQuery(filters: URLSearchParams, me: Me) {
  const api = new URLSearchParams();
  const add = (name: string, value: string | null) => value && api.append(name, value);
  add("q", filters.get("q")?.trim() ?? "");
  const show = showOf(filters, me);
  if (show !== "any") for (const gender of show.split(",")) add("gender", gender);
  if (me.city) add("miles", filters.get("within"));
  add("platform", filters.get("on"));
  add("messages", filters.get("messages"));
  add("goal", filters.get("for"));
  add("youngest", age(filters.get("min")));
  add("oldest", age(filters.get("max")));
  for (const item of filters.getAll("shelf")) add("shelf", item);
  return api.toString();
}

/** Counts what's behind the Filters button. The text box is always in view. */
export function filterCount(filters: URLSearchParams, me: Me) {
  const set = ["within", "on", "messages", "for"].filter((k) => filters.get(k)).length;
  const ages = age(filters.get("min")) || age(filters.get("max")) ? 1 : 0;
  return set + ages + (showOf(filters, me) === "any" ? 0 : 1) + filters.getAll("shelf").length;
}

/** Cities are big, so exact miles would promise too much. */
export function distanceText(miles: number | null) {
  if (miles === null) return "";
  if (miles < 10) return "under 10 miles";
  const step = miles < 100 ? 5 : 10;
  return `${(Math.round(miles / step) * step).toLocaleString("en-US")} miles`;
}

/** A search shows this many people at most. The API refuses to go further (`UP_TO` in people.rs). */
export const UP_TO = 1000;

/** How many people a search found. The API counts only up to 101: counting everyone takes as long as finding them all. */
export function peopleCount(total: number) {
  if (total > 100) return "100+ people";
  return `${total.toLocaleString("en-US")} ${total === 1 ? "person" : "people"}`;
}
