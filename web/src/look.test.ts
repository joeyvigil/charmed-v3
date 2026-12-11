import { describe, expect, it } from "vitest";
import { contrast } from "./contrast";
import css from "./styles.css?raw";

// The site's own colors, from the top of styles.css: light-dark(Charmed, Dark).
const colors = Object.fromEntries(
  [...css.matchAll(/--([\w-]+): light-dark\((#\w+), (#\w+)\)/g)].map(([, name, light, dark]) => [name, { light, dark }]),
);
const expand = (hex: string) => (hex.length === 4 ? `#${[...hex.slice(1)].map((c) => c + c).join("")}` : hex);

describe.each(["light", "dark"] as const)("the %s look", (mode) => {
  const c = (name: string) => expand(colors[name]![mode]);
  it("has every color in both looks", () => {
    expect(Object.keys(colors)).toEqual(expect.arrayContaining(["ink", "soft-ink", "page", "surface", "blush", "rose", "petal", "mist", "chip", "line", "hero", "focus"]));
  });
  it.each([
    ["ink", "page"], ["ink", "surface"], ["ink", "blush"], ["ink", "rose"], ["ink", "petal"], ["ink", "mist"], ["ink", "chip"],
    ["ink", "hero"], ["page", "ink"], ["soft-ink", "page"], ["soft-ink", "surface"], ["soft-ink", "petal"], ["soft-ink", "mist"],
  ])("%s text is readable on %s", (text, on) => {
    expect(contrast(c(text), c(on))).toBeGreaterThanOrEqual(4.5);
  });
  it.each([["line", "page"], ["line", "surface"], ["focus", "page"], ["focus", "surface"]])("%s stands out from %s", (a, b) => {
    expect(contrast(c(a), c(b))).toBeGreaterThanOrEqual(3);
  });
});
