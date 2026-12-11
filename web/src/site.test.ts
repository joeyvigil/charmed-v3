import { expect, it } from "vitest";
import { LEGAL } from "./site";

// The pages can't stop saying "Draft" while they show placeholders (charmed.lol LLC doesn't exist yet) or blanks.
it("only drops the draft banner with real details", () => {
  if (LEGAL.draft) return;
  expect(LEGAL.placeholders).toEqual([]);
  for (const value of Object.values(LEGAL)) expect(value).not.toBe("");
});
