import { expect, test, type Page } from "@playwright/test";

import {
  CARD_ID,
  aCardAccountConversion,
  aCardAccountPreview,
  accountPageOf,
  anAccount,
  cardAccountsPreviewOf,
} from "@/features/finance/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const OLD_ID = "01960000-0000-7000-8000-0000000000d2";
const farm = aCardAccountPreview({ dashboard_cards: 2 });
const old = aCardAccountPreview({
  account_id: OLD_ID,
  name: "Cartão antigo",
  undecided: { amount: 1_000, count: 1 },
  undecided_movements: [
    {
      amount: 1_000,
      description: "Estorno da loja",
      direction: "in",
      occurred_on: "2026-10-05",
      reason: "income",
      transaction_id: "01960000-0000-7000-8000-0000000000e9",
    },
  ],
});

const OUTCOMES: Record<string, ReturnType<typeof aCardAccountConversion>> = {
  [CARD_ID]: aCardAccountConversion(),
  [OLD_ID]: aCardAccountConversion({ convertible: false, blockers: ["undecided", "difference"], difference: 1_000 }),
};

function handlers(): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: accountPageOf([anAccount()]) }),
    "POST /card-accounts/preview": (request) => {
      const { cards = [] } = request.postDataJSON() as { cards?: { account_id: string }[] };
      const answered = cards[0]?.account_id;
      return {
        status: 200,
        body: cardAccountsPreviewOf(
          [old, farm].map((row) =>
            row.account_id === answered ? { ...row, answer: "credit", conversion: OUTCOMES[answered] } : row,
          ),
        ),
      };
    },
  };
}

async function calculate(page: Page, name: string) {
  const account = page.getByRole("region", { name, exact: true });
  await account.getByRole("radio", { name: "Cartão de crédito da companhia" }).click();
  await expect(account.getByRole("combobox", { name: "Conta que paga a fatura" })).toContainText("Sicredi Principal");
  await account.getByLabel("Bandeira").fill("Visa");
  await account.getByLabel("4 últimos dígitos").fill("1234");
  await account.getByLabel("Dia do fechamento").fill("20");
  await account.getByLabel("Dia do vencimento").fill("30");
  await account.getByLabel("Fatura que fecha em").fill("10/2026");
  await account.getByLabel("Valor", { exact: true }).fill("30000");
  await account.getByLabel("Valor", { exact: true }).press("Enter");
  return account;
}

test("the owner checks the old cards, and nothing is converted @visual", async ({ page }, info) => {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers());
  await page.goto("/financeiro/contas/conferir-cartoes");
  await waitForHydration(page);
  await expect(page.getByRole("region", { name: farm.name })).toBeVisible();
  const picture = (step: string) =>
    page.screenshot({ fullPage: true, path: info.outputPath(`${info.project.name}-${step}.png`) });

  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
  await picture("1-opened");

  const ready = await calculate(page, farm.name);
  await expect(ready.getByRole("heading", { name: /^Este cartão pode ser convertido/ })).toBeFocused();
  await expect(ready.getByRole("table", { name: "Hoje e com faturas" })).toBeVisible();

  const blocked = await calculate(page, old.name);
  await expect(blocked.getByRole("heading", { name: /^Este cartão ainda não pode ser convertido/ })).toBeFocused();
  await blocked.getByRole("button", { name: "Ver movimentos", exact: true }).click();
  await expect(blocked.getByText("Estorno da loja")).toBeVisible();
  await expect(ready.getByRole("table", { name: "Hoje e com faturas" })).toBeVisible();
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
  await picture("2-calculated");

  await ready.getByLabel("Bandeira").fill("Elo");
  await expect(ready.getByText("Os dados mudaram. Calcule de novo.")).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);
  await picture("3-changed");
  await expect(page.getByRole("button", { name: /convert/i })).toHaveCount(0);
  expect(new Set(calls.filter((call) => !call.startsWith("GET ")))).toEqual(new Set(["POST /card-accounts/preview"]));
});
