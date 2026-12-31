import { expect, test, type Page } from "@playwright/test";

import {
  BUYER_ID,
  HARVEST_ID,
  SALE_ID,
  SOY_ID,
  SPLIT_CONTRACT_A,
  SPLIT_CONTRACT_B,
  TITLE_ID,
  aSaleAllocation,
  aSaleContract,
  aSplitCandidate,
  aTicketToSplit,
} from "@/features/finance/test/factories";
import { aHarvest, aPartner, aProduct, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";
import { openNotices } from "./support/notices";

const NEW_BUYER_ID = "01960000-0000-7000-8000-0000000000c7";
const OVER_MESSAGE =
  "Esta alocação passa a quantidade do contrato 038/2026 em 16.500,0 kg (275,00 sc). Confirme para lançar assim.";
const partners = [
  aPartner({ id: BUYER_ID, name: "Empresa B", document: "12345678000195" }),
  aPartner({ id: NEW_BUYER_ID, name: "Empresa C", document: "98765432000110" }),
];
const contract = aSaleContract({
  id: SPLIT_CONTRACT_B,
  number: "038/2026",
  pricing: "fixed",
  price_per_sack: 12_200,
  payment_modality: "on_delivery",
});
const partA = aSaleAllocation({
  title_id: TITLE_ID,
  title_description: "Venda de Soja em 05/03/2026 · contrato 037/2026",
  title_amount: 3_843_960,
  title_status: "open",
  title_next_due_on: "2026-03-05",
  title_has_settlements: false,
});
const partB = aSaleAllocation({
  id: "01960000-0000-7000-8000-0000000002f8",
  contract_id: SPLIT_CONTRACT_B,
  contract_number: "038/2026",
  contract_price_per_sack: 12_200,
  position: 2,
  quantity: 57_280_200,
  value: 11_646_974,
});
const whole = aTicketToSplit();
const partly = aTicketToSplit({
  allocations: [partA],
  unallocated_quantity: partB.quantity,
  unpriced_quantity: partB.quantity,
});
const divided = aTicketToSplit({ allocations: [partA, partB], unallocated_quantity: 0, unpriced_quantity: 0, status: "priced", version: 4 });

async function open(page: Page, path: string, start: typeof whole) {
  let sale = start;
  const sent: unknown[] = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /sales": (request) => {
      const asked = new URL(request.url()).searchParams.get("contract_id");
      const listed = asked === null || sale.allocations.some((part) => part.contract_id === asked);
      return { status: 200, body: pageOf(listed ? [sale] : [], 20) };
    },
    "GET /sales?awaiting_contract": () => ({
      status: 200,
      body: pageOf(sale.allocations.length === 0 ? [sale] : [], 20),
    }),
    "GET /sales/*": () => ({ status: 200, body: { data: sale } }),
    "GET /sales/*/allocation-suggestion": () => ({
      status: 200,
      body: {
        data: {
          candidates: [
            aSplitCandidate(),
            aSplitCandidate({ contract_id: SPLIT_CONTRACT_B, number: "038/2026", price_per_sack: 12_200 }),
          ],
          lines: [
            { contract_id: SPLIT_CONTRACT_A, quantity: partA.quantity },
            { contract_id: SPLIT_CONTRACT_B, quantity: partB.quantity },
          ],
        },
      },
    }),
    "PUT /sales/*/allocations": (request) => {
      sent.push(request.postDataJSON());
      sale = divided;
      return { status: 200, body: { data: sale } };
    },
    "PATCH /sales/*": (request) => {
      const body = request.postDataJSON();
      sent.push(body);
      if (body.contract_id && body.confirm_over_contract !== true) {
        return {
          status: 422,
          body: {
            error: {
              code: "allocation_over_contract",
              message: OVER_MESSAGE,
              over_contract: [{ contract_id: SPLIT_CONTRACT_B, number: "038/2026", excess: 16_500_000 }],
            },
          },
        };
      }
      sale = { ...sale, ...(body.buyer_id ? { buyer_id: NEW_BUYER_ID, buyer_name: "Empresa C" } : {}), version: 4 };
      return { status: 200, body: { data: sale } };
    },
    "GET /contracts": () => ({ status: 200, body: pageOf([contract], 20) }),
    "GET /contracts/*": () => ({ status: 200, body: { data: contract } }),
    "GET /contract-links": () => ({ status: 200, body: pageOf([]) }),
    "GET /fixations": () => ({ status: 200, body: pageOf([]) }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf(partners) }),
    "GET /partners/*": () => ({ status: 200, body: { data: partners[0] } }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct({ id: SOY_ID, name: "Soja" })]) }),
    "GET /harvests": () => ({ status: 200, body: pageOf([aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" })]) }),
  });
  await page.goto(path);
  await waitForHydration(page);
  return sent;
}

async function check(page: Page) {
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
}

const bothLines = [
  { contract_id: SPLIT_CONTRACT_A, quantity: 19_219_800 },
  { contract_id: SPLIT_CONTRACT_B, quantity: 57_280_200 },
];

test.describe("a ticket divided between contracts", () => {
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width and colors");

  for (const colorScheme of ["light", "dark"] as const) {
    for (const width of [360, 1280]) {
      const where = `at ${width} px in ${colorScheme}`;

      test.describe(where, () => {
        test.beforeEach(async ({ page }) => {
          await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
          await page.setViewportSize({ width, height: 900 });
        });

        test("from the sale, the last part takes the exact weight left", async ({ page }) => {
          const sent = await open(page, `/comercial/vendas/${SALE_ID}`, whole);
          await expect(page.getByText("Esta venda ainda não está em nenhum contrato.")).toBeVisible();
          await check(page);
          await page.getByRole("link", { name: "Dividir entre contratos" }).first().click();
          await expect(page.getByRole("heading", { level: 1, name: "Dividir a venda entre contratos" })).toBeVisible();
          const second = page.getByRole("textbox", { name: "Quantidade da linha 2, em kg" });
          await second.fill("60000");
          await expect(page.getByRole("button", { name: "Salvar divisão" })).toHaveAttribute("aria-disabled", "true");
          await check(page);
          await page.getByRole("button", { name: /^Usar o que falta na linha 2/ }).click();
          await expect(second).toHaveValue("57280,2");
          await check(page);
          await page.getByRole("button", { name: "Salvar divisão" }).click();
          await expect(page).toHaveURL(new RegExp(`/comercial/vendas/${SALE_ID}$`));
          await expect(page.getByRole("link", { name: "038/2026 · Empresa B" })).toBeVisible();
          await check(page);
          expect(sent).toEqual([{ version: 3, allocations: bothLines }]);
        });

        test("from the bell, a load that waits gets its contract and the card leaves", async ({ page }) => {
          const sent = await open(page, `/comercial/vendas/${SALE_ID}`, whole);
          const notices = await openNotices(page, 1);
          await check(page);
          await notices.getByRole("link", { name: /Cargas para escolher o contrato/ }).click();
          await expect(page).toHaveURL(/\/comercial\/vendas\?escolher_contrato=1/);
          await expect(page.getByRole("button", { name: /^Esperando escolha de contrato/ })).toBeVisible();
          await check(page);

          const more = width < 768 ? "Filtros" : "Mais filtros";
          await page.getByRole("button", { name: new RegExp(`^${more}`) }).click();
          const panel = page.getByRole("dialog", { name: more });
          const filter = panel.getByRole("combobox", { name: /^Peso fora de contrato/ });
          await expect(filter).toHaveAccessibleName("Peso fora de contrato: Esperando você escolher o contrato");
          await expect(filter).toHaveAccessibleDescription(/são as cargas de cliente com contrato aberto/);
          await check(page);
          await page.keyboard.press("Escape");
          await expect(panel).toBeHidden();

          await page.getByRole("link", { name: /^Escolher o contrato da venda de 05\/03\/2026/ }).click();
          await expect(page.getByRole("heading", { level: 1, name: "Dividir a venda entre contratos" })).toBeVisible();
          await expect(page.getByText("A divisão entre contratos é feita por você.")).toBeVisible();
          await check(page);
          await page.getByRole("button", { name: "Salvar divisão" }).click();
          await expect(page).toHaveURL(new RegExp(`/comercial/vendas/${SALE_ID}$`));
          expect(sent).toEqual([{ version: 3, allocations: bothLines }]);
          await openNotices(page, 0);
        });

        test("from the contract, the ticket chosen opens with its line", async ({ page }) => {
          const sent = await open(page, `/comercial/contratos/${SPLIT_CONTRACT_B}`, partly);
          await page.getByRole("button", { name: "Dividir ticket" }).click();
          const dialog = page.getByRole("dialog", { name: "Dividir ticket" });
          await dialog.getByRole("radio", { name: /^Ticket 732/ }).click();
          await check(page);
          await dialog.getByRole("button", { name: "Continuar" }).click();
          await expect(page.getByRole("heading", { level: 1, name: "Dividir a venda entre contratos" })).toBeVisible();
          const line = page.getByRole("textbox", { name: "Quantidade da linha 2, em kg" });
          await expect(line).toHaveValue("57280,2");
          await expect(line).toBeFocused();
          await check(page);
          await page.getByRole("button", { name: "Salvar divisão" }).click();
          await expect(page).toHaveURL(new RegExp(`/comercial/contratos/${SPLIT_CONTRACT_B}$`));
          await expect(page.getByText(/^de 76\.500,0\skg/).filter({ visible: true })).toBeVisible();
          expect(sent).toEqual([{ version: 3, allocations: bothLines }]);
        });

        test("a priced sale lists what is reversed before changing its division", async ({ page }) => {
          const sent = await open(page, `/comercial/vendas/${SALE_ID}`, divided);
          await check(page);
          await page.getByRole("link", { name: "Dividir entre contratos" }).first().click();
          await page.getByRole("button", { name: /^Remover a linha 1/ }).click();
          await page.getByRole("button", { name: "Salvar divisão" }).click();
          const question = page.getByRole("alertdialog", { name: "Mudar a divisão desta venda?" });
          await expect(question.getByText("A conta do contrato 037/2026 é estornada.")).toBeVisible();
          await check(page);
          await question.getByRole("button", { name: "Mudar a divisão" }).click();
          await expect(page).toHaveURL(new RegExp(`/comercial/vendas/${SALE_ID}$`));
          expect(sent).toEqual([{ version: 4, allocations: [bothLines[1]], confirm_end_allocations: true }]);
        });

        test("a new buyer of a divided sale asks first", async ({ page }) => {
          const sent = await open(page, `/comercial/vendas/${SALE_ID}`, partly);
          await check(page);
          await page.getByRole("button", { name: "Definir comprador e preço" }).filter({ visible: true }).first().click();
          const dialog = page.getByRole("dialog", { name: "Definir o comprador e o preço" });
          await dialog.getByRole("combobox", { name: "Comprador" }).click();
          await page.getByRole("option", { name: /^Empresa C/ }).click();
          await expect(page.getByRole("listbox")).toHaveCount(0);
          await check(page);
          await dialog.getByRole("button", { name: "Definir comprador e preço" }).click();
          const question = page.getByRole("alertdialog", { name: "Trocar o comprador?" });
          await expect(question).toBeVisible();
          await check(page);
          await question.getByRole("button", { name: "Trocar o comprador" }).click();
          await expect(dialog).toBeHidden();
          expect(sent).toEqual([{ buyer_id: NEW_BUYER_ID, version: 3, confirm_end_allocations: true }]);
        });

        test("a whole load above its contract is saved only after the confirmation", async ({ page }) => {
          const sent = await open(page, `/comercial/vendas/${SALE_ID}`, partly);
          await page.getByRole("button", { name: "Definir comprador e preço" }).filter({ visible: true }).first().click();
          const dialog = page.getByRole("dialog", { name: "Definir o comprador e o preço" });
          await dialog.getByRole("radio", { name: "Contrato de venda" }).check();
          await expect(dialog.getByRole("combobox", { name: "Contrato" })).toContainText("038/2026");
          await dialog.getByRole("button", { name: "Definir comprador e preço" }).click();
          const end = page.getByRole("alertdialog", { name: "Desfazer a divisão desta venda?" });
          await end.getByRole("button", { name: "Desfazer a divisão" }).click();
          const over = page.getByRole("alertdialog", { name: "Lançar acima do contrato?" });
          await expect(over.getByText(OVER_MESSAGE)).toBeVisible();
          await check(page);
          await over.getByRole("button", { name: "Lançar assim mesmo" }).click();
          await expect(dialog).toBeHidden();
          const ending = { contract_id: SPLIT_CONTRACT_B, version: 3, confirm_end_allocations: true };
          expect(sent).toEqual([ending, { ...ending, confirm_over_contract: true }]);
        });
      });
    }
  }
});
