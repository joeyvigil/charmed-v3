import { describe, expect, it } from "vitest";
import type { Profile } from "./api";
import { goalText, list, loveText, playText, spines, themeOf } from "./profile";
import themes from "./themes.json";

const person = (id: string, shelf: Partial<Profile["shelf"]> = {}, more: Partial<Profile> = {}): Profile => ({
  id, name: id, age: 30, gender: null, city: "", bio: "", looking_for: [], platforms: [], hobbies: [],
  pets: null, kids: null, drinking: null, theme: "Charmed", photos: [], miles: null, shelf: { games: [], movies: [], shows: [], books: [], ...shelf }, ...more,
});

function contrast(a: string, b: string) {
  const light = (hex: string) => {
    const [r = 0, g = 0, b = 0] = [1, 3, 5]
      .map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
      .map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const [hi = 0, lo = 0] = [light(a), light(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

describe("themes", () => {
  it("has the default and 50 more, with unique names", () => {
    expect(new Set(themes.map((t) => t.name)).size).toBe(51);
    expect(themeOf("no such theme").name).toBe("Charmed");
  });
  it.each(themes.map((t) => [t.name, t] as const))("%s is readable", (_, t) => {
    const pairs = [[t.fg, t.bg], [t.soft, t.bg], [t.onBand, t.band], ...t.spines] as [string, string][];
    for (const [a, b] of pairs) expect(contrast(a, b)).toBeGreaterThanOrEqual(4.49);
  });
});

describe("shelf", () => {
  it("keeps the longest allowed title on its spine", () => {
    const [s] = spines(["W".repeat(26)], 136, themeOf("Nord"), 0);
    expect(s!.height).toBeLessThanOrEqual(212);
    expect(s!.size).toBeGreaterThanOrEqual(13);
  });
});

describe("what two people share", () => {
  const me = person("me", { games: ["Hades", "Catan"], books: ["Dune"] });
  it("compares each kind with the same kind", () => {
    const them = person("them", { games: ["Catan", "Celeste"], movies: ["Dune"] });
    expect(playText(them, me)).toBe("You both play Catan");
    expect(loveText(them, me)).toBe("");
    expect(loveText(person("x", { books: ["Dune"] }), me)).toBe("You both love Dune");
  });
  it("doesn't compare you with yourself", () => {
    expect(playText(me, me)).toBe("Plays Hades and Catan");
    expect(loveText(me, me)).toBe("");
  });
  it("writes lists the way people do", () => {
    expect(list(["a", "b", "c"])).toBe("a, b and c");
    expect(goalText(person("x", {}, { looking_for: ["Dating", "Friends"] }))).toBe("Looking for dating or friends");
  });
});
