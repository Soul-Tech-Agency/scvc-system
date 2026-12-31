import { expect, test, type Page } from "@playwright/test";

import { aLink, aStatement } from "@/features/finance/service-contracts/test/factories";
import { aCompany } from "@/test/factories";

import { expectAccessible, memberWith } from "./finance-commerce-world";
import { wcagViolations } from "./support/axe";
import {
  BASE,
  CONTRACT_ID,
  STATEMENT_ID,
  T1,
  T2,
  billedLinks,
  openService,
  serviceState,
} from "./finance-service-contracts-world";

const farm = aCompany({ id: "c-farm", name: "Fazenda Santa Luzia", kind: "farm", document: "52998224725" });

async function continueTo(page: Page, step: string | RegExp) {
  await page.getByRole("button", { name: "Continuar" }).click();
  await expect(page.getByRole("heading", { level: 2, name: step })).toBeVisible();
}

test.describe("Contratos de serviço: jornadas", () => {
  test("registers a service contract step by step with typed prices and the waiver line", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    const state = serviceState();
    await openService(page, `${BASE}/novo`, state);
    await expect(page.getByRole("heading", { level: 1, name: "Novo contrato de serviço" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Número do contrato" })).toHaveValue("002/2026");
    await expect(page.getByText(/Sugerido pelo sistema\. Os contratos de serviço têm numeração própria/)).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("combobox", { name: "Cliente" }).click();
    await page.getByRole("option").first().click();
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await page.getByRole("option").first().click();
    await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("Soja 2025/26");

    await continueTo(page, "Serviços e preços");
    await page.getByRole("checkbox", { name: "Limpeza" }).check();
    await expect(page.getByRole("textbox", { name: /Preço da limpeza/ })).toBeDisabled();
    await page.getByRole("radio", { name: "Por saca" }).check();
    await page.getByRole("textbox", { name: /Preço da limpeza/ }).fill("1,50");
    await expect(page.getByText("Exemplo: um ticket de 30.000 kg (500,00 sc) paga R$ 750,00.")).toBeVisible();
    await page.getByRole("checkbox", { name: "Secagem" }).check();
    await page.getByRole("radio", { name: "Por ponto de umidade" }).check();
    await page.getByRole("textbox", { name: /Preço da secagem/ }).fill("1,00");
    await page.getByRole("textbox", { name: /Umidade base da secagem/ }).fill("14");
    await expect(
      page.getByText(
        "Exemplo: um ticket de 30.000 kg com 18% de umidade, base 14%, paga 4 pontos × 500,00 sc × R$ 1,00 = R$ 2.000,00.",
      ),
    ).toBeVisible();
    await expectAccessible(page);

    await continueTo(page, "Período e pagamento");
    await page.getByRole("radio", { name: /A prazo/ }).check();
    await page.getByRole("textbox", { name: "Dias" }).fill("30");
    await expect(page.getByText("Cada medição é cobrada 30 dias depois dela.").first()).toBeVisible();
    await expectAccessible(page);

    await continueTo(page, /Estimativa e observações/);
    await expect(page.getByText(/^Taxa de secagem e limpeza: as retiradas de Soja deste cliente/)).toBeVisible();
    await expectAccessible(page);

    await continueTo(page, "Conferir");
    await expect(page.getByText("R$ 1,50 por saca")).toBeVisible();
    await expect(page.getByText("R$ 1,00 por saca por ponto acima de 14%")).toBeVisible();
    await expectAccessible(page);
    await page.getByRole("button", { name: "Cadastrar contrato de serviço" }).click();

    await expect(page.getByText("Contrato de serviço 001/2026 cadastrado.")).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`${BASE}/${CONTRACT_ID}$`));
    await expect(page.getByRole("heading", { level: 1, name: "Contrato de serviço 001/2026 · Prado Cereais" })).toBeVisible();

    const body = (state.bodies.register ?? [])[0] as Record<string, unknown>;
    expect(body).not.toHaveProperty("number");
    expect(body.lines).toEqual([
      { service_type: "cleaning", pricing: "per_sack", price: 150 },
      { service_type: "drying", pricing: "per_sack_per_moisture_point", price: 100, base_moisture: "14" },
    ]);
    expect(body).toMatchObject({ payment_modality: "term", payment_term_days: 30 });
    for (const field of ["waives_withdrawal_fee", "waives_withdrawal_fee_until", "pricing", "price_per_sack", "premium", "quantity", "brokerage", "quality_items", "additional_buyer_ids", "barter", "on_fixation"]) {
      expect(body).not.toHaveProperty(field);
    }
  });

  test("suggests the client's tickets and links the chosen ones", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    const state = serviceState();
    await openService(page, `${BASE}/${CONTRACT_ID}`, state);
    await expect(page.getByRole("heading", { level: 2, name: "Tickets vinculados (0)" })).toBeVisible();
    await expect(page.getByText("Nenhum ticket vinculado")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("link", { name: "Sugerir tickets" }).first().click();
    await expect(page).toHaveURL(new RegExp(`${BASE}/${CONTRACT_ID}/sugerir-tickets$`));
    await expect(page.getByRole("heading", { level: 1, name: /Sugerir tickets/ })).toBeVisible();
    await expect(page.getByText("Nada é vinculado até você confirmar. Vincular não muda o ticket, o estoque nem o saldo do cliente.")).toBeVisible();
    await expect(page.getByRole("checkbox", { name: "Selecionar o ticket 48213" })).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("checkbox", { name: "Selecionar o ticket 48213" }).check();
    await page.getByRole("checkbox", { name: "Selecionar o ticket 48240" }).check();
    await expect(page.getByText(/2 selecionados/)).toBeVisible();
    await page.getByRole("button", { name: "Vincular 2 tickets" }).click();

    await expect(page.getByText("2 tickets vinculados.")).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`${BASE}/${CONTRACT_ID}#tickets$`));
    await expect(page.getByRole("heading", { level: 2, name: "Tickets vinculados (2)" })).toBeVisible();
    expect(state.bodies.link).toEqual([[T1.id, T2.id]]);
    await expect(page.getByRole("link", { name: "Gerar medição" }).first()).toBeVisible();
    await expectAccessible(page);
  });

  test("previews a statement, shows the ticket left out, and confirms exactly the preview", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    const state = serviceState({ links: [aLink({ ticket: T1 }), aLink({ ticket: T2 })] });
    await openService(page, `${BASE}/${CONTRACT_ID}/medicoes/nova`, state);
    await expect(page.getByRole("heading", { level: 1, name: /Gerar medição/ })).toBeVisible();
    await expect(page.getByRole("button", { name: "Confirmar medição" })).toBeDisabled();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Calcular prévia" }).click();
    await expect(page.getByRole("heading", { level: 2, name: /Prévia/ })).toBeFocused();
    await expect(page.getByText("Calculada agora. Ainda não foi cobrado nada.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 3, name: "Ficaram de fora (1)" })).toBeVisible();
    await expect(page.getByText("Estes tickets não entram nesta medição, em nenhum serviço. Corrija o motivo e calcule de novo, ou deixe-os para depois.")).toBeVisible();
    await expect(page.getByText("Sem umidade").first()).toBeVisible();
    await expect(page.getByText("R$ 4.668,67").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("combobox", { name: "Categoria da receita" }).click();
    await page.getByRole("option", { name: "Receita de limpeza" }).click();
    await page.getByRole("button", { name: "Confirmar medição" }).click();

    await expect(page.getByText("Medição confirmada.")).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`${BASE}/${CONTRACT_ID}/medicoes/${STATEMENT_ID}$`));
    await expect(page.getByRole("heading", { level: 1, name: /^Medição de .* · Contrato de serviço 001\/2026 · Prado Cereais$/ })).toBeVisible();

    const preview = (state.bodies.preview ?? [])[0] as Record<string, unknown>;
    expect(preview).toMatchObject({ service_contract_id: CONTRACT_ID, from: "2026-11-01" });
    const confirm = (state.bodies.confirm ?? [])[0] as Record<string, unknown>;
    expect(confirm).toMatchObject({
      service_contract_id: CONTRACT_ID,
      contract_version: 3,
      ticket_ids: [T1.id, T2.id],
      total: 466_867,
    });
    expect(confirm).not.toHaveProperty("from");
    expect(confirm).not.toHaveProperty("until");
  });

  test("reverses a statement after the confirmation and frees its tickets", { tag: "@visual" }, async ({ page }) => {
    const state = serviceState({ links: billedLinks(), statements: [aStatement()] });
    await openService(page, `${BASE}/${CONTRACT_ID}/medicoes/${STATEMENT_ID}`, state);
    await expect(page.getByRole("heading", { level: 1, name: "Medição de 24/11/2026 · Contrato de serviço 001/2026 · Prado Cereais" })).toBeVisible();
    await expect(page.getByText("Prestação de serviço de Soja em 24/11/2026")).toBeVisible();
    await expectAccessible(page);

    const trigger = page.getByRole("button", { name: "Estornar medição" });
    await trigger.click();
    const dialog = page.getByRole("alertdialog", { name: "Estornar a medição de 24/11/2026, de R$ 3.012,00?" });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText(
      "A conta a receber de R$ 3.012,00 e a medição ficam no histórico como Estornadas. O ticket volta a poder ser cobrado. Esta ação não pode ser desfeita.",
    );
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await expectAccessible(page);
    await dialog.getByRole("button", { name: "Estornar" }).click();

    await expect(page.getByText("Medição estornada.")).toBeVisible();
    await expect(page.getByText(/Esta medição foi estornada em 25\/11\/2026 14:05\. O ticket está livre para uma nova medição\./)).toBeVisible();
    await expect(page.getByText("Desfeita com o estorno.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Estornar medição" })).toHaveCount(0);
    await expectAccessible(page);
  });

  test("closes and reopens a contract from its page", { tag: "@visual" }, async ({ page }) => {
    const state = serviceState();
    await openService(page, `${BASE}/${CONTRACT_ID}`, state);
    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Encerrar contrato" }).click();
    const close = page.getByRole("alertdialog", { name: "Encerrar o contrato de serviço 001/2026 com Prado Cereais?" });
    await expect(close).toContainText("Ele não recebe mais tickets nem medições.");
    await close.getByRole("button", { name: "Encerrar contrato" }).click();
    await expect(page.getByText("Contrato encerrado.")).toBeVisible();
    await expect(page.getByText(/Este contrato foi encerrado em 30\/11\/2026\./)).toBeVisible();
    await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Reabrir contrato" }).first().click();
    const reopen = page.getByRole("alertdialog", { name: "Reabrir o contrato de serviço 001/2026 com Prado Cereais?" });
    await reopen.getByRole("textbox", { name: "Motivo da reabertura" }).fill("Encerrado por engano.");
    expect(await wcagViolations(page)).toEqual([]);
    await reopen.getByRole("button", { name: "Reabrir contrato" }).click();
    await expect(page.getByText("Contrato reaberto.")).toBeVisible();
    expect(state.bodies.reopen).toEqual([{ version: 4, reason: "Encerrado por engano." }]);
  });
});

test.describe("Contratos de serviço: uma fazenda", () => {
  for (const path of [
    BASE,
    `${BASE}/novo`,
    `${BASE}/${CONTRACT_ID}`,
    `${BASE}/${CONTRACT_ID}/editar`,
    `${BASE}/${CONTRACT_ID}/sugerir-tickets`,
    `${BASE}/${CONTRACT_ID}/medicoes/nova`,
    `${BASE}/${CONTRACT_ID}/medicoes/${STATEMENT_ID}`,
  ]) {
    test(`shows NotAvailableState at ${path.replace(BASE, "…")} without calling the service API`, { tag: "@visual" }, async ({ page }) => {
      const { calls } = await openService(page, path, serviceState(), { company: farm });
      await expect(page.getByText("Esta área não existe para a sua companhia")).toBeVisible();
      expect(calls.filter((call) => /service-/.test(call))).toEqual([]);
      await expectAccessible(page);
    });
  }

  test("has no Prestação de serviço tab on the farm's contracts", async ({ page }) => {
    await openService(page, "/comercial/contratos", serviceState(), { company: farm });
    await expect(page.getByRole("heading", { level: 1, name: "Contratos" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Prestação de serviço" })).toHaveCount(0);
  });
});

test.describe("Contratos de serviço: a aba e a lista", () => {
  test("draws the Contratos tab bar on the sale contracts and on the service list", { tag: "@visual" }, async ({ page }) => {
    const state = serviceState();
    await openService(page, "/comercial/contratos", state);
    const tabs = page.getByRole("navigation", { name: "Contratos" });
    await expect(tabs.getByRole("link", { name: "Compra e venda" })).toHaveAttribute("aria-current", "page");
    await tabs.getByRole("link", { name: "Prestação de serviço" }).click();
    await expect(page).toHaveURL(new RegExp(`${BASE}$`));
    await expect(page.getByRole("heading", { level: 1, name: "Contratos de prestação de serviço" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Contratos" }).getByRole("link", { name: "Prestação de serviço" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    await expect(page.getByRole("link", { name: "Contrato de serviço 001/2026 · Prado Cereais" })).toBeVisible();
    await expectAccessible(page);
  });

  test("opens the service list with no tab bar for a member who reads only service contracts", async ({ page }) => {
    await openService(page, "/comercial/contratos", serviceState(), { company: memberWith("service_contract:read") });
    await expect(page).toHaveURL(new RegExp(`${BASE}$`));
    await expect(page.getByRole("heading", { level: 1, name: "Contratos de prestação de serviço" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Contratos" })).toHaveCount(0);
  });

  test("keeps the service list, the contract and the statement inside a phone screen", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 780 });
    const state = serviceState({ links: billedLinks(), statements: [aStatement()] });
    await openService(page, BASE, state);
    await expect(page.getByRole("heading", { level: 1, name: "Contratos de prestação de serviço" })).toBeVisible();
    await expectAccessible(page);
    await page.goto(`${BASE}/${CONTRACT_ID}`);
    await expect(page.getByRole("heading", { level: 2, name: "Tickets vinculados (2)" })).toBeVisible();
    await expectAccessible(page);
    await page.goto(`${BASE}/${CONTRACT_ID}/medicoes/${STATEMENT_ID}`);
    await expect(page.getByRole("heading", { level: 1, name: /Medição de 24\/11\/2026/ })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Contratos de serviço: teclado", () => {
  test("links a ticket with the keyboard only", async ({ page }) => {
    const state = serviceState();
    await openService(page, `${BASE}/${CONTRACT_ID}/sugerir-tickets`, state);
    const box = page.getByRole("checkbox", { name: "Selecionar o ticket 48213" }).locator("visible=true");
    await box.focus();
    await page.keyboard.press("Space");
    await expect(box).toBeChecked();
    const link = page.getByRole("button", { name: "Vincular 1 ticket" });
    for (let step = 0; step < 30; step += 1) {
      if (await link.evaluate((element) => element === document.activeElement)) break;
      await page.keyboard.press("Tab");
    }
    await expect(link).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByText("1 ticket vinculado.")).toBeVisible();
    expect(state.bodies.link).toEqual([[T1.id]]);
  });

  test("closes the estorno with Esc and gives the focus back to its button", async ({ page }) => {
    const state = serviceState({ links: billedLinks(), statements: [aStatement()] });
    await openService(page, `${BASE}/${CONTRACT_ID}/medicoes/${STATEMENT_ID}`, state);
    const trigger = page.getByRole("button", { name: "Estornar medição" });
    await trigger.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("alertdialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expect(trigger).toBeFocused();
  });
});
