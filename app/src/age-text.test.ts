import { expect, it } from "vitest";
import { ageText } from "./age-text.ts";

const NOW = new Date(2026, 11, 25, 12, 0);
const since = (month: number, day: number, hour: number, year = 2026) =>
  (NOW.getTime() - new Date(year, month, day, hour).getTime()) / 1000;

it.each([
  ["just now", 20],
  ["1 minute ago", 90],
  ["2 minutes ago", 150],
  ["3 hours ago", since(11, 25, 9)],
  ["yesterday", since(11, 24, 23)],
  ["12 Dec", since(11, 12, 12)],
  ["31 Dec 2025", since(11, 31, 12, 2025)],
])("says %j", (words, age) => {
  expect(ageText(age, NOW)).toBe(words);
});
