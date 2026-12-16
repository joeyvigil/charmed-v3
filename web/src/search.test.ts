import { expect, test } from "vitest";
import type { Me } from "./api";
import { apiQuery, distanceText, filterCount, peopleCount } from "./search";

const me = { city: "Richardson, TX", interested_in: ["Woman", "Nonbinary"] } as Me;
const query = (address: string, who = me) => apiQuery(new URLSearchParams(address), who);

test("starts with the people you're interested in", () => {
  expect(query("")).toBe("gender=Woman&gender=Nonbinary");
  expect(query("show=any")).toBe("");
  expect(query("show=Man")).toBe("gender=Man");
  expect(query("", { ...me, interested_in: [] })).toBe("");
});

test("passes on every filter", () => {
  expect(query("show=any&q=+hiking+&within=100&on=PC&messages=none&for=Dating&min=25&max=40&shelf=games%3AD%26D&shelf=sports%3ATennis")).toBe(
    "q=hiking&miles=100&platform=PC&messages=none&goal=Dating&youngest=25&oldest=40&shelf=games%3AD%26D&shelf=sports%3ATennis",
  );
});

test("leaves out what can't be used", () => {
  expect(query("show=any&min=2&max=400")).toBe("");
  expect(query("show=any&within=25", { ...me, city: "" })).toBe("");
});

test("counts the filters", () => {
  const count = (address: string) => filterCount(new URLSearchParams(address), me);
  expect(count("q=x&show=any")).toBe(0);
  expect(count("")).toBe(1);
  expect(count("show=any&min=20&max=30&within=25&shelf=games:a&shelf=books:b")).toBe(4);
});

test("rounds distances", () => {
  expect([null, 0, 9, 12, 93, 98, 187, 1687].map(distanceText)).toEqual([
    "", "under 10 miles", "under 10 miles", "10 miles", "95 miles", "100 miles", "190 miles", "1,690 miles",
  ]);
});

test("says how many people were found, up to 100", () => {
  expect(peopleCount(1)).toBe("1 person");
  expect(peopleCount(100)).toBe("100 people");
  expect(peopleCount(101)).toBe("100+ people");
});
