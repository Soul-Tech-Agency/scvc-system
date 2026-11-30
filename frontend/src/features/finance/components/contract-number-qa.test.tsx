import { configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { CONTRACT_ID, SALE_CONTRACT_ID, aContract, aSaleContract } from "../test/factories";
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
  serveContract,
  serveContractLinks,
  serveContracts,
  serveFixations,
  servePartners,
  servePurchases,
  serveSales,
} from "../test/helpers";
import { ContractCreatePage, ContractEditPage } from "./contract-form";
import { ContractPage } from "./contract-page";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

beforeEach(() => resetNavigation());

describe("Contract number on the form (AC-1, AC-2, AC-3)", () => {
  it("shows that it is looking for the number, then fills the suggestion and says so politely", async () => {
    setupContractForm();
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/contracts/next-number", async ({ response }) => {
        await hold;
        return response(200).json({ data: { number: "004/2026" } });
      }),
    );
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    const number = screen.getByRole("textbox", { name: /Número do contrato/ });
    expect(number).toHaveValue("");
    expect(number).not.toHaveAttribute("placeholder");

    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await waitFor(() => expect(number).toHaveAttribute("placeholder", "Buscando o próximo número…"));
    expect(number).toBeEnabled();
    release();
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    expect(number).not.toHaveAttribute("placeholder", "Buscando o próximo número…");
    expect(screen.getByText("Número sugerido: 004/2026.")).toBeInTheDocument();
    expect(screen.getByText("Número sugerido: 004/2026.").closest("[aria-live='polite']")).not.toBeNull();
    expect(number).toHaveAccessibleDescription(
      "Sugerido pelo sistema. Você pode trocar, por exemplo pelo número do comprador.",
    );
  });

  it("asks the suggestion of each kind apart and does not ask before a kind is chosen", async () => {
    const { suggestions } = setupContractForm({ numbers: { sale: "005/2026", purchase: "012/2026" } });
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    expect(suggestions.queries).toHaveLength(0);
    const number = screen.getByRole("textbox", { name: /Número do contrato/ });

    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await waitFor(() => expect(number).toHaveValue("005/2026"));
    await userEvent.click(screen.getByRole("radio", { name: "Compra" }));
    await waitFor(() => expect(number).toHaveValue("012/2026"));
    expect(suggestions.queries.map((query) => query.get("kind"))).toEqual(["sale", "purchase"]);
  });

  it("keeps a number the person typed when the kind changes, and the line says she may change it", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    const number = screen.getByRole("textbox", { name: /Número do contrato/ });
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    await userEvent.clear(number);
    await userEvent.type(number, "CT-7781");
    expect(number).toHaveAccessibleDescription("Você pode trocar, por exemplo pelo número do comprador.");
    await userEvent.click(screen.getByRole("radio", { name: "Compra" }));
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(number).toHaveValue("CT-7781");
  });

  it("sends a typed number as it is, even when it is not in the system's format, and says which number was saved", async () => {
    const success = vi.spyOn(notify, "success");
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await reachLastStepFromTyped("CT-7781");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.number).toBe("CT-7781");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato CT-7781 cadastrado."));
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`);
  });

  it("sends nothing when the field is emptied, so the API chooses the number when it saves", async () => {
    const success = vi.spyOn(notify, "success");
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await reachLastStepFromTyped("");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("number");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato 005/2026 cadastrado."));
  });

  it("says the number could not be suggested without blocking the form", async () => {
    setupContractForm({ numbers: { purchase: "012/2026" } });
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    const number = screen.getByRole("textbox", { name: /Número do contrato/ });
    await waitFor(() =>
      expect(number).toHaveAccessibleDescription(
        "Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar.",
      ),
    );
    expect(number).toHaveValue("");
    expect(number).toBeEnabled();
  });

  it("refuses a number with a control character on the first step, with the message of the screen", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    const number = screen.getByRole("textbox", { name: /Número do contrato/ });
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    await userEvent.clear(number);
    fireEvent.change(number, { target: { value: "CT\u0007-1" } });
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("O número tem caracteres inválidos.")).toBeInTheDocument();
    expect(number).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("heading", { level: 2, name: STEP_NAMES.about })).toBeInTheDocument();
  });

  it("limits the field to 30 characters", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    expect(screen.getByRole("textbox", { name: /Número do contrato/ })).toHaveAttribute("maxlength", "30");
  });
});

async function reachLastStepFromTyped(number: string) {
  await fillAbout("Venda");
  const field = screen.getByRole("textbox", { name: /Número do contrato/ });
  await waitFor(() => expect(field).toHaveValue("004/2026"));
  await userEvent.clear(field);
  if (number) await userEvent.type(field, number);
  await continueTo(STEP_NAMES.price);
  await fillFixedPrice();
  await continueTo(STEP_NAMES.payment);
  await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
  await continueTo(STEP_NAMES.delivery);
  await continueTo(STEP_NAMES.saleExtras);
}

describe("Contract number on the page and in the dialog (AC-4, AC-8, AC-9, AC-10)", () => {
  function serveAll(contract = aSaleContract({ number: "004/2026" })) {
    serveContract(() => contract);
    serveFixations(() => []);
    serveContractLinks(() => []);
    serveSales(() => []);
    servePurchases(() => []);
  }

  it("closes with no request when the number did not change, even with spaces around it", async () => {
    const patches: unknown[] = [];
    serveAll();
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        patches.push(await request.json());
        return response(200).json({ data: aSaleContract({ number: "004/2026" }) });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mudar o número" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    const field = within(dialog).getByRole("textbox", { name: "Número do contrato" });
    await userEvent.type(field, " ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(patches).toEqual([]);
  });

  it("submits with Enter and says the number was set when the contract had none", async () => {
    const success = vi.spyOn(notify, "success");
    let contract = aContract();
    serveAll(contract);
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        const body = (await request.json()) as { number: string };
        contract = aContract({ number: body.number });
        return response(200).json({ data: contract });
      }),
    );
    serveContract(() => contract);
    renderPage(<ContractPage id={CONTRACT_ID} />);
    const trigger = await screen.findByRole("button", { name: "Dar um número" });
    await userEvent.click(trigger);
    const dialog = await screen.findByRole("dialog", { name: "Dar um número ao contrato" });
    expect(within(dialog).getByText("Digite o número que ele tem no papel.")).toBeInTheDocument();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Número do contrato" }), "003/2026{Enter}");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Número do contrato definido."));
    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de compra 003/2026 · Produtor A" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("returns the focus to the button that opened the dialog when the number only changed", async () => {
    let contract = aSaleContract({ number: "004/2026" });
    serveAll(contract);
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        const body = (await request.json()) as { number: string };
        contract = aSaleContract({ number: body.number });
        return response(200).json({ data: contract });
      }),
    );
    serveContract(() => contract);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mudar o número" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    const field = within(dialog).getByRole("textbox", { name: "Número do contrato" });
    await userEvent.clear(field);
    await userEvent.type(field, "CT-7781{Enter}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Mudar o número" })).toHaveFocus());
  });

  it("closes with the X and with Esc, asking nothing, and sends nothing", async () => {
    const patches: unknown[] = [];
    serveAll();
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        patches.push(await request.json());
        return response(200).json({ data: aSaleContract() });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mudar o número" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Número do contrato" }), "X");
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Mudar o número" }));
    await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(patches).toEqual([]);
  });

  it("refuses an empty number and a number with a control character in the dialog", async () => {
    serveAll();
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mudar o número" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    const field = within(dialog).getByRole("textbox", { name: "Número do contrato" });
    await userEvent.clear(field);
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    expect(await within(dialog).findByText("Informe o número do contrato.")).toBeInTheDocument();
    fireEvent.change(field, { target: { value: "CT\u0007-1" } });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    expect(await within(dialog).findByText("O número tem caracteres inválidos.")).toBeInTheDocument();
  });

  it("keeps the number and the broker's date changeable on a closed contract, and nothing else", async () => {
    serveAll(
      aSaleContract({
        number: "004/2026",
        status: "closed",
        closed_at: "2026-04-02T13:00:00Z",
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Contrato de venda 004/2026 · Empresa B" });
    expect(screen.getByRole("button", { name: "Mudar o número" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Registrar/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Mudar os itens" })).not.toBeInTheDocument();
  });

  it("says a contract without a number reads as the partner alone on a closed contract's edit page", async () => {
    serveContract(() => aContract({ status: "closed", closed_at: "2026-04-02T13:00:00Z" }));
    setupContractForm();
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    await screen.findByText("Este contrato foi encerrado em 02/04/2026. Ele não pode mais ser alterado.");
    expect(screen.getByText("sem número")).toBeInTheDocument();
  });
});

describe("Contract number on the list (AC-10)", () => {
  it("sends the whole number trimmed on Enter and not while typing, and clears with the X", async () => {
    const served = serveContracts(() => [aSaleContract({ number: "004/2026" })]);
    renderPage(<ContractsPage />);
    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    const search = screen.getByRole("textbox", { name: "Buscar contratos pelo número" });
    expect(search).toHaveAttribute("placeholder", "Número do contrato, ex.: 004/2026");
    const before = served.queries.length;
    await userEvent.type(search, "  004/2026  ");
    await new Promise((resolve) => setTimeout(resolve, 500));
    expect(served.queries).toHaveLength(before);

    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(served.queries.at(-1)?.get("number")).toBe("004/2026"));
    expect(served.queries.at(-1)?.has("status")).toBe(false);

    await userEvent.click(screen.getByRole("button", { name: "Limpar busca" }));
    await waitFor(() => expect(served.queries.at(-1)?.has("number")).toBe(false));
    expect(search).toHaveFocus();
  });

  it("keeps the situation the person chose when she searches by number", async () => {
    const served = serveContracts(() => []);
    renderPage(<ContractsPage />, { searchParams: "?situacao=closed" });
    const search = await screen.findByRole("textbox", { name: "Buscar contratos pelo número" });
    await userEvent.type(search, "003/2026{Enter}");
    await waitFor(() => expect(served.queries.at(-1)?.get("number")).toBe("003/2026"));
    expect(served.queries.at(-1)?.get("status")).toBe("closed");
    expect(await screen.findByText("Nenhum contrato com o número 003/2026. Digite o número inteiro, como 004/2026.")).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0] as HTMLElement);
    await waitFor(() => expect(served.queries.at(-1)?.has("number")).toBe(false));
  });

  it("shows the broker filter inside the Filtros sheet on a phone, with the search above", async () => {
    setViewportWidth(360);
    servePartners([]);
    serveContracts(() => [aSaleContract({ number: "004/2026" })]);
    renderPage(<ContractsPage />);
    expect(await screen.findByRole("textbox", { name: "Buscar contratos pelo número" })).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const sheet = await screen.findByRole("dialog");
    expect(within(sheet).getByRole("combobox", { name: /^Corretor/ })).toBeInTheDocument();
    expect(within(sheet).queryByRole("textbox", { name: "Buscar contratos pelo número" })).not.toBeInTheDocument();
  });

  it("names a contract by its number in the row's menu, and by its partner when it has none", async () => {
    serveContracts(() => [aSaleContract({ number: "004/2026" }), aContract({ number: null })]);
    renderPage(<ContractsPage />);
    expect(await screen.findByRole("button", { name: "Ações do contrato 004/2026" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ações do contrato com Produtor A" })).toBeInTheDocument();
  });

});
