import { expect, it } from "vitest";

import { brokerageBody } from "../schemas/contract-schema";
import { rateText } from "./brokerage";

const rate = { kind: "percentage", value: "0.5" };

it("says the basis of a purchase's percentage and only sends the net", () => {
  expect(rateText(rate, "purchase", false)).toMatch(/do valor bruto de cada compra$/);
  expect(rateText(rate, "purchase", true)).toMatch(/do valor líquido de cada compra$/);
  expect(rateText(rate, "sale", false)).toMatch(/do valor de cada venda$/);
  const values = { broker_id: "b", rate: { kind: "percentage", percent: "0.5" } as const, due_on: null };
  expect(brokerageBody(values)).not.toHaveProperty("on_net");
  expect(brokerageBody({ ...values, on_net: true })).toHaveProperty("on_net", true);
});
