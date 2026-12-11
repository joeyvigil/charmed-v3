import { expect, it } from "vitest";
import { LEGAL } from "./site";

// charmed.lol LLC doesn't exist yet. The pages can't stop saying "Draft" until it does, or until they name whoever
// really runs Charmed.
it("only drops the draft banner with real details", () => {
  if (LEGAL.draft) return;
  expect(LEGAL.operator).not.toBe("charmed.lol LLC");
  for (const value of Object.values(LEGAL)) expect(value).not.toBe("");
});
