import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LOST_ANSWER_MESSAGE } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";
import { aCompany, aMovement, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { renderPage, servePartners } from "../test/helpers";
import {
  continueStep,
  freezeClock,
  newHarvest,
  quantityBox,
  serveMovementForm,
  sister,
  stepHeading,
  type FormHarness,
} from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PRODUCT_STEP = "Produto e quantidade";
const DESTINATION_STEP = "Para onde";

let harness: FormHarness;

const fail = (code: string, message: string, field?: string, status = 422) =>
  server.use(
    http.post("/movements", () =>
      HttpResponse.json(errorBody(code, message, field), { status }),
    ),
  );

async function sendExit() {
  await stepHeading(PRODUCT_STEP);
  await userEvent.type(quantityBox(), "1");
  await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
}

async function sendCorrection() {
  await userEvent.click(await screen.findByRole("radio", { name: "Correção de dono ou safra" }));
  await continueStep(PRODUCT_STEP);
  await userEvent.type(quantityBox(), "1");
  await continueStep(DESTINATION_STEP);
  await userEvent.click(
    within(screen.getByRole("group", { name: "Para" })).getByRole("combobox", { name: "Dono" }),
  );
  await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Lançado no dono errado");
  await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
}

async function sendSale() {
  await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
  await continueStep(PRODUCT_STEP);
  await userEvent.type(quantityBox(), "1");
  await continueStep(DESTINATION_STEP);
  await userEvent.click(
    within(screen.getByRole("group", { name: "Para" })).getByRole("combobox", { name: "Dono" }),
  );
  await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
  await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
}

async function sendToCompany() {
  await userEvent.click(await screen.findByRole("radio", { name: "Para outra companhia" }));
  await continueStep(PRODUCT_STEP);
  await userEvent.type(quantityBox(), "1");
  await continueStep(DESTINATION_STEP);
  await userEvent.click(screen.getByRole("combobox", { name: "Companhia de destino" }));
  await userEvent.click(await screen.findByRole("option", { name: "Cerealista Filial" }));
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Produto no destino" })).toHaveTextContent("Diesel S10"),
  );
  await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
}

type Case = {
  title: string;
  search: string;
  field: string;
  send: () => Promise<void>;
  target: () => HTMLElement;
};

const para = () => within(screen.getByRole("group", { name: "Para" }));

const cases: Case[] = [
  {
    title: "lines.0.quantity goes under Quantidade",
    search: "?tipo=exit&produto=d1",
    field: "lines.0.quantity",
    send: sendExit,
    target: () => screen.getByRole("textbox", { name: "Quantidade" }),
  },
  {
    title: "lines.0.product_id goes under Produto",
    search: "?tipo=exit&produto=d1",
    field: "lines.0.product_id",
    send: sendExit,
    target: () => screen.getByRole("combobox", { name: "Produto" }),
  },
  {
    title: "lines.0.owner_id goes under De quem é o estoque",
    search: "?tipo=exit&produto=d1",
    field: "lines.0.owner_id",
    send: sendExit,
    target: () => screen.getByRole("combobox", { name: "De quem é o estoque" }),
  },
  {
    title: "lines.0.cost goes under Custo total",
    search: "?tipo=entry&produto=d1",
    field: "lines.0.cost",
    send: async () => {
      await stepHeading(PRODUCT_STEP);
      await userEvent.type(quantityBox(), "1");
      await userEvent.type(await screen.findByRole("textbox", { name: "Custo total" }), "0");
      await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));
    },
    target: () => screen.getByRole("textbox", { name: "Custo total" }),
  },
  {
    title: "reason goes under Motivo",
    search: "?tipo=loss&produto=d1",
    field: "reason",
    send: async () => {
      await stepHeading(PRODUCT_STEP);
      await userEvent.type(quantityBox(), "1");
      await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Vazamento");
      await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));
    },
    target: () => screen.getByRole("textbox", { name: "Motivo" }),
  },
  {
    title: "direction goes under the direction group",
    search: "?tipo=adjustment&produto=d1",
    field: "direction",
    send: async () => {
      await userEvent.click(await screen.findByRole("radio", { name: "Diminuir o saldo" }));
      await continueStep(PRODUCT_STEP);
      await userEvent.type(quantityBox(), "1");
      await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Contagem");
      await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));
    },
    target: () => screen.getByRole("radio", { name: "Diminuir o saldo" }),
  },
  {
    title: "kind goes under the kind group",
    search: "?tipo=exit&produto=d1",
    field: "kind",
    send: sendExit,
    target: () => screen.getByRole("radio", { name: "Saída" }),
  },
  {
    title: "occurred_at goes under the date, opening Mais detalhes",
    search: "?tipo=exit&produto=d1",
    field: "occurred_at",
    send: sendExit,
    target: () => screen.getByRole("textbox", { name: "Data" }),
  },
  {
    title: "counterparty_id goes under Comprador, opening Mais detalhes",
    search: "?tipo=exit&produto=d1",
    field: "counterparty_id",
    send: sendExit,
    target: () => screen.getByRole("combobox", { name: "Comprador (opcional)" }),
  },
  {
    title: "used_in_harvest_id goes under Usado na safra",
    search: "?tipo=exit&produto=d1",
    field: "used_in_harvest_id",
    send: sendExit,
    target: () => screen.getByRole("combobox", { name: "Usado na safra (opcional)" }),
  },
  {
    title: "a correction's lines.1.owner_id goes under the Dono of Para",
    search: "?tipo=transfer&produto=d1",
    field: "lines.1.owner_id",
    send: sendCorrection,
    target: () => para().getByRole("combobox", { name: "Dono" }),
  },
  {
    title: "a sale's lines.1.owner_id goes under the buyer in Para",
    search: "?tipo=transfer&produto=d1",
    field: "lines.1.owner_id",
    send: sendSale,
    target: () => para().getByRole("combobox", { name: "Dono" }),
  },
  {
    title: "transfer_purpose goes under the transfer type",
    search: "?tipo=transfer&produto=d1",
    field: "transfer_purpose",
    send: sendCorrection,
    target: () => screen.getByRole("radio", { name: "Correção de dono ou safra" }),
  },
  {
    title: "lines.1.company_id goes under Companhia de destino",
    search: "?tipo=transfer&produto=d1",
    field: "lines.1.company_id",
    send: sendToCompany,
    target: () => screen.getByRole("combobox", { name: "Companhia de destino" }),
  },
  {
    title: "lines.1.product_id goes under Produto no destino",
    search: "?tipo=transfer&produto=d1",
    field: "lines.1.product_id",
    send: sendToCompany,
    target: () => screen.getByRole("combobox", { name: "Produto no destino" }),
  },
  {
    title: "lines.1.quantity goes under the single Quantidade",
    search: "?tipo=transfer&produto=d1",
    field: "lines.1.quantity",
    send: sendCorrection,
    target: () => screen.getByRole("textbox", { name: "Quantidade" }),
  },
];

describe("MovementFormPage API errors", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm({ companies: [aCompany(), sister] });
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it.each(cases)("a 422 invalid on $title", async ({ search, field, send, target }) => {
    const message = `Erro em ${field}.`;
    fail("invalid", message, field);
    renderPage(<MovementFormPage />, { searchParams: search });

    await send();

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(document.querySelector("[data-form-alert]")).toBeNull();
    await waitFor(() => expect(target()).toHaveAttribute("aria-invalid", "true"));
    expect(target()).toHaveAccessibleDescription(expect.stringContaining(message));
    expect(router.push).not.toHaveBeenCalled();
  });

  it("sends a field the form does not have to an alert at the top and focuses it", async () => {
    fail("invalid", "Campo desconhecido.", "lines.0.unknown");
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await sendExit();

    await waitFor(() => expect(document.querySelector("[data-form-alert]")).not.toBeNull());
    const alert = document.querySelector<HTMLElement>("[data-form-alert]");
    expect(alert).toHaveTextContent("Campo desconhecido.");
    await waitFor(() => expect(alert).toHaveFocus());
  });

  it("sends an owner error on the origin of a sale to the alert, since the origin is fixed", async () => {
    fail("invalid", "Dono da origem inválido.", "lines.0.owner_id");
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=d1" });

    await sendSale();

    await waitFor(() => expect(document.querySelector("[data-form-alert]")).toHaveTextContent("Dono da origem inválido."));
  });

  it("puts insufficient stock of a transfer under the single quantity, with what is available", async () => {
    fail("insufficient_stock", "Saldo insuficiente.");
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer&produto=d1" });

    await sendCorrection();

    expect(await screen.findByText("Saldo insuficiente.")).toBeInTheDocument();
    expect(screen.getByText("Disponível: 3.000 L.")).toBeInTheDocument();
    await waitFor(() => expect(quantityBox()).toHaveFocus());
  });

  it("says which closed harvest refuses the movement in the alert and keeps what was typed", async () => {
    const message = "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de registrar este movimento.";
    fail("harvest_closing_in_force", message);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await sendExit();

    await waitFor(() => expect(document.querySelector("[data-form-alert]")).toHaveTextContent(message));
    expect(quantityBox()).toHaveValue("1");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a conflict as a toast and keeps what was typed", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    fail("conflict", "Dois registros ao mesmo tempo. Tente de novo.", undefined, 409);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await sendExit();

    await waitFor(() => expect(error).toHaveBeenCalledWith("Dois registros ao mesmo tempo. Tente de novo."));
    expect(quantityBox()).toHaveValue("1");
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("says the answer was lost after a server failure and keeps what was typed", async () => {
    server.use(http.post("/movements", () => new HttpResponse(null, { status: 500 })));
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await sendExit();

    expect(await screen.findByText(LOST_ANSWER_MESSAGE)).toBeInTheDocument();
    expect(quantityBox()).toHaveValue("1");
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeEnabled();
  });

  it("says the answer was lost after a network failure and keeps what was typed", async () => {
    server.use(http.post("/movements", () => HttpResponse.error()));
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await sendExit();

    expect(await screen.findByText(LOST_ANSWER_MESSAGE)).toBeInTheDocument();
    expect(quantityBox()).toHaveValue("1");
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeEnabled();
  });

  it("submits once while the request runs and says it is registering", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    let calls = 0;
    server.use(
      http.post("/movements", async ({ response }) => {
        calls += 1;
        await hold;
        return response(201).json({ negative_balances: [], data: aMovement() });
      }),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await stepHeading(PRODUCT_STEP);
    await userEvent.type(quantityBox(), "1");
    await userEvent.dblClick(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByRole("button", { name: "Registrando…" })).toBeDisabled();
    release();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
    expect(calls).toBe(1);
  });

  it("clears an owner and a harvest that no longer exist when the lists are read again", async () => {
    server.use(
      http.post("/movements", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&dono=pj&safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "De quem é o estoque" })).toHaveTextContent("João da Silva"),
    );
    await userEvent.type(quantityBox(), "1");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    const alert = (await screen.findByText("Registro não encontrado.")).closest("[role=alert]");
    expect(alert).not.toBeNull();
    await waitFor(() => expect(alert).toHaveFocus());

    servePartners([]);
    server.use(
      http.get("/harvests", ({ response }) => response(200).json(pageOf([newHarvest]))),
      http.get("/harvests/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Atualizar listas" }));

    await waitFor(() => expect(screen.queryByText("Registro não encontrado.")).toBeNull());
    expect(screen.getByRole("combobox", { name: "De quem é o estoque" })).toHaveTextContent("Estoque da companhia");
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Safra" })).not.toHaveTextContent("Soja 2025/26"),
    );
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja");
  });

  it("keeps what still exists when the lists are read again", async () => {
    server.use(
      http.post("/movements", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1&dono=pj" });

    await stepHeading(PRODUCT_STEP);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "De quem é o estoque" })).toHaveTextContent("João da Silva"),
    );
    await userEvent.type(quantityBox(), "1");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    await screen.findByText("Registro não encontrado.");
    await userEvent.click(screen.getByRole("button", { name: "Atualizar listas" }));

    await waitFor(() => expect(screen.queryByText("Registro não encontrado.")).toBeNull());
    expect(screen.getByRole("combobox", { name: "De quem é o estoque" })).toHaveTextContent("João da Silva");
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Diesel S10");
    expect(quantityBox()).toHaveValue("1");
  });

  it("does not guess which field a 404 without a field refers to", async () => {
    server.use(
      http.post("/movements", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1" });

    await sendExit();

    await screen.findByRole("button", { name: "Atualizar listas" });
    for (const element of screen.getAllByRole("combobox")) {
      expect(element).not.toHaveAttribute("aria-invalid", "true");
    }
    expect(quantityBox()).not.toHaveAttribute("aria-invalid", "true");
    expect(harness.sent).toHaveLength(0);
  });
});
