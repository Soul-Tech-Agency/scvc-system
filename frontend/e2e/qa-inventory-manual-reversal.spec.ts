import { expect, test, type Page } from "@playwright/test";

import { aMovement, aMovementLine } from "@/test/factories";

import { expectAccessible, openFinance, reply } from "./inventory-finance-mock";
import { waitForAnimations } from "./support/axe";
import { owner } from "./support/mock-api";

// QA: refusals inside the manual-reversal dialog, in a real browser (desktop + mobile).

const scoreExit = aMovement({
  id: "m7",
  company_id: owner.id,
  kind: "exit",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  used_in_harvest_id: "h1",
  used_in_harvest_name: "Soja 2026/27",
  lines: [
    aMovementLine({
      company_id: owner.id,
      product_name: "Score Flexi",
      category: "agrochemical",
      subcategory: "fungicide",
      unit: "liter",
      harvest_id: null,
      harvest_name: null,
      quantity: -10_000,
      cost: -274_017,
    }),
  ],
});

const companyIncrease = aMovement({
  id: "m9",
  company_id: owner.id,
  kind: "adjustment",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  lines: [aMovementLine({ company_id: owner.id, owner_id: null, owner_name: null, harvest_name: "Soja 2025/26", quantity: 10_000_000 })],
});

async function openManualDialog(page: Page, name: string) {
  await page.getByRole("button", { name: "Estornar" }).click();
  const dialog = page.getByRole("dialog", { name });
  await expect(dialog).toBeVisible();
  await waitForAnimations(page);
  return dialog;
}

test.describe("QA: estorno de um movimento manual, recusas", () => {
  test("closing in force: stays in the dialog with the position link, Motivo kept, then Cancelar", { tag: "@visual" }, async ({ page }) => {
    const bodies: string[] = [];
    await openFinance(page, "/estoque/movimentos/m7", {
      "GET /movements/*": () => reply({ data: scoreExit }),
      "POST /movements/*/reverse": (request) => {
        bodies.push(request.postData() ?? "");
        return reply(
          {
            error: {
              code: "harvest_closing_in_force",
              field: null,
              harvest_id: "h1",
              message: "A safra Soja 2026/27 está fechada. Reabra o fechamento da safra antes de estornar este movimento.",
            },
          },
          422,
        );
      },
    });

    const dialog = await openManualDialog(page, "Estornar a saída de Score Flexi?");
    const reason = dialog.getByRole("textbox", { name: /Motivo do estorno/ });
    await reason.fill("Lançada na safra errada");
    await dialog.getByRole("button", { name: "Estornar" }).click();

    const alert = dialog.getByRole("alert");
    await expect(alert).toContainText("A safra Soja 2026/27 está fechada.");
    await expect(alert.getByRole("link", { name: "Ver a posição da safra" })).toHaveAttribute(
      "href",
      /\/comercial\/posicao-da-safra\?safra=h1$/,
    );
    await expect(reason).toHaveValue("Lançada na safra errada");
    await expect(alert).toBeInViewport({ ratio: 1 });
    await expect(dialog.getByRole("button", { name: "Estornar" })).toBeInViewport({ ratio: 1 });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeInViewport({ ratio: 1 });
    await expectAccessible(page);
    expect(bodies.map((body) => JSON.parse(body))).toEqual([{ reason: "Lançada na safra errada" }]);

    await dialog.getByRole("button", { name: "Cancelar" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("button", { name: "Estornar" })).toBeFocused();
  });

  test("company stock refusal: numbers shown, no confirmation step, dialog usable on a narrow screen", { tag: "@visual" }, async ({ page }) => {
    await openFinance(page, "/estoque/movimentos/m9", {
      "GET /movements/*": () => reply({ data: companyIncrease }),
      "POST /movements/*/reverse": () =>
        reply(
          {
            error: {
              code: "insufficient_stock",
              field: "lines.0.quantity",
              message: "Saldo insuficiente no estoque da companhia.",
              balance: {
                index: 0,
                line: 0,
                product_id: "p1",
                owner_id: null,
                harvest_id: "h1",
                unit: "kilogram",
                current: 4_000_000,
                resulting: -6_000_000,
              },
            },
          },
          422,
        ),
    });

    const dialog = await openManualDialog(page, "Estornar o ajuste de Soja?");
    await dialog.getByRole("button", { name: "Estornar" }).click();

    const alert = dialog.getByRole("alert");
    await expect(alert).toContainText("Saldo insuficiente no estoque da companhia.");
    await expect(alert).toContainText("Depois do estorno ficaria em −100,00 sc (−6.000 kg).");
    await expect(page.getByRole("button", { name: "Estornar assim" })).toHaveCount(0);
    // QA-1: footer in reach and the refusal scrolled into view, without scrolling the page or the dialog by hand.
    await expect(dialog.getByRole("button", { name: "Estornar" })).toBeInViewport({ ratio: 1 });
    await expect(alert).toBeInViewport({ ratio: 1 });
    await expectAccessible(page);
  });

  test("company stock refusal on a phone: the dialog itself does not scroll and the footer is whole (QA-3)", async ({ page }) => {
    await openFinance(page, "/estoque/movimentos/m9", {
      "GET /movements/*": () => reply({ data: companyIncrease }),
      "POST /movements/*/reverse": () =>
        reply(
          {
            error: {
              code: "insufficient_stock",
              field: "lines.0.quantity",
              message: "Saldo insuficiente no estoque da companhia.",
              balance: { index: 0, line: 0, product_id: "p1", owner_id: null, harvest_id: "h1", unit: "kilogram", current: 4_000_000, resulting: -6_000_000 },
            },
          },
          422,
        ),
    });
    const dialog = await openManualDialog(page, "Estornar o ajuste de Soja?");
    await dialog.getByRole("button", { name: "Estornar" }).click();
    await expect(dialog.getByRole("alert")).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeInViewport({ ratio: 1 });
    await expect(dialog.getByRole("button", { name: "Estornar" })).toBeInViewport({ ratio: 1 });
    const overflow = await dialog.evaluate((node) => node.scrollHeight - node.clientHeight);
    expect(overflow).toBeLessThanOrEqual(1);
    await expect(dialog.getByRole("textbox", { name: /Motivo do estorno/ })).toBeEnabled();
  });

  test("already reversed elsewhere: only Fechar is left, and the page then shows the estorno", async ({ page }) => {
    let reversed = false;
    await openFinance(page, "/estoque/movimentos/m7", {
      "GET /movements/*": () => reply({ data: reversed ? { ...scoreExit, reversed_by_id: "r1" } : scoreExit }),
      "POST /movements/*/reverse": () => {
        reversed = true;
        return reply(
          {
            error: {
              code: "movement_not_reversible",
              field: null,
              reason: "already_reversed",
              message: "Este movimento já foi estornado.",
            },
          },
          422,
        );
      },
    });

    const dialog = await openManualDialog(page, "Estornar a saída de Score Flexi?");
    await dialog.getByRole("button", { name: "Estornar" }).click();
    await expect(dialog.getByRole("alert")).toContainText("Este movimento já foi estornado.");
    await expect(dialog.getByRole("button", { name: "Estornar" })).toHaveCount(0);
    await dialog.getByRole("button", { name: "Fechar" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("link", { name: "Ver o estorno" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Estornar" })).toHaveCount(0);
  });
});
