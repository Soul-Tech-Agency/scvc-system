import { describe, expect, it } from "vitest";

import { aRow } from "./test-fixtures";
import {
  buildItems,
  confirmations,
  importCount,
  orderRows,
  pendingRows,
  signatureText,
  SIGNATURE_TEXTS,
} from "./row-model";

describe("import row model", () => {
  it("imports a new note and skips a repeated one", () => {
    const fresh = aRow({ id: "a" });
    const repeated = aRow({ id: "b", result_code: "duplicate_in_batch" });
    expect(buildItems([fresh, repeated], {})).toEqual([
      { file_id: "a", action: "import" },
      { file_id: "b", action: "skip" },
    ]);
    expect(importCount([fresh, repeated], {})).toBe(1);
  });

  it("honours the member's skip", () => {
    expect(buildItems([aRow({ id: "a" })], { a: { skip: true } })).toEqual([{ file_id: "a", action: "skip" }]);
  });

  it("imports a removed note only when restoring is checked", () => {
    const removed = aRow({ id: "r", result_code: "removed" });
    expect(buildItems([removed], {})).toEqual([{ file_id: "r", action: "skip" }]);
    expect(buildItems([removed], { r: { restore: true } })).toEqual([
      { file_id: "r", action: "import", restore: true },
    ]);
    expect(confirmations([removed], { r: { restore: true } })[0]?.text).toBe("nota 4821: restaurada");
  });

  it("needs the unverified-signature choice as well as the removed one", () => {
    const row = aRow({ id: "r", result_code: "removed", signature: "invalid", signature_problem: "digest_mismatch" });
    expect(buildItems([row], { r: { restore: true } })).toEqual([{ file_id: "r", action: "skip" }]);
    expect(buildItems([row], { r: { restore: true, keepSignature: true } })).toEqual([
      { file_id: "r", action: "import", restore: true, keep_unverified_signature: true },
    ]);
  });

  it("lists undecided rows as pending", () => {
    const pdf = aRow({ id: "p", media: "pdf", result_code: "pdf_pending" });
    expect(pendingRows([pdf], {}).map((row) => row.id)).toEqual(["p"]);
    expect(pendingRows([pdf], { p: { skip: true } })).toEqual([]);
  });

  it("puts zip entries under their zip and hides discarded rows", () => {
    const zip = aRow({ id: "z", media: "zip", status: "expanded" });
    const entry = aRow({ id: "e", parent_file_id: "z" });
    const other = aRow({ id: "o" });
    const gone = aRow({ id: "g", status: "discarded" });
    expect(orderRows([entry, other, zip, gone]).map((row) => row.id)).toEqual(["o", "z", "e"]);
  });

  it("gives each signature verdict its own text (AC-35)", () => {
    expect(signatureText({ signature: "invalid", signature_problem: "digest_mismatch" })).toBe(SIGNATURE_TEXTS.tampered);
    expect(signatureText({ signature: "valid_unchained", signature_problem: null })).toBe(SIGNATURE_TEXTS.untrusted);
    expect(signatureText({ signature: "absent", signature_problem: null })).toBe(SIGNATURE_TEXTS.absent);
  });
});
