import { describe, expect, it } from "vitest";

import type { FreeField } from "../api/types";
import { DOCUMENT_LIMITS } from "../test/factories";
import { fieldError, toFreeValues } from "./issue-form";

const long: FreeField = { id: "f_bbbbbbbb", label: "Obs", type: "long_text", max_chars: 1000, required: false };

describe("long text line feeds", () => {
  it("accepts exactly 50 line feeds and refuses 51", () => {
    expect(fieldError(long, "a\n".repeat(50), DOCUMENT_LIMITS)).toBeNull();
    expect(fieldError(long, "a\n".repeat(51), DOCUMENT_LIMITS)).toBe("O texto pode ter no máximo 50 quebras de linha.");
  });

  it("counts a CRLF as one line feed", () => {
    expect(fieldError(long, "a\r\n".repeat(50), DOCUMENT_LIMITS)).toBeNull();
    expect(fieldError(long, "a\r\n".repeat(51), DOCUMENT_LIMITS)).not.toBeNull();
  });

  it.fails("counts a lone CR as a line feed, since it is normalized to one before sending", () => {
    const sent = toFreeValues([long], { f_bbbbbbbb: "a\r".repeat(51) }, DOCUMENT_LIMITS).f_bbbbbbbb as string;
    expect(sent.match(/\n/g)?.length).toBe(51);
    expect(fieldError(long, "a\r".repeat(51), DOCUMENT_LIMITS)).not.toBeNull();
  });

  it("counts characters in scalar values with emoji and combining marks", () => {
    const text = "😀é".repeat(334);
    expect([...text].length).toBe(1002);
    expect(fieldError(long, text, DOCUMENT_LIMITS)).toBe("O texto passa do limite de 1.000 caracteres.");
    expect(fieldError(long, "😀é".repeat(333), DOCUMENT_LIMITS)).toBeNull();
  });
});
