import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { draftKey } from "@/lib/drafts";
import { aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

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

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PRODUCT_STEP = "Produto e quantidade";
const DESTINATION_STEP = "Para onde";
const KEY = draftKey(aUser().id, activeCompany.id, "movimento");

let harness: FormHarness;

const politeStatus = () =>
  screen
    .getAllByRole("status")
    .find((element) => element.tagName === "P" && element.className.includes("sr-only"));

function storedDraft(values: Record<string, unknown>, step = "produto") {
  return JSON.stringify({
    version: 1,
    savedAt: new Date().toISOString(),
    step,
    furthest: step,
    values,
    omitted: [],
  });
}

async function fillCorrection() {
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

describe("MovementFormPage steps", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
  });

  it("opens the farm manager's link on the product step, with the kind done and reachable", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&usada_na_safra=h1" });

    await stepHeading(PRODUCT_STEP);
    expect(screen.getByText("Etapa 2 de 2")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeInTheDocument();
    await chooseProduct(/^Diesel S10/);
    expect(screen.getByRole("combobox", { name: "Usado na safra (opcional)" })).toHaveTextContent("Soja 2025/26");

    const nav = screen.getByRole("navigation", { name: "Etapas" });
    await userEvent.click(within(nav).getByRole("button", { name: "Tipo, etapa 1 de 2, concluída" }));

    await stepHeading("Tipo");
    expect(screen.getByRole("radio", { name: "Saída" })).toBeChecked();
  });

  it("opens a transfer link on the kind step, to ask for the type of transfer", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=d1" });

    await stepHeading("Tipo");
    expect(screen.getByText("Etapa 1 de 3")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Transferência" })).toBeChecked();
  });

  it("recounts the steps when the kind moves to or from a transfer", async () => {
    renderPage(<MovementFormPage />);
    await stepHeading("Tipo");

    await chooseKind("Transferência");
    await waitFor(() => expect(politeStatus()).toHaveTextContent("Agora são 3 etapas."));
    expect(screen.getByText("Etapa 1 de 3")).toBeInTheDocument();

    await chooseKind("Saída");
    await waitFor(() => expect(politeStatus()).toHaveTextContent("Agora são 2 etapas."));
    expect(screen.getByText("Etapa 1 de 2")).toBeInTheDocument();
  });

  it("takes the person back to the kind step when the API refuses the type of transfer", async () => {
    server.use(
      http.post("/movements", () =>
        HttpResponse.json(errorBody("invalid", "Tipo de transferência inválido.", "transfer_purpose"), {
          status: 422,
        }),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await fillCorrection();
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await stepHeading("Tipo");
    expect(politeStatus()).toHaveTextContent("Voltamos para a etapa 1, Tipo: corrija o campo marcado.");
    expect(screen.getByText("Tipo de transferência inválido.")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: "Correção de dono ou safra" })).toHaveFocus(),
    );
  });

  it("registers a transfer and starts another on the kind step, asking the type again", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await fillCorrection();
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]);

    await stepHeading("Tipo");
    expect(politeStatus()).toHaveTextContent("Transferência registrada. Formulário limpo. Etapa 1 de 3.");
    expect(harness.sent).toHaveLength(1);
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: "Transferência" })).toBeChecked();
    for (const radio of within(screen.getByRole("group", { name: "Tipo de transferência" })).getAllByRole("radio")) {
      expect(radio).not.toBeChecked();
    }
  });
});

describe("MovementFormPage draft", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
  });

  it("keeps what was typed in this tab and restores it on the step where the person was", async () => {
    const { unmount } = renderPage(<MovementFormPage />, { queryClient: meQueryClient() });
    await chooseKind("Saída");
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "12");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo (opcional)" }), "Trator 2");

    window.dispatchEvent(new Event("pagehide"));

    const stored = JSON.parse(window.sessionStorage.getItem(KEY) ?? "{}");
    expect(window.localStorage.getItem(KEY)).toBeNull();
    expect(stored).toMatchObject({
      version: 1,
      step: "produto",
      omitted: [],
      values: { kind: "exit", product: "d1", quantity: 12_000, reason: "Trator 2" },
    });
    unmount();

    renderPage(<MovementFormPage />, { queryClient: meQueryClient() });

    await stepHeading(PRODUCT_STEP);
    expect(screen.getByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(screen.queryByText(/Por segurança/)).toBeNull();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Diesel S10"));
    expect(quantityBox()).toHaveValue("12");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({ kind: "exit", reason: "Trator 2" });
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });

  it("keeps a harvest the person picked by hand when the draft comes back", async () => {
    window.sessionStorage.setItem(
      KEY,
      storedDraft({ kind: "exit", product: "p1", productCategory: "grain", harvest: "h2", quantity: 100_000 }),
    );
    renderPage(<MovementFormPage />, { queryClient: meQueryClient() });

    await stepHeading(PRODUCT_STEP);
    expect(await screen.findByText("Disponível: 2.000 kg")).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 60));

    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27");
    expect(screen.queryByText("Sugerida")).toBeNull();
  });

  it("applies no draft when the link carries a preset", async () => {
    window.sessionStorage.setItem(KEY, storedDraft({ kind: "loss", product: "d1", reason: "Vazamento" }));
    renderPage(<MovementFormPage />, { queryClient: meQueryClient(), searchParams: "?tipo=entry" });

    await stepHeading(PRODUCT_STEP);
    expect(screen.queryByText("Recuperamos o que você digitou.")).toBeNull();
    expect(screen.getByRole("button", { name: "Registrar entrada" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Escolha o produto");
  });

  it("throws the draft away with Cancelar and Descartar", async () => {
    renderPage(<MovementFormPage />, { queryClient: meQueryClient() });
    await chooseKind("Perda");
    window.dispatchEvent(new Event("pagehide"));
    expect(window.sessionStorage.getItem(KEY)).not.toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(
      within(await screen.findByRole("alertdialog", { name: "Descartar as alterações?" })).getByRole("button", {
        name: "Descartar",
      }),
    );

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });
});
