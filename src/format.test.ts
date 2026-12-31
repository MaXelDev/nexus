// Run with `npm test` (Node's built-in runner, TypeScript types stripped by Node).
import { test } from "node:test";
import assert from "node:assert/strict";
import { ago, esc, examWhen, healthLabel, isoWeek, resetText, tramRows, wmo, notionId } from "./format.ts";

test("esc neutralises HTML from mail subjects and Notion titles", () => {
  assert.equal(esc(`<img src=x onerror="alert(1)">'&`), "&#60;img src=x onerror=&#34;alert(1)&#34;&#62;&#39;&#38;");
});

test("isoWeek handles year boundaries", () => {
  const w = (d: string) => isoWeek(new Date(`${d}T12:00`));
  assert.equal(w("2026-11-15"), 46);
  assert.equal(w("2021-01-03"), 53); // Sunday still in the previous ISO year
  assert.equal(w("2024-12-30"), 1); // Monday already in the next ISO year
});

test("examWhen counts calendar days, across a DST change", () => {
  const now = new Date("2026-11-15T23:30");
  assert.equal(examWhen("2026-11-26", now), "Jeudi 26 nov · J-11");
  assert.equal(examWhen("2026-11-15", now), "Dimanche 15 nov · aujourd'hui");
  assert.equal(examWhen("2027-03-30", now), "Mardi 30 mars · J-135");
});

test("healthLabel thresholds match the Notion dashboard", () => {
  assert.deepEqual([80, 79, 60, 59].map(healthLabel), ["Bonne forme", "Correct", "Correct", "À surveiller"]);
});

test("wmo maps codes to label and icon, night aware", () => {
  assert.deepEqual(wmo(0, true), ["Ensoleillé", "sun"]);
  assert.deepEqual(wmo(0, false), ["Ciel dégagé", "moon"]);
  assert.deepEqual(wmo(3, true), ["Couvert", "cloud"]);
  assert.deepEqual(wmo(63, true), ["Pluie", "rain"]);
  assert.deepEqual(wmo(95, true), ["Orage", "storm"]);
});

test("tramRows groups by line+direction, keeps the next two, drops past ones", () => {
  const now = new Date("2026-11-15T16:00:00").getTime();
  const rows = tramRows([
    { line: "T4", direction: "Feyzin", at: "2026-11-15 16:09:00" },
    { line: "T1", direction: "Debourg", at: "2026-11-15 16:03:30" },
    { line: "T1", direction: "Debourg", at: "2026-11-15 15:50:00" }, // already gone
    { line: "T1", direction: "Debourg", at: "2026-11-15 16:00:20" },
    { line: "T1", direction: "Debourg", at: "2026-11-15 17:35:00" },
  ], now);
  assert.deepEqual(rows, [
    { line: "T1", dest: "Debourg", next: "Proche", after: "3 min" },
    { line: "T4", dest: "Feyzin", next: "9 min", after: "" },
  ]);
  assert.equal(tramRows([{ line: "T1", direction: "X", at: "2026-11-15 17:35:00" }], now)[0].next, "17h35");
  // A zone in the date (Transitous), and only the first lines to leave.
  const big = ["C", "B", "A"].map((line, i) => ({ line, direction: "X", at: new Date(now + (i + 1) * 300_000).toISOString() }));
  assert.deepEqual(tramRows(big, now, 2).map((r) => `${r.line} ${r.next}`), ["B 10 min", "C 5 min"]);
});

test("resetText switches from countdown to weekday after 24 h", () => {
  const now = Date.parse("2026-11-15T17:49:00+01:00");
  assert.equal(resetText("2026-11-15T19:59:59+00:00", now), "Réinitialisation dans 3 h 11");
  assert.equal(resetText("2026-11-15T16:59:00+00:00", now), "Réinitialisation dans 10 min");
  assert.equal(resetText("2026-11-19T14:59:59+00:00", now), "Réinitialisation jeudi à 15 h");
  assert.equal(resetText(null, now), "");
});

test("ago rounds down to minutes, hours, days", () => {
  const now = Date.parse("2026-11-15T18:00:00Z");
  assert.deepEqual(["2026-11-15T17:59:30Z", "2026-11-15T17:55:00Z", "2026-11-15T15:00:00Z", "2026-11-13T17:00:00Z", "bad"].map((t) => ago(t, now)),
    ["à l'instant", "il y a 5 min", "il y a 3 h", "il y a 2 j", "à l'instant"]);
});

test("notionId takes the database id out of a URL", () => {
  const id = "0123456789abcdef0123456789abcdef";
  assert.equal(notionId(`https://www.notion.so/me/${id}?v=ffffffffffffffffffffffffffffffff`), id);
  assert.equal(notionId(`https://www.notion.so/me/To-Do-${id}`), id);
  assert.equal(notionId(" 01234567-89ab-cdef-0123-456789abcdef "), id);
  assert.equal(notionId("abc"), "abc");
});
