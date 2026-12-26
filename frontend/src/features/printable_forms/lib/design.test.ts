import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { DOCUMENT_FONTS } from "../components/page/use-document-font";
import { aDefinition } from "../test/factories";
import { PRESETS, SWATCHES, designFields, designFrom, designOf, isAdjusted, limited, newHeader, parseAccent, readableOnPaper } from "./design";
import { bodyToDoc, docToBody } from "./editor/convert";

const DESIGNED = aDefinition({
  format: 2,
  style: PRESETS.campo,
  header: { logo: { source: "none" }, title: "CONTRATO", subtitle: null },
});

describe("the design of a document", () => {
  it("goes to the editor's document and back without touching the body", () => {
    const doc = bodyToDoc(DESIGNED.body, designFrom(DESIGNED));
    expect(designFields(designOf(doc))).toEqual({ format: 2, style: DESIGNED.style, header: DESIGNED.header });
    expect(docToBody(doc)).toEqual(DESIGNED.body);
    expect(designFields(designOf(bodyToDoc(aDefinition().body)))).toEqual({ format: 1 });
  });

  it("accepts only a color that reads on paper", () => {
    for (const { value } of SWATCHES) expect(readableOnPaper(value)).toBe(true);
    expect(readableOnPaper("#767676")).toBe(true);
    expect(readableOnPaper("#777777")).toBe(false);
    expect(parseAccent(" #1f6b3a ")).toBe("#1F6B3A");
    for (const wrong of ["1F6B3A", "#1F6", "#1F6B3G", ""]) expect(parseAccent(wrong)).toBeNull();
  });

  it("knows when the values differ from the chosen style", () => {
    for (const style of Object.values(PRESETS)) expect(isAdjusted(style)).toBe(false);
    expect(isAdjusted({ ...PRESETS.formal, spacing: "normal" })).toBe(true);
  });

  it("keeps a line inside its limit and starts the title from the template's name", () => {
    expect(limited("uma\r\nlinha", 60)).toBe("uma linha");
    expect(limited("com\ttab\u200b e\u00ad marca\ufeff", 60)).toBe("com tab e marca");
    expect(limited("é".repeat(61), 60)).toHaveLength(60);
    expect(newHeader("N".repeat(80), false).title).toHaveLength(60);
  });

  it("serves the same font files the engine prints with", () => {
    const hash = (file: string) => createHash("sha256").update(readFileSync(file)).digest("hex");
    for (const { files } of Object.values(DOCUMENT_FONTS)) {
      for (const name of Object.values(files)) {
        const served = path.resolve(process.cwd(), `public/fonts/documents/${name}.ttf`);
        const engine = path.resolve(process.cwd(), `../backend/crates/shared_kernel/src/typeset/fonts/${name}.ttf`);
        expect(hash(served), name).toBe(hash(engine));
      }
    }
  });
});
