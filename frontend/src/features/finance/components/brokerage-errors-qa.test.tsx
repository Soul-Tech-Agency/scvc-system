import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  CORN_ID,
  SALE_CONTRACT_ID,
  SOY_ID,
  aBrokerage,
  aCommission,
  aContractLink,
  aQualityItem,
  aQualityStandard,
  aSaleContract,
} from "../test/factories";
import {
  STEP_NAMES,
  continueTo,
  fillAbout,
  fillFixedPrice,
  setupContractForm,
  stepHeading,
} from "../test/contract-form";
import {
  renderPage,
  serveCommissions,
  serveContract,
  serveContractLinks,
  serveFixations,
  servePurchases,
  serveProducts,
  serveQualityStandards,
  serveSales,
} from "../test/helpers";
import { BrokerDueDateDialog } from "./broker-due-date-dialog";
import { CommissionsPage } from "./commissions-page";
import { ContractCreatePage, ContractEditPage } from "./contract-form";
import { ContractPage } from "./contract-page";
import { QualityStandardEditPage, QualityStandardNewPage } from "./quality-standard-form";
import { QualityStandardsPage } from "./quality-standards-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const INTERNAL = "Erro interno. Tente novamente.";
const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";

const brokered = aSaleContract({
  number: "004/2026",
  pricing: "fixed",
  price_per_sack: 6_500,
  payment_modality: "on_delivery",
  payment_term_days: null,
  brokerage: aBrokerage(),
  commission_per_sack: 10,
  quality_items: [aQualityItem()],
});

function serveContractPage(contract = brokered) {
  serveContract(() => contract);
  serveFixations(() => []);
  serveContractLinks(() => [aContractLink()]);
  serveSales(() => []);
  servePurchases(() => []);
}

async function reachSaleExtras() {
  await fillAbout("Venda");
  await continueTo(STEP_NAMES.price);
  await fillFixedPrice();
  await continueTo(STEP_NAMES.payment);
  await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
  await continueTo(STEP_NAMES.delivery);
  await continueTo(STEP_NAMES.saleExtras);
}

async function chooseBroker() {
  await userEvent.click(await screen.findByRole("button", { name: "Corretor (opcional)" }));
  await userEvent.click(screen.getByRole("combobox", { name: /^Corretor/ }));
  await userEvent.click(await screen.findByRole("option", { name: /^Vinicius/ }));
  await userEvent.type(await screen.findByRole("textbox", { name: /Comissão por saca/ }), "10");
}

beforeEach(() => resetNavigation());

describe("Registering a contract: what the API answers", () => {
  it("toasts a 500, keeps the broker and the typed number, and lets the person send again", async () => {
    const error = vi.spyOn(notify, "error");
    const { bodies } = setupContractForm();
    let fail = true;
    server.use(
      http.post("/contracts", async ({ request, response }) => {
        if (fail) return response(500).json(errorBody("internal", INTERNAL));
        bodies.push((await request.json()) as Record<string, unknown>);
        return response(201).json({ data: aSaleContract({ id: SALE_CONTRACT_ID, number: "CT-7781" }) });
      }),
    );
    renderPage(<ContractCreatePage />);
    await reachSaleExtras();
    await chooseBroker();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(INTERNAL));
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: /Comissão por saca/ })).toHaveValue("0,10");
    expect(screen.getByRole("button", { name: "Cadastrar contrato" })).toBeEnabled();

    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${SALE_CONTRACT_ID}`));
  });

  it("toasts a 403 with the API's message and a lost connection, without losing the commission", async () => {
    const error = vi.spyOn(notify, "error");
    setupContractForm();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para cadastrar contratos.")),
      ),
    );
    renderPage(<ContractCreatePage />);
    await reachSaleExtras();
    await chooseBroker();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para cadastrar contratos."));
    expect(screen.getByRole("textbox", { name: /Comissão por saca/ })).toHaveValue("0,10");

    server.use(http.post("/contracts", () => Response.error()));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(screen.getByRole("textbox", { name: /Comissão por saca/ })).toHaveValue("0,10");
  });

  it("puts a refused standard under its list on the last step and keeps the items", async () => {
    setupContractForm({ standards: [aQualityStandard({ product_id: SOY_ID })] });
    server.use(
      http.post("/contracts", ({ response }) =>
        response(422).json(errorBody("invalid", "Este item já está no padrão.", "quality_items")),
      ),
    );
    renderPage(<ContractCreatePage />);
    await reachSaleExtras();
    await screen.findByRole("textbox", { name: "Nome do item 1" });
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    const message = await screen.findByText("Este item já está no padrão.");
    expect(message).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: STEP_NAMES.saleExtras })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Padrão de classificação" })).toHaveAccessibleDescription(
      expect.stringContaining("Este item já está no padrão."),
    );
    expect(screen.getByRole("textbox", { name: "Nome do item 1" })).toHaveValue("Umidade");
  });

  it("goes back to the broker's step with a broker that is no longer a partner", async () => {
    setupContractForm();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<ContractCreatePage />);
    await reachSaleExtras();
    await chooseBroker();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    const alert = await screen.findByText("Registro não encontrado.");
    expect(alert.closest("[role='alert']")).not.toBeNull();
    expect(screen.getByRole("textbox", { name: /Comissão por saca/ })).toHaveValue("0,10");
  });

  it("puts a number past what the API takes under the field of the first step", async () => {
    setupContractForm();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(422).json(errorBody("invalid", "O número do contrato deve ter no máximo 30 caracteres.", "number")),
      ),
    );
    renderPage(<ContractCreatePage />);
    await reachSaleExtras();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await stepHeading(STEP_NAMES.about);
    expect(await screen.findByText("O número do contrato deve ter no máximo 30 caracteres.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: /Número do contrato/ })).toHaveFocus());
  });
});

describe("Editing a contract: what the API answers", () => {
  function setupEdit() {
    setupContractForm();
    serveContract(() => brokered);
  }

  it("toasts a 500 and a lost connection, and keeps the commission typed", async () => {
    const error = vi.spyOn(notify, "error");
    setupEdit();
    server.use(
      http.patch("/contracts/{id}", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
    );
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const rate = await screen.findByRole("textbox", { name: /Comissão por saca/ });
    await userEvent.clear(rate);
    await userEvent.type(rate, "12");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(INTERNAL));
    expect(rate).toHaveValue("0,12");

    server.use(http.patch("/contracts/{id}", () => Response.error()));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(rate).toHaveValue("0,12");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a number past the limit under the field and leaves the other changes typed", async () => {
    setupEdit();
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", "O número do contrato tem caracteres inválidos.", "number")),
      ),
    );
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const number = await screen.findByRole("textbox", { name: "Número do contrato" });
    await userEvent.clear(number);
    await userEvent.type(number, "CT-1");
    await userEvent.type(screen.getByRole("textbox", { name: /Observações/ }), "Nota");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("O número do contrato tem caracteres inválidos.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Observações/ })).toHaveValue("Nota");
  });

  it("shows the not found state when the contract was removed meanwhile, and the forbidden one without permission", async () => {
    setupContractForm();
    serveContract(() => null);
    const missing = renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    missing.unmount();

    server.use(
      http.get("/contracts/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});

describe("The number's dialog: what the API answers", () => {
  async function openDialog() {
    serveContractPage();
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mudar o número" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    const field = within(dialog).getByRole("textbox", { name: "Número do contrato" });
    await userEvent.clear(field);
    await userEvent.type(field, "CT-7781");
    return { dialog, field };
  }

  it("toasts a lost connection and a 403, and keeps the dialog open with what was typed", async () => {
    const error = vi.spyOn(notify, "error");
    const { dialog, field } = await openDialog();
    server.use(http.patch("/contracts/{id}", () => Response.error()));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(field).toHaveValue("CT-7781");

    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para alterar contratos.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para alterar contratos."));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(field).toHaveValue("CT-7781");
  });

  it("offers to read the contract again on a conflict", async () => {
    const { dialog } = await openDialog();
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O contrato mudou enquanto você editava.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    const message = await within(dialog).findByText("O contrato mudou enquanto você editava.");
    expect(message.closest("[role='alert']")).not.toBeNull();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("closes the dialog and shows the not found state when the contract is gone", async () => {
    const { dialog } = await openDialog();
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
      http.get("/contracts/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("shows a number the API refuses as invalid under the field", async () => {
    const { dialog, field } = await openDialog();
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", "O número do contrato tem caracteres inválidos.", "number")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    expect(await within(dialog).findByText("O número do contrato tem caracteres inválidos.")).toBeInTheDocument();
    expect(field).toHaveAttribute("aria-invalid", "true");
  });
});

describe("The date's dialog: what the API answers", () => {
  it("toasts the API's message and reads the list again when the contract is gone (from the commissions list)", async () => {
    const error = vi.spyOn(notify, "error");
    const served = serveCommissions(() => [aCommission({ due_on: null, title_id: null, title_status: null })]);
    server.use(
      http.get("/contracts/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<CommissionsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da comissão de Vinicius em 12/03/2026" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Definir a data de pagamento" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Registro não encontrado."));
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(1));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("offers to read the contract again on a conflict and keeps the date typed on a lost connection", async () => {
    const error = vi.spyOn(notify, "error");
    serveContractPage({ ...brokered, brokerage: aBrokerage({ due_on: null, title_id: null, title_amount: null, title_status: null }) });
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Definir a data de pagamento ao corretor Vinicius" }));
    const dialog = await screen.findByRole("dialog", { name: "Data de pagamento ao corretor" });
    const date = within(dialog).getByRole("textbox", { name: "Data de pagamento" });
    await userEvent.type(date, "30062026");
    const sentence = within(dialog).getByRole("note").textContent ?? "";
    expect(sentence).not.toBe("");
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();

    server.use(http.patch("/contracts/{id}", () => Response.error()));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar data" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(date).toHaveValue("30/06/2026");

    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O contrato mudou enquanto você editava.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar data" }));
    const message = await within(dialog).findByText("O contrato mudou enquanto você editava.");
    expect(message.closest("[role='alert']")).not.toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(within(dialog).queryByText("O contrato mudou enquanto você editava.")).not.toBeInTheDocument());
  });

  it("refuses an empty and an impossible date before sending", async () => {
    const patches: unknown[] = [];
    serveContractPage({ ...brokered, brokerage: aBrokerage({ due_on: null, title_id: null, title_amount: null, title_status: null }) });
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        patches.push(await request.json());
        return response(200).json({ data: brokered });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Definir a data de pagamento ao corretor Vinicius" }));
    const dialog = await screen.findByRole("dialog", { name: "Data de pagamento ao corretor" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar data" }));
    expect(await within(dialog).findByText("Informe a data de pagamento.")).toBeInTheDocument();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data de pagamento" }), "31022026");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar data" }));
    expect(await within(dialog).findByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();
    expect(patches).toEqual([]);
  });

  it("toasts a 403 for a member who may not update the contract and leaves the dialog open", async () => {
    const error = vi.spyOn(notify, "error");
    serveContractPage({ ...brokered, brokerage: aBrokerage({ due_on: null, title_id: null, title_amount: null, title_status: null }) });
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para alterar contratos.")),
      ),
    );
    renderPage(
      <BrokerDueDateDialog open onOpenChange={() => undefined} contractId={SALE_CONTRACT_ID} onGone={() => undefined} />,
    );
    const date = await screen.findByRole("textbox", { name: "Data de pagamento" });
    await userEvent.type(date, "30062026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar data" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para alterar contratos."));
    expect(date).toHaveValue("30/06/2026");
  });
});

describe("Commissions: what the API answers", () => {
  it("shows the error with a way to try again on a 500, and the list on the next try", async () => {
    let fail = true;
    server.use(
      http.get("/commissions", ({ request, response }) => {
        if (fail) return response(500).json(errorBody("internal", INTERNAL));
        const query = new URL(request.url).searchParams;
        return response(200).json({
          data: [aCommission()],
          meta: {
            page: Number(query.get("page") ?? 1),
            per_page: 20,
            total: 1,
            totals: { earned: 5_000, without_due_date: 0, open: 5_000, settled: 0 },
          },
        });
      }),
    );
    renderPage(<CommissionsPage />);
    expect(await screen.findByText(INTERNAL)).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table", { name: "Lista de comissões dos corretores" })).toBeInTheDocument();
  });

  it("shows the forbidden state when the API refuses the list, and without the permission it never asks", async () => {
    server.use(
      http.get("/commissions", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para ver as comissões.")),
      ),
    );
    const refused = renderPage(<CommissionsPage />);
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    refused.unmount();

    const asked = vi.fn();
    server.use(
      http.get("/commissions", ({ response }) => {
        asked();
        return response(200).json({
          data: [],
          meta: { page: 1, per_page: 20, total: 0, totals: { earned: 0, without_due_date: 0, open: 0, settled: 0 } },
        });
      }),
    );
    renderPage(<CommissionsPage />, { membership: restrictedTo("contract:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    expect(asked).not.toHaveBeenCalled();
  });
});

describe("Quality standards: what the API answers", () => {
  it("shows the error of the list with a way to try again", async () => {
    server.use(
      http.get("/quality-standards", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
    );
    renderPage(<QualityStandardsPage />);
    expect(await screen.findByText(INTERNAL)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("toasts a failed removal and keeps the dialog's standard in the list", async () => {
    const error = vi.spyOn(notify, "error");
    serveQualityStandards([aQualityStandard({ product_id: SOY_ID })]);
    server.use(
      http.patch("/quality-standards/{product_id}", ({ response }) =>
        response(500).json(errorBody("internal", INTERNAL)),
      ),
    );
    renderPage(<QualityStandardsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do padrão de Soja" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover o padrão" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover padrão" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(INTERNAL));
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByRole("link", { name: "Soja" })).toBeInTheDocument();
  });

  it("puts the API's refusals under the product and under the list, and offers to reload on a conflict", async () => {
    serveQualityStandards([]);
    serveProducts([aProduct({ id: CORN_ID, name: "Milho", subcategory: "corn" })]);
    server.use(
      http.patch("/quality-standards/{product_id}", ({ response }) =>
        response(422).json(
          errorBody("product_not_grain", "A lousa e os contratos são só para produtos da categoria Grão.", "product_id"),
        ),
      ),
    );
    renderPage(<QualityStandardNewPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Milho/ }));
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome do item 1" }), "Umidade");
    await userEvent.type(screen.getByRole("textbox", { name: "Limite do item 1" }), "14");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(
      await screen.findByText("A lousa e os contratos são só para produtos da categoria Grão."),
    ).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveAttribute("aria-invalid", "true");

    server.use(
      http.patch("/quality-standards/{product_id}", ({ response }) =>
        response(422).json(errorBody("invalid", "O padrão pode ter no máximo 50 itens.", "items")),
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(await screen.findByText("O padrão pode ter no máximo 50 itens.")).toBeInTheDocument();

    server.use(
      http.patch("/quality-standards/{product_id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O padrão mudou enquanto você editava.")),
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    const alert = (await screen.findByText("O padrão mudou enquanto você editava.")).closest("[role='alert']");
    expect(alert).not.toBeNull();
    expect(within(alert as HTMLElement).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("toasts a lost connection on save and keeps the rows typed", async () => {
    const error = vi.spyOn(notify, "error");
    serveQualityStandards([aQualityStandard({ product_id: SOY_ID })]);
    server.use(http.patch("/quality-standards/{product_id}", () => Response.error()));
    renderPage(<QualityStandardEditPage productId={SOY_ID} />);
    const limit = await screen.findByRole("textbox", { name: "Limite do item 1" });
    await userEvent.clear(limit);
    await userEvent.type(limit, "13,5");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(limit).toHaveValue("13,5");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("asks for the permission to read: a 403 on one standard is the forbidden state", async () => {
    server.use(
      http.get("/quality-standards/{product_id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para ver os padrões.")),
      ),
    );
    renderPage(<QualityStandardEditPage productId={SOY_ID} />);
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});

