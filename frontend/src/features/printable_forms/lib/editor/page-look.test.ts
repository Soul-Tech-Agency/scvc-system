import { describe, expect, it } from "vitest";

import type { BodyBlock } from "../../api/types";
import { bodyPositions, bodyToDoc } from "./convert";
import { closingStart, pageMarks, sectionBoxes } from "./page-look";

const title = (text: string): BodyBlock => ({ type: "heading", level: 1, align: "left", content: [{ type: "text", text }] });
const paragraph = (text: string, align: "justify" | "right" = "justify"): BodyBlock => ({
  type: "paragraph",
  align,
  content: text ? [{ type: "text", text }] : [],
});
const list: BodyBlock = { type: "list", style: "numbered", align: "left", items: [{ content: [{ type: "text", text: "a" }] }, { content: [{ type: "text", text: "b" }] }] };

describe("the frames of the sections", () => {
  it("go from a title to the next one, a page break or the place and date", () => {
    const doc = bodyToDoc([paragraph("antes"), title("1"), paragraph("a"), list, title("2"), { type: "page_break" }, paragraph("solto"), title("3"), paragraph("b"), paragraph("data", "right")]);
    expect([...sectionBoxes(doc, true).values()]).toEqual(["start", "middle", "middle", "end", "only", "start", "end"]);
    expect([...sectionBoxes(doc, false).values()].slice(-3)).toEqual(["start", "middle", "end"]);
  });

  it("start the closing at the right-aligned and empty paragraphs before the signatures", () => {
    const doc = bodyToDoc([paragraph("fim"), paragraph(""), paragraph("data", "right"), paragraph("")]);
    expect(closingStart(doc, true)).toBe(1);
    expect(closingStart(doc, false)).toBe(4);
  });
});

describe("the ends of the pages", () => {
  const doc = bodyToDoc([title("1"), list, paragraph("a"), paragraph("b")]);
  const at = bodyPositions(doc);

  it("come before the block that starts the page, counting a list as one block", () => {
    expect(at).toHaveLength(4);
    expect(pageMarks(doc, ["body.0", "body.2", "signatures"])).toEqual([
      { pos: at[2], page: 1, crossing: false },
      { pos: doc.content.size, page: 2, crossing: false },
    ]);
  });

  it("go beside the block that crosses the page", () => {
    expect(pageMarks(doc, ["body.0", null, "body.3"])).toEqual([
      { pos: at[2], page: 1, crossing: true },
      { pos: at[3], page: 2, crossing: false },
    ]);
    expect(pageMarks(doc, ["body.0", null, null])).toEqual([{ pos: at[3], page: 1, crossing: true }]);
  });

  it("ignore a place that isn't in the text", () => {
    expect(pageMarks(doc, [null, "body.9"])).toEqual([{ pos: at[3], page: 1, crossing: true }]);
    expect(pageMarks(doc, [])).toEqual([]);
  });
});
