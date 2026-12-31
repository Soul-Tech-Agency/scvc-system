import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { draftKey } from "@/lib/drafts";
import { aUser, errorBody } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { activeCompany, renderPage } from "../test/helpers";
import {
  chooseKind,
  chooseProduct,
  continueStep,
  meQueryClient,
  quantityBox,
  serveMovementForm,
  stepHeading,
  type FormHarness,
} from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const PRODUCT_STEP = "Produto e quantidade";
const DESTINATION_STEP = "Para onde";
const KEY = draftKey(aUser().id, activeCompany.id, "movimento");

let harness: FormHarness;

const politeStatus = () =>
  screen
    .getAllByRole("status")
    .find((element) => element.tagName === "P" && element.className.includes("sr-only"));

function storedDraft(values: Record<string, unknown>, step: string) {
  return JSON.stringify({
    version: 1,
    savedAt: new Date().toISOString(),
    step,
    furthest: step,
    values,
    omitted: [],
  });
}

async function fillCorrectionUpToTheDestination() {
  await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
  await continueStep(PRODUCT_STEP);
  await chooseProduct(/^Diesel S10/);
  await userEvent.type(quantityBox(), "1");
  await continueStep(DESTINATION_STEP);
  await userEvent.click(
    within(screen.getByRole("group", { name: "Para" })).getByRole("combobox", { name: "Dono" }),
  );
  await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Lançado no dono errado");
}

beforeEach(() => {
  resetNavigation();
  harness = serveMovementForm();
});

describe("MovementFormPage moving between the steps", () => {
  it("keeps what was typed when the person goes back and comes forward", async () => {
    renderPage(<MovementFormPage />);

    await chooseKind("Saída");
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "12");
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));

    await stepHeading("Tipo");
    expect(screen.getByRole("radio", { name: "Saída" })).toBeChecked();
    expect(screen.queryByText(/Escolha o tipo de movimento\./)).toBeNull();
    await continueStep(PRODUCT_STEP);
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Diesel S10");
    expect(quantityBox()).toHaveValue("12");
  });

  it("brings an etapa beyond the furthest step down to the first step with something to fill", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?etapa=2" });

    await stepHeading("Tipo");
    expect(screen.getByText("Etapa 1 de 2")).toBeInTheDocument();
  });

  it("puts the focus on the first control of the product step when the person continues", async () => {
    renderPage(<MovementFormPage />);

    await chooseKind("Saída");
    await continueStep(PRODUCT_STEP);

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus());
  });

  it("shows the removed record as an alert at the top of the destination step and focuses it", async () => {
    server.use(
      http.post("/movements", () =>
        HttpResponse.json(errorBody("not_found", "Registro não encontrado."), { status: 404 }),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await fillCorrectionUpToTheDestination();
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Registro não encontrado.");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(within(alert).getByRole("button", { name: "Atualizar listas" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent(DESTINATION_STEP);
    expect(screen.queryByRole("textbox", { name: "Quantidade" })).toBeNull();
  });

  it("sends the person back to the product step when the API refuses the product of the origin", async () => {
    server.use(
      http.post("/movements", () =>
        HttpResponse.json(errorBody("invalid", "O produto não é do estoque.", "lines.0.product_id"), {
          status: 422,
        }),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await fillCorrectionUpToTheDestination();
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await stepHeading(PRODUCT_STEP);
    expect(politeStatus()).toHaveTextContent(
      "Voltamos para a etapa 2, Produto e quantidade: corrija o campo marcado.",
    );
    expect(screen.getByText("O produto não é do estoque.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus());
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveAttribute("aria-invalid", "true");
  });

  it("shows no error on the destination step the person has not reached", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await continueStep(PRODUCT_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByText("Informe a quantidade.")).toBeInTheDocument();
    expect(screen.queryByText("Escolha o parceiro que comprou.")).toBeNull();
    expect(politeStatus()).toHaveTextContent("Corrija 2 campos para continuar.");
  });
});

describe("MovementFormPage draft by step", () => {
  it("restores a transfer on the destination step with its three steps", async () => {
    window.sessionStorage.setItem(
      KEY,
      storedDraft(
        {
          kind: "transfer",
          transferType: "correction",
          product: "d1",
          productCategory: "fuel",
          quantity: 100_000,
          destinationOwner: "pj",
          reason: "Lançado no dono errado",
        },
        "destino",
      ),
    );
    renderPage(<MovementFormPage />, { queryClient: meQueryClient() });

    await stepHeading(DESTINATION_STEP);
    expect(screen.getByText("Etapa 3 de 3")).toBeInTheDocument();
    expect(screen.getByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(politeStatus()).toHaveTextContent(
      "Recuperamos o que você digitou. Etapa 3 de 3: Para onde.",
    );
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({
      kind: "transfer",
      transfer_purpose: "correction",
      reason: "Lançado no dono errado",
      lines: [
        { product_id: "d1", owner_id: null, quantity: 100_000 },
        { product_id: "d1", owner_id: "pj", quantity: 100_000 },
      ],
    });
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });

  it("starts again from the notice and leaves an empty form on the kind step", async () => {
    window.sessionStorage.setItem(
      KEY,
      storedDraft({ kind: "loss", product: "d1", productCategory: "fuel", reason: "Vazamento" }, "produto"),
    );
    renderPage(<MovementFormPage />, { queryClient: meQueryClient() });

    await stepHeading(PRODUCT_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Começar de novo" }));
    await userEvent.click(
      within(await screen.findByRole("alertdialog", { name: "Começar de novo?" })).getByRole("button", {
        name: "Começar de novo",
      }),
    );

    await stepHeading("Tipo");
    expect(screen.getByText("Etapa 1 de 2")).toBeInTheDocument();
    expect(screen.getByText("Escolha o tipo de movimento para continuar.")).toBeInTheDocument();
    expect(screen.queryByText("Recuperamos o que você digitou.")).toBeNull();
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });
});

describe("MovementFormPage without permission to read the products", () => {
  const member = () => restrictedTo("movement:create", "stock_balance:read", "harvest:read");

  it("disables the saving button and explains why, on every step", async () => {
    renderPage(<MovementFormPage />, { membership: member(), searchParams: "?tipo=exit&produto=p1" });

    await stepHeading(PRODUCT_STEP);
    const save = screen.getByRole("button", { name: "Registrar saída" });
    expect(save).toBeDisabled();
    expect(save).toHaveAccessibleDescription(/Você não tem permissão para ver os produtos\./);
    expect(screen.queryByRole("button", { name: "Registrar e adicionar outro" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading("Tipo");
    expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
    expect(screen.getByText("Você não tem permissão para ver os produtos.")).toBeInTheDocument();
  });

  it("keeps the form as it is when Enter is pressed in the quantity", async () => {
    renderPage(<MovementFormPage />, { membership: member(), searchParams: "?tipo=exit&produto=p1" });

    await stepHeading(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "5{Enter}");

    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(harness.sent).toEqual([]);
    expect(router.push).not.toHaveBeenCalled();
    expect(quantityBox()).toHaveValue("5");
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeDisabled();
  });
});

describe("MovementFormPage with the keyboard alone", () => {
  it("picks the kind with the arrow keys and Space and reaches Continuar with Tab", async () => {
    renderPage(<MovementFormPage />);

    await stepHeading("Tipo");
    await waitFor(() => expect(screen.getByRole("radio", { name: "Entrada" })).toHaveFocus());
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(screen.getByRole("radio", { name: "Saída" })).toHaveFocus());
    await userEvent.keyboard(" ");
    await waitFor(() => expect(screen.getByRole("radio", { name: "Saída" })).toBeChecked());
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Continuar" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    await stepHeading(PRODUCT_STEP);
    expect(politeStatus()).toHaveTextContent("Etapa 2 de 2: Produto e quantidade");
  });

  it("continues with Enter on the chosen kind", async () => {
    renderPage(<MovementFormPage />);

    await stepHeading("Tipo");
    await waitFor(() => expect(screen.getByRole("radio", { name: "Entrada" })).toHaveFocus());
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(screen.getByRole("radio", { name: "Saída" })).toHaveFocus());
    await userEvent.keyboard(" ");
    await waitFor(() => expect(screen.getByRole("radio", { name: "Saída" })).toBeChecked());
    await userEvent.keyboard("{Enter}");

    await stepHeading(PRODUCT_STEP);
    expect(screen.getByText("Etapa 2 de 2")).toBeInTheDocument();
  });

  it("registers with Enter in the quantity field", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await stepHeading(PRODUCT_STEP);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Diesel S10"),
    );
    await userEvent.type(quantityBox(), "7{Enter}");

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({
      kind: "exit",
      lines: [{ product_id: "d1", owner_id: null, quantity: 7_000 }],
    });
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
  });

  it("shows the errors of the step when Enter is pressed in an empty quantity field", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await stepHeading(PRODUCT_STEP);
    await userEvent.click(quantityBox());
    await userEvent.keyboard("{Enter}");

    expect(await screen.findByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByText("Informe a quantidade.")).toBeInTheDocument();
    expect(harness.sent).toEqual([]);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus());
  });
});

describe("MovementFormPage accessibility", () => {
  it("has no serious violation on the kind step, empty and with a transfer chosen", async () => {
    renderPage(<MovementFormPage />);
    await stepHeading("Tipo");

    expect(await seriousAxeViolations()).toEqual([]);

    await chooseKind("Transferência");
    expect(await screen.findByRole("group", { name: "Tipo de transferência" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation on the product step with its details open and its errors shown", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });
    await stepHeading(PRODUCT_STEP);
    await screen.findByText("Disponível: 3.000 L");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.type(quantityBox(), "1");
    await userEvent.clear(screen.getByRole("textbox", { name: "Data" }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    await screen.findByText("Informe a data.");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation on each step of a sale, with the price line", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });
    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "5");
    expect(await seriousAxeViolations()).toEqual([]);

    await continueStep(DESTINATION_STEP);
    await screen.findByText(/O financeiro cobra a última lousa lançada mais/);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation on the destination step of a transfer to another company", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });
    await stepHeading("Tipo");

    expect(await screen.findByText("Você não tem outra companhia do mesmo dono.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Correção de dono ou safra" }));
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "5");
    await continueStep(DESTINATION_STEP);
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation with the question about discarding open", async () => {
    renderPage(<MovementFormPage />);
    await chooseKind("Perda");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
  });
});
