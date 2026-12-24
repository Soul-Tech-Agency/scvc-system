import { expect, test } from "@playwright/test";

import { aTicket } from "@/features/weighing/test/factories";

import type { Handlers } from "./support/mock-api";
import { expectAccessible, openAs, weighing } from "./weighing-mock";

const reverted = aTicket({ id: "w1", scale_code: "251", stock_status: "reverted", stock_movement_id: null });
const aboveLimit = { ...reverted, gross_weight_kg: 132_500, net_weight_kg: 118_000 };

function correcting(ticket: typeof reverted) {
  const sent: unknown[] = [];
  const correction: Handlers = {
    "GET /tickets/*": () => ({ status: 200, body: { data: ticket } }),
    "PATCH /tickets/*": (request) => {
      sent.push(request.postDataJSON());
      return { status: 200, body: { data: { ...ticket, corrected: true } } };
    },
  };
  return { sent, handlers: weighing(correction) };
}

test("a scale ticket corrected to 60.000 kg or more asks for the confirmation, and above 100.000 kg is refused", async ({
  page,
}) => {
  const { sent, handlers } = correcting(reverted);
  await openAs(page, "/balanca/tickets/w1/corrigir", handlers);
  const gross = page.getByRole("textbox", { name: "Peso bruto" });
  const save = page.getByRole("button", { name: "Salvar correção" });

  await gross.fill("132500");
  await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Peso digitado errado");
  await save.click();
  await expect(page.getByText("O peso bruto não pode passar de 100.000 kg.")).toBeVisible();
  await expect(gross).toBeFocused();

  await gross.fill("60000");
  await save.click();
  const dialog = page.getByRole("alertdialog", { name: /Confirmar o peso bruto de 60\.000\skg\?/ });
  await expect(dialog).toContainText("Confira se você não digitou um número a mais. O limite é 100.000 kg.");
  await expectAccessible(page);
  expect(sent).toEqual([]);
  await dialog.getByRole("button", { name: "Confirmar e salvar" }).click();

  await expect(page.getByText(/^Ticket corrigido/)).toBeVisible();
  expect(sent).toEqual([{ gross_weight_kg: 60_000, weight_confirmed: true, reason: "Peso digitado errado" }]);
});

test("an old ticket above the limit still has its plate corrected", async ({ page }) => {
  const { sent, handlers } = correcting(aboveLimit);
  await openAs(page, "/balanca/tickets/w1/corrigir", handlers);

  await page.getByRole("textbox", { name: /^Placa do cavalo/ }).fill("XYZ9A87");
  await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Placa errada");
  await page.getByRole("button", { name: "Salvar correção" }).click();

  await expect(page.getByText(/^Ticket corrigido/)).toBeVisible();
  expect(sent).toEqual([{ tractor_plate: "XYZ9A87", reason: "Placa errada" }]);
});
