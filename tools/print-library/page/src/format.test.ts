import { expect, it } from "vitest";
import { ago, count } from "./format";

const DAY = 86_400;
const NOW = 1_797_508_800 * 1000; // 2026-12-17, noon UTC

it("counts barely, with plurals", () => {
  expect(count(1, "model")).toBe("1 model");
  expect(count(2, "model")).toBe("2 models");
  expect(count(2, "log entry", "log entries")).toBe("2 log entries");
  expect(count(1234, "word")).toBe("1,234 words");
});

it("says how long ago, short", () => {
  const at = (days: number) => NOW / 1000 - days * DAY;
  expect(ago(at(0.5), NOW)).toBe("today");
  expect(ago(at(7), NOW)).toBe("7d ago");
  expect(ago(at(90), NOW)).toBe("3mo ago");
  expect(ago(at(800), NOW)).toBe("2y ago");
  expect(ago(null, NOW)).toBe("no history");
});
