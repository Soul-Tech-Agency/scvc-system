import { expect, test } from "@playwright/test";

import { aTicket, aTicketDiscount } from "@/features/weighing/test/factories";
import { pageOf } from "@/test/factories";

import type { Handlers } from "./support/mock-api";
import { expectAccessible, isDesktop, notFound, openAs, weighing } from "./weighing-mock";

const finalWeight = aTicket({
  id: "f1",
  scale_code: "250",
  gross_weight_kg: 49_300,
  tare_weight_kg: 15_000,
  net_weight_kg: 34_300,
  discount_weight_kg: "857.5",
  final_weight_kg: "33442.5",
  stock_weight_kg: "33442.5",
  discounts: [aTicketDiscount({ discount_percentage: "2.5", weight_kg: "857.5" })],
});
const sentBefore = aTicket({ id: "f2", scale_code: "249", stock_weight_kg: null });
const byScale = aTicket({
  id: "f3",
  scale_code: "248",
  corrected: true,
  corrections: [
    { corrected_at: "2026-10-14T17:40:00Z", user_id: null, user_name: null, reason: "Reenvio da balança", fields: ["discounts"] },
  ],
});
const reverted = aTicket({ id: "f4", scale_code: "247", stock_status: "reverted", stock_movement_id: null });
const all = [finalWeight, sentBefore, byScale, reverted];

const handlers = (extra: Handlers = {}) =>
  weighing({
    "GET /tickets": () => ({ status: 200, body: pageOf(all, 20) }),
    "GET /tickets/*": (_request, [id]) => {
      const ticket = all.find((each) => each.id === id);
      return ticket ? { status: 200, body: { data: ticket } } : notFound();
    },
    ...extra,
  });

test("shows the final weight with its fraction as the stock weight", { tag: "@visual" }, async ({ page }) => {
  await openAs(page, "/balanca/tickets/f1", handlers());

  await expect(page.getByText("O estoque usa o peso final: o líquido menos os descontos.")).toBeVisible();
  await expect(page.getByText("33.442,5 kg").first()).toBeVisible();
  await expect(page.getByText("Peso do estoque").first()).toBeVisible();
  await expect(page.getByText("Lançado pelo peso líquido (regra anterior).")).toHaveCount(0);
  await expectAccessible(page);
});

test("marks a ticket sent before the rule as posted at its net weight", { tag: "@visual" }, async ({ page }) => {
  await openAs(page, "/balanca/tickets/f2", handlers());

  await expect(page.getByText("Lançado pelo peso líquido (regra anterior).").first()).toBeVisible();
  await expect(page.getByText(/Para o estoque usar o peso final \(17\.460\skg\), desfaça o lançamento/)).toBeVisible();
  await expectAccessible(page);
});

test("lists Final as the weight the stock uses and flags tickets sent before", { tag: "@visual" }, async ({ page }) => {
  test.skip(!isDesktop(page), "The Final column and its mark show from 1024 px.");
  await openAs(page, "/balanca/tickets", handlers());

  await expect(page.getByRole("link", { name: "250" }).first()).toBeVisible();
  await expect(page.getByText("lançado pelo líquido").first()).toBeVisible();
  await expectAccessible(page);
});

test("shows a correction made by the scale", { tag: "@visual" }, async ({ page }) => {
  await openAs(page, "/balanca/tickets/f3", handlers());

  await expect(page.getByText(/Corrigido pela balança em 14\/10\/2026/)).toBeVisible();
  await expect(page.getByRole("heading", { level: 2, name: "Histórico (1)" })).toBeVisible();
  await expect(
    page.getByRole("list", { name: "Histórico do ticket, da mais recente para a mais antiga" }).getByText(/^Alterado na balança em /),
  ).toBeVisible();
  await expectAccessible(page);
});

test("corrects a discount with decimals and sends it as a decimal string", async ({ page }) => {
  let body: unknown = null;
  await openAs(
    page,
    "/balanca/tickets/f4/corrigir",
    handlers({
      "PATCH /tickets/*": (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: reverted } };
      },
      "POST /tickets/*/repost": () => ({ status: 200, body: { data: reverted } }),
    }),
  );

  const weight = page.getByRole("textbox", { name: "Peso descontado" });
  await weight.fill("857,5");
  await weight.blur();
  await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Desconto da umidade");
  await page.getByRole("button", { name: /^Salvar (correção|e relançar)$/ }).first().click();
  await expect(page.getByText(/^Ticket corrigido/)).toBeVisible();
  expect(body).toMatchObject({ discounts: [{ weight_kg: "857.5" }] });
});
