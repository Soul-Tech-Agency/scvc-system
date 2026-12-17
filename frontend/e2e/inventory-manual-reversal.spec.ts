import { expect, test, type Page } from "@playwright/test";

import { aMovement, aMovementLine } from "@/test/factories";

import { expectAccessible, openFinance, reply } from "./inventory-finance-mock";
import { waitForAnimations } from "./support/axe";
import { owner } from "./support/mock-api";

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

const partnerIncrease = aMovement({
  id: "m8",
  company_id: owner.id,
  kind: "adjustment",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  lines: [
    aMovementLine({
      company_id: owner.id,
      owner_id: "pm",
      owner_name: "Marco Filho",
      harvest_name: "Soja 2025/26",
      quantity: 75_926_040,
    }),
  ],
});

const reversedOf = (movement: typeof scoreExit) => ({ ...movement, reversed_by_id: "r1" });

async function openManualDialog(page: Page, name: string) {
  await page.getByRole("button", { name: "Estornar" }).click();
  const dialog = page.getByRole("dialog", { name });
  await expect(dialog).toBeVisible();
  await waitForAnimations(page);
  return dialog;
}

test.describe("Estorno de um movimento manual", () => {
  test("reverses a manual exit with a reason and shows the movement as Estornado", { tag: "@visual" }, async ({ page }) => {
    let reversed = false;
    const bodies: (string | null)[] = [];
    await openFinance(page, "/estoque/movimentos/m7", {
      "GET /movements/*": () => reply({ data: reversed ? reversedOf(scoreExit) : scoreExit }),
      "POST /movements/*/reverse": (request) => {
        bodies.push(request.postData());
        reversed = true;
        return reply({ data: reversedOf(scoreExit), negative_balances: [] });
      },
    });

    const dialog = await openManualDialog(page, "Estornar a saída de Score Flexi?");
    await expect(dialog.getByText("10 L voltam ao estoque")).toBeVisible();
    await expect(dialog.getByText("R$ 2.740,17")).toBeVisible();
    const reason = dialog.getByRole("textbox", { name: /Motivo do estorno/ });
    await expect(reason).toBeFocused();
    await expectAccessible(page);

    await reason.fill("Saída lançada por engano");
    await reason.press("Enter");
    expect(bodies).toEqual([]);
    await dialog.getByRole("button", { name: "Estornar" }).click();

    await expect(page.getByText("Saída estornada.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver o estorno" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Estornar" })).toHaveCount(0);
    expect(bodies.map((body) => JSON.parse(body ?? "null"))).toEqual([{ reason: "Saída lançada por engano" }]);
  });

  test("asks before a partner's balance goes negative and resends with the confirmation", { tag: "@visual" }, async ({ page }) => {
    let reversed = false;
    const bodies: unknown[] = [];
    await openFinance(page, "/estoque/movimentos/m8", {
      "GET /movements/*": () => reply({ data: reversed ? reversedOf(partnerIncrease) : partnerIncrease }),
      "POST /movements/*/reverse": (request) => {
        const body: unknown = JSON.parse(request.postData() ?? "{}");
        bodies.push(body);
        if (bodies.length === 1) {
          return reply(
            {
              error: {
                code: "negative_balance_unconfirmed",
                field: "lines.0.quantity",
                message: "O saldo de Marco Filho fica negativo.",
                balance: {
                  index: 0,
                  line: 0,
                  product_id: "p1",
                  owner_id: "pm",
                  harvest_id: "h1",
                  unit: "kilogram",
                  current: 36_867_560,
                  resulting: -39_058_480,
                },
              },
            },
            422,
          );
        }
        reversed = true;
        return reply({
          data: reversedOf(partnerIncrease),
          negative_balances: [{ product_id: "p1", owner_id: "pm", harvest_id: "h1", quantity: -39_058_480 }],
        });
      },
    });

    const dialog = await openManualDialog(page, "Estornar o ajuste de Soja?");
    await dialog.getByRole("button", { name: "Estornar" }).click();

    const step = page.getByRole("dialog", { name: "O saldo do produtor vai ficar negativo" });
    await expect(step).toContainText("−650,97 sc (−39.058,48 kg)");
    await expect(step.getByRole("button", { name: "Voltar" })).toBeFocused();
    await waitForAnimations(page);
    await expectAccessible(page);

    await step.getByRole("button", { name: "Estornar assim" }).click();
    await expect(page.getByText("Ajuste estornado. O saldo de Marco Filho ficou em −650,97 sc.")).toBeVisible();
    expect(bodies).toEqual([{}, { confirm_negative_balance: true }]);
  });
});
