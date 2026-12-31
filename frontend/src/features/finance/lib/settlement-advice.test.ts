import { describe, expect, it } from "vitest";

import { askToReverse } from "./settlement-advice";

describe("askToReverse", () => {
  it.each([
    ["Estorne as baixas antes.", "Peça a quem pode estornar as baixas antes."],
    ["Para mudar a taxa, estorne a baixa antes.", "Para mudar a taxa, peça a quem pode estornar a baixa antes."],
    [
      "Para estornar a medição, estorne antes as baixas.",
      "Para estornar a medição, peça a quem pode estornar antes as baixas.",
    ],
  ])("asks who can in place of telling to do it: %j", (told, asked) => {
    expect(askToReverse(told)).toBe(asked);
  });
});
