import { describe, expect, it } from "vitest";

import { removeTitleTitle } from "../components/remove-title-dialog";
import { settlementDialogTitle } from "../components/settlement-dialog";
import { expensePaymentLine } from "../shared-accounts/texts";
import { lineActionsLabel, reverseTitle } from "./card-entry-texts";
import { shortText } from "./text-limits";

const LONG = "a".repeat(201);
const CUT = `${"a".repeat(200)}…`;

describe("shortText", () => {
  it("keeps 200 characters and cuts what passes", () => {
    expect(shortText("a".repeat(200))).toBe("a".repeat(200));
    expect(shortText(LONG)).toBe(CUT);
  });

  it("counts an emoji as one character and never splits it", () => {
    expect(shortText("🌽".repeat(200))).toBe("🌽".repeat(200));
    expect(shortText("🌽".repeat(201))).toBe(`${"🌽".repeat(200)}…`);
  });

  it("cuts the description in titles and accessible names", () => {
    expect(removeTitleTitle({ description: LONG })).toBe(`Remover a conta ${CUT}?`);
    expect(settlementDialogTitle({ description: LONG })).toBe(`Dar baixa em ${CUT}`);
    expect(lineActionsLabel(LONG)).toBe(`Ações de ${CUT}`);
    expect(reverseTitle(LONG)).toBe(`Estornar ${CUT}?`);
    expect(expensePaymentLine(LONG, "Banco", "Fazenda", "01/01/2027")).toContain(`“${CUT}”`);
  });
});
