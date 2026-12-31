import { expect, type Page, test } from "@playwright/test";

import { company } from "./support/every-page";
import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  grain,
  newMember,
  newPartner,
  newWorld,
  picture,
  sacks,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function both(page: Page, name: string): Promise<void> {
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 900 });
    await picture(page, `r23-${name}-${width}`);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect.soft(overflow, `${name} at ${width} px`).toBeLessThanOrEqual(1);
  }
}

test("refuses a machine turned off, keeps the bill's machine on a correction, and hides the field from who cannot read machines", async ({
  page,
  browser,
}) => {
  test.setTimeout(240_000);
  const farm = await company(page, "farm");
  const machine = (name: string) => api<{ id: string }>(farm, "post", "/machines", { name, kind: "tractor" });
  const active = (id: string, value: boolean) => api(farm, "patch", `/machines/${id}`, { active: value });
  const tractor = await machine("Trator azul");
  const old = await machine("Trator velho");
  await active(old.id, false);
  const category = await api<{ id: string }>(farm, "post", "/categories", { name: "Oficina E2E", kind: "expense" });
  const bill = (description: string) =>
    api<{ id: string }>(farm, "post", "/titles", {
      kind: "payable",
      description,
      category_id: category.id,
      installments: [{ due_on: dayInBrasilia(0), amount: 50_000 }],
    });
  const repair = await bill("Conserto do trator");
  await bill("Energia do galpão");
  const saved = () => api<{ machine_id: string | null; description: string }>(farm, "get", `/titles/${repair.id}`);
  const billUrl = new RegExp(`/financeiro/contas-a-pagar/${repair.id}$`);
  const edit = `/financeiro/contas-a-pagar/${repair.id}/editar`;
  const field = page.getByRole("combobox", { name: "Máquina (opcional)" });
  const save = page.getByRole("button", { name: "Salvar", exact: true });

  await open(page, edit);
  await field.click();
  await expect(page.getByRole("option", { name: "Trator azul" })).toBeVisible();
  await expect(page.getByRole("option", { name: "Trator velho" })).toHaveCount(0);
  await page.getByRole("option", { name: "Trator azul" }).click();
  await active(tractor.id, false);
  await save.click();
  await expect(page.getByText("Esta máquina está desativada. Escolha outra.")).toBeVisible();
  await expect(page).toHaveURL(/\/editar$/);
  await checkAccessible(page);
  await both(page, "maquina-desativada");
  expect((await saved()).machine_id).toBeNull();

  await active(tractor.id, true);
  await save.click();
  await expect(page).toHaveURL(billUrl);
  await active(tractor.id, false);
  await open(page, edit);
  await page.getByRole("textbox", { name: "Descrição" }).fill("Conserto da bomba");
  await save.click();
  await expect(page).toHaveURL(billUrl);
  expect(await saved()).toMatchObject({ machine_id: tractor.id, description: "Conserto da bomba" });

  await open(page, "/financeiro/contas-a-pagar");
  await page.getByRole("button", { name: /^Mais filtros/ }).click();
  await expect(page.getByRole("combobox", { name: /^Máquina:/ })).toBeVisible();

  const member = await newMember(browser, farm, ["title:read", "title:update", "category:read", "partner:read"]);
  await open(member.page, `/financeiro/contas-a-pagar?maquina=${tractor.id}`);
  await expect(member.page.getByRole("link", { name: "Conserto da bomba" })).toBeVisible();
  await expect(member.page.getByRole("link", { name: "Energia do galpão" })).toBeVisible();
  await expect(member.page.getByRole("button", { name: /^Máquina: .*remover filtro/ })).toHaveCount(0);
  await member.page.getByRole("button", { name: /^Mais filtros/ }).click();
  await expect(member.page.getByRole("combobox", { name: /^Origem:/ })).toBeVisible();
  await expect(member.page.getByRole("combobox", { name: /^Máquina:/ })).toHaveCount(0);

  await open(member.page, `/financeiro/contas-a-pagar/${repair.id}`);
  await expect(member.page.getByText("Trator azul", { exact: true }).filter({ visible: true })).toBeVisible();
  await checkAccessible(member.page);
  await both(member.page, "conta-sem-ver-maquinas");
  await open(member.page, edit);
  const description = member.page.getByRole("textbox", { name: "Descrição" });
  await expect(description).toHaveValue("Conserto da bomba");
  await expect(member.page.getByRole("combobox", { name: /^Máquina/ })).toHaveCount(0);
  await description.fill("Conserto da bomba d'água");
  await member.page.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(member.page).toHaveURL(billUrl);
  expect(await saved()).toMatchObject({ machine_id: tractor.id, description: "Conserto da bomba d'água" });
});

test("keeps a closed contract's signed copy from a member, in a new tab and in an old one, and lets the owner remove it", async ({
  page,
  browser,
}) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "viaassinada");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const contract = await api<{ id: string }>(world, "post", "/contracts", {
    kind: "purchase",
    partner_id: producer.id,
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    quantity: sacks(100),
    delivery_from: dayInBrasilia(-10),
    delivery_until: dayInBrasilia(60),
    pricing: "fixed",
    price_per_sack: 6_000,
    payment_modality: "on_delivery",
  });
  const path = `/comercial/contratos/${contract.id}`;
  const kept = async () =>
    (await api<{ attachments: { removed_at: string | null }[] }>(world, "get", `/contracts/${contract.id}`)).attachments.filter(
      (each) => each.removed_at === null,
    ).length;
  const menu = (tab: Page) => tab.getByRole("button", { name: /^Ações da via contrato-\d+-\d{4}-1\.pdf$/ });
  const sentence = "Este contrato está encerrado. Só o dono pode remover a via assinada, pela tela do contrato.";
  const note = "Contrato encerrado: só o dono remove uma via assinada.";

  await open(page, path);
  await page.getByRole("button", { name: "Adicionar vias" }).first().click();
  const sheet = page.getByRole("dialog", { name: "Adicionar vias assinadas" });
  await sheet
    .locator("input[type=file]")
    .last()
    .setInputFiles({ name: "contrato.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4\n%%EOF\n") });
  await sheet.getByRole("button", { name: "Enviar", exact: true }).click();
  await expect.poll(kept).toBe(1);

  const member = await newMember(browser, world, [
    "contract:read",
    "contract:update",
    "partner:read",
    "product:read",
    "harvest:read",
  ]);
  await open(member.page, path);
  await menu(member.page).click();
  await member.page.getByRole("menuitem", { name: "Remover" }).click();
  const dialog = member.page.getByRole("alertdialog", { name: "Remover esta via?" });
  await expect(dialog).toBeVisible();
  await api(world, "post", `/contracts/${contract.id}/close`, {}, 200);
  await dialog.getByRole("button", { name: "Remover", exact: true }).click();
  await expect(dialog.getByText(sentence)).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Remover", exact: true })).toHaveCount(0);
  await checkAccessible(member.page);
  await both(member.page, "via-aba-antiga");
  await dialog.getByRole("button", { name: "Fechar", exact: true }).click();
  expect(await kept()).toBe(1);

  await open(member.page, path);
  await expect(member.page.getByText(note).filter({ visible: true })).toBeVisible();
  await menu(member.page).click();
  await expect(member.page.getByRole("menuitem", { name: "Baixar" })).toBeVisible();
  await expect(member.page.getByRole("menuitem", { name: "Remover" })).toHaveCount(0);
  await member.page.keyboard.press("Escape");
  await checkAccessible(member.page);
  await both(member.page, "via-membro-encerrado");

  await open(page, path);
  await expect(page.getByText(note)).toHaveCount(0);
  await menu(page).click();
  await page.getByRole("menuitem", { name: "Remover" }).click();
  const owners = page.getByRole("alertdialog", { name: "Remover esta via?" });
  await expect(owners).toContainText(/O contrato está encerrado\. O arquivo contrato-\d+-\d{4}-1\.pdf é apagado de vez/);
  await checkAccessible(page);
  await both(page, "via-dono-confirma");
  await owners.getByRole("button", { name: "Remover", exact: true }).click();
  await expect(page.getByText("Via removida.", { exact: true }).first()).toBeVisible();
  await expect(page.getByText(/^Via removida por .+ em .+\.$/).filter({ visible: true })).toBeVisible();
  expect(await kept()).toBe(0);
});

test("asks before a typed movement leaves a balance below zero, with numbers only for who sees balances", async ({
  page,
  browser,
}) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "abaixozero");
  const soy = await grain(world);
  const first = await newPartner(world, "Produtor E2E", "producer");
  const second = await newPartner(world, "Segundo Produtor E2E", "producer");
  const exitOf = (owner: string) =>
    `/estoque/movimentos/novo?tipo=exit&produto=${soy.productId}&dono=${owner}&safra=${soy.harvestId}&quantidade=2000000`;
  const send = async (tab: Page, owner: string) => {
    await open(tab, exitOf(owner));
    const next = tab.getByRole("button", { name: "Continuar", exact: true });
    const submit = tab.getByRole("button", { name: "Registrar saída", exact: true });
    await expect(next.or(submit)).toBeVisible();
    if (!(await submit.isVisible())) await next.click();
    await submit.click();
    return tab.getByRole("alertdialog", { name: "O saldo do produtor vai ficar negativo" });
  };

  const asked = await send(page, first.id);
  await expect(asked).toContainText(
    /O saldo de Produtor E2E em Soja E2E .*vai ficar em −33,33\ssc \(−2\.000\skg\)\.\s*Lançar assim\? Depois, transfira grão para ele\./,
  );
  await checkAccessible(page);
  await both(page, "saida-pergunta");
  await asked.getByRole("button", { name: "Lançar assim" }).click();
  await expect(
    page.getByText(/^Movimento registrado\. O saldo de Produtor E2E ficou em −33,33\ssc\.$/).first(),
  ).toBeVisible();
  await both(page, "saida-registrada");

  const member = await newMember(browser, world, ["movement:create", "product:read", "partner:read", "harvest:read"]);
  const blind = await send(member.page, second.id);
  await expect(blind).toContainText("O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.");
  await expect(blind).not.toContainText(/33,33|\ssc\b|−/);
  await checkAccessible(member.page);
  await both(member.page, "saida-pergunta-sem-saldos");
  await blind.getByRole("button", { name: "Lançar assim" }).click();
  const done = member.page.getByText("Movimento registrado. O saldo de Segundo Produtor E2E ficou negativo.", { exact: true });
  await expect(done.first()).toBeVisible();
  await both(member.page, "saida-registrada-sem-saldos");
});
