import { expect, it } from "vitest";
import { ago, bytes, count, dims, printTime } from "./format";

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

it("says a print time to the minute, marking a rough one", () => {
  expect(printTime(20)).toBe("1m");
  expect(printTime(3_600)).toBe("1h");
  expect(printTime(13_394)).toBe("3h 43m");
  expect(printTime(3_599)).toBe("1h");
  expect(printTime(107_000, true)).toBe("~29h 43m");
});

it("sizes files and models", () => {
  expect(bytes(812)).toBe("812 B");
  expect(bytes(1483)).toBe("1.5 KB");
  expect(bytes(12_400_000)).toBe("12 MB");
  expect(dims([20, 40.04, 8])).toBe("20.0 × 40.0 × 8.0 mm");
});
