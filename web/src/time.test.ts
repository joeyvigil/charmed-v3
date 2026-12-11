import { expect, test } from "vitest";
import { whenText } from "./time";

test("says when, as briefly as it can", () => {
  const now = new Date(2026, 11, 11, 15, 0);
  const at = (...parts: [number, number, number, number?, number?]) => new Date(...parts).toISOString();
  expect(whenText(at(2026, 11, 11, 9, 5), now)).toBe("9:05 AM");
  expect(whenText(at(2026, 11, 10, 23, 59), now)).toBe("Yesterday");
  expect(whenText(at(2026, 11, 7, 12), now)).toBe("Monday");
  expect(whenText(at(2026, 10, 30, 12), now)).toBe("Nov 30");
  expect(whenText(at(2025, 11, 30, 12), now)).toBe("Dec 30, 2025");
});
