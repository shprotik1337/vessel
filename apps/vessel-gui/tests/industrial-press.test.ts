import assert from "node:assert/strict";
import test from "node:test";
import {
  archiveRef,
  catalogueNumber,
  editionNumber,
  issueNumber,
  longDate,
  recordCount,
  recordSide,
  toRoman,
  totalMinutes,
} from "../src/themes/industrial-press/edition.ts";

test("номер выпуска — день года и меняется раз в сутки", () => {
  assert.equal(issueNumber(new Date(2026, 0, 1, 0, 5)), 1);
  assert.equal(issueNumber(new Date(2026, 11, 31, 23, 59)), 365);
  assert.equal(issueNumber(new Date(2028, 11, 31)), 366);
  const morning = issueNumber(new Date(2026, 5, 14, 6));
  assert.equal(issueNumber(new Date(2026, 5, 14, 23)), morning);
  assert.equal(issueNumber(new Date(2026, 5, 15, 0, 1)), morning + 1);
});

test("год римскими цифрами", () => {
  assert.equal(toRoman(2026), "MMXXVI");
  assert.equal(toRoman(1994), "MCMXCIV");
});

test("номера изданий постоянны и одинаковой длины", () => {
  for (const id of ["", "a", "pl-1", "7f1c2d9e-0000-4000-8000-000000000000"]) {
    assert.match(editionNumber(id), /^\d{3}$/);
    assert.notEqual(editionNumber(id), "000");
    assert.match(catalogueNumber(id), /^VP-\d{4}$/);
    assert.equal(editionNumber(id), editionNumber(id));
  }
  assert.notEqual(editionNumber("pl-1"), editionNumber("pl-2"));
});

test("шифр поиска не зависит от регистра и пробелов по краям", () => {
  assert.match(archiveRef("Кино"), /^[0-9A-Z]{2}-[0-9A-Z]{3}$/);
  assert.equal(archiveRef(" Кино "), archiveRef("кино"));
  assert.equal(archiveRef("   "), "");
});

test("стороны пластинки чередуются с первой записи", () => {
  assert.deepEqual([0, 1, 2, 3].map(recordSide), ["A", "B", "A", "B"]);
});

test("длительность не выдумывается, если известна не у всех записей", () => {
  assert.equal(totalMinutes([{ duration_ms: 90_000 }, { duration_ms: 150_000 }]), 4);
  assert.equal(totalMinutes([{ duration_ms: 90_000 }, { duration_ms: null }]), null);
  assert.equal(totalMinutes([]), null);
});

test("склонение количества записей", () => {
  assert.equal(recordCount(1, true), "1 запись");
  assert.equal(recordCount(22, true), "22 записи");
  assert.equal(recordCount(111, true), "111 записей");
  assert.equal(recordCount(1, false), "1 record");
});

test("дата без «г.» на конце и с заглавной буквы", () => {
  assert.equal(longDate(new Date(2026, 11, 14), true), "14 декабря 2026");
  assert.equal(longDate(new Date(2026, 11, 14), true, true), "Понедельник, 14 декабря 2026");
  assert.equal(longDate(new Date(2026, 11, 14), false), "December 14, 2026");
});
