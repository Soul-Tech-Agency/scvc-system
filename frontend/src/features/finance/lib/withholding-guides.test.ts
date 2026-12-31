import { expect, it } from "vitest";

import { guidesCountText, inForceLabel, isEmptiedGuide } from "./withholding-guides";

it("counts the guides, and the estornadas only when there is one", () => {
  expect(guidesCountText(1, 0)).toBe("1 guia");
  expect(guidesCountText(3, 0)).toBe("3 guias");
  expect(guidesCountText(3, 1)).toBe("3 guias, 1 estornada");
  expect(guidesCountText(4, 2)).toBe("4 guias, 2 estornadas");
});

it("says whether the total is of one month or of a longer period", () => {
  expect(inForceLabel("2026-11-01", "2026-11-30")).toBe("Em vigor no mês");
  expect(inForceLabel("2026-11-20", "2026-12-19")).toBe("Em vigor no período");
  expect(inForceLabel("2025-11-01", "2026-11-30")).toBe("Em vigor no período");
});

it("takes only a month's guide closed by reversals as emptied", () => {
  expect(isEmptiedGuide({ origin: "monthly_withholding", status: "reversed" })).toBe(true);
  expect(isEmptiedGuide({ origin: "monthly_withholding", status: "settled" })).toBe(false);
  expect(isEmptiedGuide({ origin: "sale", status: "reversed" })).toBe(false);
});
