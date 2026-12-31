import { describe, expect, it } from "vitest";

import { diffRows, fieldDisplay, flattenState, recordName } from "./audit-fields";

describe("restricted values in audit fields", () => {
  it("shows the marker as restricted whatever the kind of the field", () => {
    for (const key of ["phone", "document", "cost", "value", "price", "zip", "role", "types", "kind", "other"]) {
      expect(fieldDisplay([key], "[restricted]")).toEqual({ type: "restricted" });
    }
    expect(fieldDisplay(["holder", 0, "document"], "[restricted]")).toEqual({ type: "restricted" });
  });

  it("tells the ids of the other company's line of a movement from what the reader may not see", () => {
    for (const key of ["product_id", "owner_id", "harvest_id"]) {
      expect(fieldDisplay(["lines", 1, key], "[restricted]")).toEqual({ type: "other_company" });
      expect(fieldDisplay(["lines", 1, key], null)).toEqual({ type: "empty" });
      expect(fieldDisplay([key], "[restricted]")).toEqual({ type: "restricted" });
    }
    expect(fieldDisplay(["lines", 1, "notes"], "[restricted]")).toEqual({ type: "restricted" });
  });

  it("tells the balance the other company was left with from what the reader may not see", () => {
    for (const key of ["product_id", "owner_id", "harvest_id", "quantity"]) {
      expect(fieldDisplay(["negative_balances", 0, key], "[restricted]")).toEqual({ type: "other_company" });
    }
    expect(fieldDisplay(["lines", 0, "quantity"], "[restricted]")).toEqual({ type: "restricted" });
  });

  it("shows text that only looks like the marker as it came", () => {
    expect(fieldDisplay(["note"], "[Restricted]")).toEqual({ type: "text", text: "[Restricted]" });
    expect(fieldDisplay(["note"], " [restricted]")).toEqual({ type: "text", text: " [restricted]" });
    expect(fieldDisplay(["note"], "[restricted] de novo")).toEqual({ type: "text", text: "[restricted] de novo" });
    expect(fieldDisplay(["note"], "restricted")).toEqual({ type: "text", text: "restricted" });
  });

  it("joins a restricted item of a list with the others, after the words of its code", () => {
    expect(fieldDisplay(["types"], ["producer", "[restricted]"])).toEqual({
      type: "text",
      text: "Produtor, Dado restrito",
    });
    expect(fieldDisplay(["types"], ["[restricted]"])).toEqual({ type: "text", text: "Dado restrito" });
  });

  it("lists a restricted field of a list of objects as changed, one row per item", () => {
    const state = {
      name: "Conta",
      accounts: [
        { bank: "001", key: "[restricted]" },
        { bank: "237", key: "[restricted]" },
      ],
    };
    const rows = diffRows(state, state);
    expect(rows.map((row) => [row.path.join("."), row.changed])).toEqual([
      ["name", false],
      ["accounts.0.bank", false],
      ["accounts.0.key", true],
      ["accounts.1.bank", false],
      ["accounts.1.key", true],
    ]);
  });

  it("lists a restricted field as changed when it exists on one side only", () => {
    expect(diffRows({ name: "A" }, { name: "A", pix_key: "[restricted]" }).map((row) => row.changed)).toEqual([
      false,
      true,
    ]);
    expect(diffRows({ name: "A", pix_key: "[restricted]" }, { name: "A" }).map((row) => row.changed)).toEqual([
      false,
      true,
    ]);
  });

  it("lists a list that holds a restricted item as changed", () => {
    expect(diffRows({ keys: ["a", "[restricted]"] }, { keys: ["a", "[restricted]"] })[0].changed).toBe(true);
    expect(diffRows({ keys: ["a", "b"] }, { keys: ["a", "b"] })[0].changed).toBe(false);
  });

  it("keeps a null at a protected path as unchanged, since nothing was hidden", () => {
    const rows = diffRows({ name: "A", pix_key: null }, { name: "A", pix_key: null });
    expect(rows.map((row) => [row.path.join("."), row.changed])).toEqual([
      ["name", false],
      ["pix_key", false],
    ]);
    expect(fieldDisplay(["pix_key"], null)).toEqual({ type: "empty" });
  });

  it("keeps an equal field that is not restricted as unchanged", () => {
    const rows = diffRows(
      { name: "[Restricted]", note: "[restricted] x", pix_key: "[restricted]" },
      { name: "[Restricted]", note: "[restricted] x", pix_key: "[restricted]" },
    );
    expect(rows.map((row) => [row.path.join("."), row.changed])).toEqual([
      ["name", false],
      ["note", false],
      ["pix_key", true],
    ]);
  });

  it("flattens a restricted object marker as one value", () => {
    expect(flattenState({ holder: "[restricted]", bank: { code: "001" } }).map((entry) => entry.path.join("."))).toEqual([
      "holder",
      "bank.code",
    ]);
  });

  it("names the record as restricted when the last data holds the marker as its name", () => {
    expect(recordName({ name: "[restricted]" }, null)).toEqual({ type: "restricted" });
    expect(recordName(null, { name: "[restricted]" })).toEqual({ type: "restricted" });
    expect(recordName({ name: "[restricted]" }, { name: "[restricted]", pix_key: "[restricted]" })).toEqual({
      type: "restricted",
    });
  });

  it("names the record by its real name when only other fields are restricted", () => {
    expect(recordName({ name: "Conta", pix_key: "[restricted]" }, { name: "Conta", pix_key: "[restricted]" })).toEqual({
      type: "name",
      text: "Conta",
    });
  });

  it("does not name the record by text that only looks like the marker", () => {
    expect(recordName(null, { name: "[Restricted]" })).toEqual({ type: "name", text: "[Restricted]" });
    expect(recordName(null, { name: "restricted" })).toEqual({ type: "name", text: "restricted" });
  });

  it("does not take a field called restricted for a restricted value", () => {
    expect(recordName(null, { restricted: "[restricted]" })).toBeNull();
    expect(diffRows({ restricted: false }, { restricted: false })[0].changed).toBe(false);
  });
});
