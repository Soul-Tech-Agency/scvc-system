import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { draftKey, writeDraft } from "@/lib/drafts";
import { notify } from "@/lib/notify";
import { aHarvest, aPartner } from "@/test/factories";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { manualTicketDefaults } from "../schemas/manual-ticket-schema";
import { ME_ID } from "../test/factories";
import { activeCompany } from "../test/helpers";
import {
  MANUAL_TICKET_ID,
  aManualTicket,
  chooseReason,
  fillStepOne,
  fillStepTwo,
  joao,
  magno,
  moreData,
  next,
  openMoreData,
  pick,
  reachReview,
  renderManual,
  safra,
  serveManual,
  serveRecords,
  soja,
  stepHeading,
} from "../test/manual";
import { ManualTicketPage } from "./manual-ticket-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

function freezeClock(iso = "2026-12-15T15:00:00Z") {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(iso));
}

describe("ManualTicketPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveRecords();
    freezeClock();
    sessionStorage.clear();
  });

  afterEach(() => vi.useRealTimers());

  it("refuses a member without Criar ticket manual, even with ticket:create", () => {
    renderManual(<ManualTicketPage />, { membership: restrictedTo("ticket:create", "ticket:read") });
    expect(screen.getByText("Você não tem permissão para criar ticket manual.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para tickets" })).toHaveAttribute("href", "/balanca/tickets");
  });

  it("opens for a member with manual_ticket:create and blocks step 1 without product:read", async () => {
    renderManual(<ManualTicketPage />, { membership: restrictedTo("manual_ticket:create", "partner:read") });
    expect(screen.getByRole("heading", { level: 1, name: "Novo ticket manual" })).toBeInTheDocument();
    await stepHeading("O ticket");
    expect(screen.getAllByText("Você não tem permissão para ver os produtos.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
  });

  it("checks the required questions of step 1", async () => {
    renderManual(<ManualTicketPage />);
    await stepHeading("O ticket");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Escolha o sentido.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o produtor ou o estoque da companhia.")).toBeInTheDocument();
    expect(screen.getByText("Informe a placa do cavalo.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Placa do cavalo" })).toBeRequired();
  });

  it("shows the harvest only for an inbound grain product, and the plain line for an outbound one", async () => {
    renderManual(<ManualTicketPage />);
    await fillStepOne();
    await next("As pesagens");
    await openMoreData();
    expect(await screen.findByRole("combobox", { name: /Safra/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading("O ticket");
    await userEvent.click(screen.getByRole("radio", { name: "Saída" }));
    await next("As pesagens");
    await openMoreData();
    expect(screen.getByText("Na saída, o estoque escolhe a safra.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /Safra/ })).not.toBeInTheDocument();
  });

  it.each([
    ["grain", /Soja/, 1],
    ["a product that isn't grain", /Adubo/, 0],
  ])("says who chooses the harvest in the review only for grain: %s", async (_what, product, lines) => {
    renderManual(<ManualTicketPage />);
    await fillStepOne({ product });
    await next("As pesagens");
    await fillStepTwo();
    await next("Conferir");

    expect(screen.queryAllByText("Safra")).toHaveLength(lines);
    expect(screen.queryAllByText("O estoque escolhe")).toHaveLength(lines);
  });

  it("asks who receives the grain of an exit on step 1, without requiring it", async () => {
    const served = serveManual();
    renderManual(<ManualTicketPage />);
    await fillStepOne();
    expect(screen.getByText("O dono do grão que entra.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Cliente/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Saída" }));
    expect(await screen.findByText("Campo do cliente mostrado")).toBeInTheDocument();
    expect(screen.getByText("O dono do grão que sai.")).toBeInTheDocument();
    await next("As pesagens");
    await openMoreData();
    expect(screen.queryByRole("combobox", { name: /^Cliente/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading("O ticket");
    await pick("Cliente (opcional)", /Magno Antonio/);
    await next("As pesagens");
    await fillStepTwo();
    await next("Conferir");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await waitFor(() => expect(served.created).toHaveLength(1));
    expect(served.created[0].partners).toEqual({ producer: joao.id, customer: magno.id });
  });

  it("validates the weights and the times of step 2", async () => {
    renderManual(<ManualTicketPage />);
    await fillStepOne();
    await next("As pesagens");
    await fillStepTwo({ gross: "100001", tare: "14500", time: "13:00" });
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("O peso bruto não pode passar de 100.000 kg.")).toBeInTheDocument();
    expect(screen.getByText("A data da pesagem não pode ser depois de agora.")).toBeInTheDocument();
  });

  it("shows the live net weight in sacas for grain, the heavy note, and the zero-net notice", async () => {
    renderManual(<ManualTicketPage />);
    await fillStepOne();
    await next("As pesagens");
    await fillStepTwo();
    expect(screen.getByText("Peso líquido 18.000 kg (300,00 sc)")).toBeInTheDocument();
    const gross = screen.getByRole("textbox", { name: "Peso bruto" });
    await userEvent.clear(gross);
    await userEvent.type(gross, "62300");
    expect(screen.getByText("Peso alto: você vai confirmar de novo ao registrar.")).toBeInTheDocument();
    await userEvent.clear(gross);
    await userEvent.type(gross, "14500");
    expect(screen.getByText("O peso líquido fica em 0 kg: o ticket não vai para o estoque.")).toBeInTheDocument();
  });

  it("asks for the text of Outro, with at least 10 characters on one line and no counter", async () => {
    renderManual(<ManualTicketPage />);
    await fillStepOne();
    await next("As pesagens");
    await fillStepTwo();
    await openMoreData();
    expect(screen.getByRole("radio", { name: "Não informado" })).toBeChecked();
    await chooseReason("Outro");
    expect(await screen.findByText("Campo do motivo mostrado")).toBeInTheDocument();
    const text = screen.getByRole("textbox", { name: "Explique o motivo" });
    await userEvent.type(text, "curto");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Use pelo menos 10 caracteres.")).toBeInTheDocument();
    expect(screen.queryByText(/^5\//)).not.toBeInTheDocument();
  });

  it("takes the discounts of an entry by percentage and shows the kilograms and the final weight", async () => {
    const served = serveManual();
    renderManual(<ManualTicketPage />);
    await fillStepOne();
    await next("As pesagens");
    await fillStepTwo();
    await openMoreData();
    await userEvent.type(screen.getByRole("textbox", { name: "Umidade" }), "4");
    await userEvent.type(screen.getByRole("textbox", { name: "Impureza" }), "1");
    expect(screen.getByRole("textbox", { name: "Umidade" })).toHaveAccessibleDescription(/^720\skg$/);
    expect(screen.getByText(/^Total dos descontos: 900\skg · Peso final 17\.100\skg$/)).toBeInTheDocument();
    await next("Conferir");

    expect(screen.getByText("Umidade 4%, Impureza 1%")).toBeInTheDocument();
    expect(await screen.findByText(/o estoque lança a entrada de 17\.100\skg de Soja/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await waitFor(() => expect(served.created).toHaveLength(1));
    expect(served.created[0].manual_discounts).toEqual({ moisture: "4", impurity: "1" });
  });

  it("asks for no discount on an exit", async () => {
    renderManual(<ManualTicketPage />);
    await fillStepOne({ direction: "Saída" });
    await next("As pesagens");
    expect(moreData()).toHaveTextContent("1ª pesagem, motivo, documento e transporte.");
    expect(moreData()).not.toHaveTextContent(/descontos|safra/i);
    await openMoreData();
    expect(screen.queryByRole("textbox", { name: "Umidade" })).not.toBeInTheDocument();
  });

  it("registers with only the required fields, the review and the consequence line, and goes to the new ticket", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveManual();
    renderManual(<ManualTicketPage />);
    await reachReview({ plate: "abc-1d23" });

    expect(screen.getByText("Confira os dados. Ainda não foi salvo nada.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Para a carga que a balança não registrou. O ticket só entra no estoque depois que um responsável aprovar.",
      ),
    ).toBeInTheDocument();
    expect(
      await screen.findByText(
        "Ao registrar, o ticket espera a aprovação de um responsável. Depois dela, o estoque lança a entrada de 18.000 kg de Soja. O ticket recebe o número na hora.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("15/12/2026 09:12 (igual à 2ª)")).toBeInTheDocument();
    expect(screen.getByText("Não informado")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${MANUAL_TICKET_ID}`));
    expect(success).toHaveBeenCalledWith("Ticket manual M-12 registrado.");
    expect(served.created).toEqual([
      {
        direction: "inbound",
        product_id: "01960000-0000-7000-8000-0000000000d1",
        partners: { producer: "01960000-0000-7000-8000-000000000a91" },
        own_stock: false,
        harvest_id: null,
        gross_weight_kg: 32500,
        tare_weight_kg: 14500,
        second_weighing_at: "2026-12-15T09:12:00-03:00",
        tractor_plate: "ABC1D23",
        weight_confirmed: false,
      },
    ]);
  });

  it("sends the company's own stock as own_stock, never as a partner", async () => {
    const served = serveManual();
    renderManual(<ManualTicketPage />);
    await fillStepOne({ producer: /Estoque da companhia/ });
    await next("As pesagens");
    await fillStepTwo();
    await next("Conferir");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await waitFor(() => expect(served.created).toHaveLength(1));
    expect(served.created[0]).toMatchObject({ own_stock: true, partners: {} });
  });

  it("confirms a gross weight from 60.000 kg before sending, and Voltar sends nothing", async () => {
    const served = serveManual();
    renderManual(<ManualTicketPage />);
    await reachReview({ gross: "62300" });

    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    const dialog = await screen.findByRole("alertdialog", { name: /Confirmar o peso bruto de 62\.300\skg\?/ });
    expect(within(dialog).getByText("Peso bruto 62.300 kg · Tara 14.500 kg · Líquido 47.800 kg")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(served.created).toHaveLength(0);
    expect(screen.getByRole("heading", { level: 2, name: "Conferir" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    const again = await screen.findByRole("alertdialog");
    await userEvent.click(within(again).getByRole("button", { name: "Confirmar e registrar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(served.created).toHaveLength(1);
    expect(served.created[0]).toMatchObject({ gross_weight_kg: 62300, weight_confirmed: true });
  });

  it("reopens the dialog when the API still asks for the confirmation", async () => {
    const served = serveManual({
      answer: (body) =>
        body.weight_confirmed
          ? { status: 201, ticket: aManualTicket() }
          : {
              status: 422,
              code: "weight_confirmation_required",
              message: "Confirme o peso bruto: é de 60.000 kg ou mais.",
              field: "gross_weight_kg",
            },
    });
    renderManual(<ManualTicketPage />);
    await reachReview({ gross: "59000" });
    const gross = served.created;
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    const dialog = await screen.findByRole("alertdialog", { name: /Confirmar o peso bruto de 59\.000\skg\?/ });
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar e registrar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(gross.map((body) => body.weight_confirmed)).toEqual([false, true]);
  });

  it("takes a 422 on a field back to its step", async () => {
    serveManual({
      answer: () => ({ status: 422, code: "product_not_in_kilograms", message: "O ticket só aceita produto medido em quilos.", field: "product_id" }),
    });
    renderManual(<ManualTicketPage />);
    await reachReview();
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await stepHeading("O ticket");
    expect(await screen.findByText("O ticket só aceita produto medido em quilos.")).toBeInTheDocument();
  });

  it("never puts the plate in the URL", async () => {
    const updates: string[] = [];
    serveManual({ duplicates: () => ({ count: 1 }) });
    renderManual(<ManualTicketPage />, { onUrlUpdate: (event) => updates.push(event.queryString) });
    await reachReview({ plate: "ABC1D23" });
    await screen.findByText(/Já existe um ticket com a placa ABC1D23/);
    expect(updates.length).toBeGreaterThan(0);
    for (const update of updates) expect(update).not.toContain("ABC1D23");
  });

  describe("a clerk without ticket:read", () => {
    const clerk = restrictedTo("manual_ticket:create", "product:read", "partner:read");

    it("stays on the cleared form with one save button and a toast without Ver ticket", async () => {
      const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
      serveManual();
      const { queryClient } = renderManual(<ManualTicketPage />, { membership: clerk });
      expect(screen.queryByRole("link", { name: "Tickets" })).not.toBeInTheDocument();
      await reachReview();
      expect(screen.queryByRole("button", { name: "Registrar e adicionar outro" })).not.toBeInTheDocument();

      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));

      await stepHeading("O ticket");
      expect(success).toHaveBeenCalledWith("Ticket manual M-12 registrado. Formulário limpo.");
      expect(router.push).not.toHaveBeenCalled();
      expect(screen.getByRole("radio", { name: "Entrada" })).toBeChecked();
      expect(screen.getByText("Ticket manual M-12 registrado. Formulário limpo. Etapa 1 de 3.")).toBeInTheDocument();
      expect(queryClient.getQueryData(["weighing", "tickets", "detail", MANUAL_TICKET_ID])).toBeUndefined();
    });

    it("cancels to the home and offers Ir para o início without permission", async () => {
      renderManual(<ManualTicketPage />, { membership: clerk });
      await stepHeading("O ticket");
      await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
      expect(router.push).toHaveBeenCalledWith("/");
    });

    it("offers Ir para o início in the no-permission state", () => {
      renderManual(<ManualTicketPage />, { membership: restrictedTo("product:read") });
      expect(screen.getByRole("link", { name: "Ir para o início" })).toHaveAttribute("href", "/");
    });
  });

  it("shows the closed harvest refusal on the review", async () => {
    serveManual({
      answer: () => ({
        status: 422,
        code: "manual_ticket_harvest_closed",
        message: "A safra Soja 2025/26 está fechada. Reabra a safra para lançar um ticket nela.",
      }),
    });
    renderManual(<ManualTicketPage />);
    await reachReview();
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "A safra Soja 2025/26 está fechada. Reabra a safra para lançar um ticket nela.",
    );
    await userEvent.click(screen.getByRole("button", { name: "Mudar a data" }));
    await stepHeading("As pesagens");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "2ª pesagem" })).toHaveFocus());
  });

  it("goes back to step 1 with the missing record notice on a 404", async () => {
    serveManual({ answer: () => ({ status: 404, code: "not_found", message: "Registro não encontrado." }) });
    renderManual(<ManualTicketPage />);
    await reachReview();
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await stepHeading("O ticket");
    expect(
      await screen.findByText("Algum cadastro deixou de existir: o produto, um parceiro ou a safra. Escolha de novo."),
    ).toBeInTheDocument();
  });

  it("toasts a forbidden answer with the API's message and keeps what was typed", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveManual({ answer: () => ({ status: 403, code: "forbidden", message: "Você não tem permissão para esta ação." }) });
    renderManual(<ManualTicketPage />);
    await reachReview();
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(screen.getByRole("heading", { level: 2, name: "Conferir" })).toBeInTheDocument();
  });

  it("warns of a possible duplicate with the codes, links in a new tab, and never blocks", async () => {
    const served = serveManual({
      duplicates: () => ({
        count: 1,
        matches: [{ id: "t-48213", code: "48213", origin: "scale", second_weighing_at: "2026-12-15T12:00:00Z" }],
      }),
    });
    renderManual(<ManualTicketPage />);
    await reachReview({ plate: "ABC1D23" });

    expect(
      await screen.findByText(
        "Já existe o ticket 48213 com a placa ABC1D23 neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar.",
      ),
    ).toBeInTheDocument();
    const link = screen.getByRole("link", { name: /Ver o ticket 48213/ });
    expect(link).toHaveAttribute("target", "_blank");
    expect(screen.getByText("Atenção: pode ser um ticket repetido.")).toBeInTheDocument();
    expect(served.checks).toEqual([
      { tractor_plate: "ABC1D23", direction: "inbound", second_weighing_at: "2026-12-15T09:12:00-03:00" },
    ]);
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await waitFor(() => expect(served.created).toHaveLength(1));
  });

  it("warns with the count only when the member cannot read tickets", async () => {
    serveManual({ duplicates: () => ({ count: 2 }) });
    renderManual(<ManualTicketPage />, {
      membership: restrictedTo("manual_ticket:create", "product:read", "partner:read"),
    });
    await reachReview({ plate: "ABC1D23" });
    expect(
      await screen.findByText(
        "Já existem 2 tickets com a placa ABC1D23 neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Ver o ticket/ })).not.toBeInTheDocument();
  });

  it("registers and keeps direction, product, reason and day for the next one", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveManual();
    renderManual(<ManualTicketPage />);
    await reachReview({ reason: "Ticket antigo em papel" });
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]);

    await stepHeading("O ticket");
    expect(screen.getByRole("radio", { name: "Entrada" })).toBeChecked();
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja");
    expect(screen.getByRole("combobox", { name: "Produtor" })).not.toHaveTextContent("João da Silva");
    expect(screen.getByRole("textbox", { name: "Placa do cavalo" })).toHaveValue("");
    expect(await screen.findByText(/Ticket manual M-12 registrado. Formulário limpo./)).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
    expect(success).toHaveBeenCalledWith("Ticket manual M-12 registrado. Formulário limpo.", {
      action: { label: "Ver ticket", onClick: expect.any(Function) },
    });
    await pick("Produtor", /João da Silva/);
    await userEvent.type(screen.getByRole("textbox", { name: "Placa do cavalo" }), "ABC1D23");
    await next("As pesagens");
    expect(screen.getByRole("radio", { name: "Ticket antigo em papel" })).toBeChecked();
  });

  it("opens the ticket from the toast after the form was left", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveManual();
    const { unmount } = renderManual(<ManualTicketPage />);
    await reachReview();
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]);
    await stepHeading("O ticket");

    unmount();
    success.mock.calls[0]?.[1]?.action?.onClick();

    expect(router.push).toHaveBeenCalledExactlyOnceWith(`/balanca/tickets/${MANUAL_TICKET_ID}`);
  });

  it("leaves brokers, employees and suppliers out of the producer picker, unless they also have another role", async () => {
    serveRecords({
      partners: [
        joao,
        aPartner({ id: "01960000-0000-7000-8000-000000000a93", name: "Corretora Grão Certo", types: ["broker"] }),
        aPartner({ id: "01960000-0000-7000-8000-000000000a94", name: "Sítio Fornecedor", types: ["producer", "supplier"] }),
      ],
    });
    renderManual(<ManualTicketPage />);
    await stepHeading("O ticket");

    await userEvent.click(await screen.findByRole("combobox", { name: "Produtor" }));
    expect(await screen.findByRole("option", { name: /João da Silva/ })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: /Sítio Fornecedor/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /Corretora Grão Certo/ })).not.toBeInTheDocument();
  });

  it("limits the trailer plates to 5", async () => {
    renderManual(<ManualTicketPage />);
    await fillStepOne();
    await next("As pesagens");
    await openMoreData();
    const add = screen.getByRole("button", { name: "Adicionar placa da carreta" });
    for (let index = 0; index < 5; index += 1) await userEvent.click(add);
    expect(screen.getAllByRole("textbox", { name: /Placa \d da carreta/ })).toHaveLength(5);
    expect(add).toBeDisabled();
    expect(screen.getByText("No máximo 5 placas da carreta.")).toBeInTheDocument();
  });

  it("keeps the plates out of the draft", async () => {
    renderManual(<ManualTicketPage />);
    await fillStepOne();
    await next("As pesagens");
    await chooseReason("Pesado em outra balança");
    await waitFor(
      () => {
        const stored = Object.keys(sessionStorage).map((key) => sessionStorage.getItem(key) ?? "");
        expect(stored.some((value) => value.includes("other_scale"))).toBe(true);
      },
      { timeout: 4_000 },
    );
    const stored = Object.keys(sessionStorage).map((key) => sessionStorage.getItem(key) ?? "").join("");
    expect(stored).not.toContain("ABC1D23");
  });

  describe("Mais dados (opcional)", () => {
    it("starts closed, names what it holds, and comes back open once something in it was filled", async () => {
      renderManual(<ManualTicketPage />);
      await fillStepOne();
      await next("As pesagens");
      expect(moreData()).toHaveAttribute("aria-expanded", "false");
      expect(moreData()).toHaveTextContent("Descontos, safra, 1ª pesagem, motivo, documento, cliente e transporte.");
      expect(screen.queryByRole("radio", { name: "Não informado" })).not.toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
      await stepHeading("O ticket");
      await next("As pesagens");
      expect(moreData()).toHaveAttribute("aria-expanded", "false");
      await openMoreData();
      await userEvent.type(screen.getByRole("textbox", { name: /Nº do documento de origem/ }), "8841");
      await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
      await stepHeading("O ticket");
      await next("As pesagens");
      expect(moreData()).toHaveAttribute("aria-expanded", "true");
      expect(screen.getByRole("textbox", { name: /Nº do documento de origem/ })).toHaveValue("8841");
    });

    it("opens on an error inside it with the focus on the field, and closes only by hand once it is fixed", async () => {
      renderManual(<ManualTicketPage />);
      await fillStepOne();
      await next("As pesagens");
      await fillStepTwo();
      await openMoreData();
      await userEvent.type(screen.getByRole("textbox", { name: "Hora da 1ª pesagem" }), "08:00");
      await userEvent.click(moreData());
      expect(moreData()).toHaveAttribute("aria-expanded", "false");

      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      expect(await screen.findByText("Informe a data e a hora juntas.")).toBeInTheDocument();
      await waitFor(() => expect(screen.getByRole("textbox", { name: /^1ª pesagem/ })).toHaveFocus());
      await userEvent.click(moreData());
      expect(moreData()).toHaveAttribute("aria-expanded", "true");

      await userEvent.type(screen.getByRole("textbox", { name: /^1ª pesagem/ }), "15122026");
      await waitFor(() => expect(screen.queryByText("Informe a data e a hora juntas.")).not.toBeInTheDocument());
      expect(moreData()).toHaveAttribute("aria-expanded", "true");
      await userEvent.click(moreData());
      expect(moreData()).toHaveAttribute("aria-expanded", "false");
    });

    it("opens when the date falls in more than one harvest, so the warning is read, and closes by hand", async () => {
      serveRecords({
        harvests: [
          safra,
          aHarvest({
            id: "01960000-0000-7000-8000-0000000000f2",
            name: "Soja tardia 2026/27",
            starts_on: "2026-12-10",
            ends_on: "2027-05-31",
          }),
        ],
      });
      renderManual(<ManualTicketPage />);
      await fillStepOne();
      await next("As pesagens");
      await waitFor(() => expect(moreData()).toHaveAttribute("aria-expanded", "true"));
      expect(screen.getByRole("combobox", { name: /Safra/ })).toHaveAccessibleDescription(
        /Esta data cai em mais de uma safra de soja\./,
      );
      await userEvent.click(moreData());
      expect(moreData()).toHaveAttribute("aria-expanded", "false");

      const date = screen.getByRole("textbox", { name: "2ª pesagem" });
      await userEvent.clear(date);
      await userEvent.type(date, "01122026");
      expect(moreData()).toHaveAttribute("aria-expanded", "false");
      const regions = screen.getAllByRole("status");
      const isSaid = () => regions.some((region) => region.textContent?.includes("Esta data cai em mais de uma safra de soja."));
      expect(isSaid()).toBe(false);
      await userEvent.clear(date);
      await userEvent.type(date, "14122026");
      expect(moreData()).toHaveAttribute("aria-expanded", "true");
      expect(isSaid()).toBe(true);
      expect(date).toHaveFocus();
    });

    it("shows the refusal of a server that still requires the reason, and sends the one chosen", async () => {
      const served = serveManual({
        answer: (body) =>
          body.reason
            ? { status: 201, ticket: aManualTicket() }
            : { status: 422, code: "invalid", message: "Escolha o motivo.", field: "reason" },
      });
      renderManual(<ManualTicketPage />);
      await reachReview();
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await stepHeading("As pesagens");
      expect(await screen.findByText("Escolha o motivo.")).toBeInTheDocument();
      await waitFor(() => expect(screen.getByRole("radio", { name: "Não informado" })).toHaveFocus());

      await chooseReason("Ticket antigo em papel");
      await waitFor(() => expect(screen.queryByText("Escolha o motivo.")).not.toBeInTheDocument());
      await next("Conferir");
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${MANUAL_TICKET_ID}`));
      expect(served.created.map((body) => body.reason)).toEqual([undefined, "paper_ticket"]);
    });

    it("lets the person undo the reason", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await reachReview({ reason: "Balança fora do ar" });
      expect(screen.getByText("Balança fora do ar")).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Editar etapa As pesagens" }));
      await stepHeading("As pesagens");
      await userEvent.click(screen.getByRole("radio", { name: "Não informado" }));
      await userEvent.click(screen.getByRole("button", { name: "Voltar à conferência" }));
      await stepHeading("Conferir");
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await waitFor(() => expect(served.created).toHaveLength(1));
      expect(served.created[0]).not.toHaveProperty("reason");
    });

    it("opens when the restored draft left out the trailer plates, so they are typed again", async () => {
      writeDraft(draftKey(ME_ID, activeCompany.id, "ticket-manual"), {
        version: 1,
        savedAt: "2026-12-15T14:50:00.000Z",
        step: "ticket",
        furthest: "pesagens",
        values: {
          ...manualTicketDefaults("2026-12-15"),
          direction: "inbound",
          product_id: soja.id,
          producer: joao.id,
          tractor_plate: undefined,
          trailer_plates: undefined,
        },
        omitted: ["tractor_plate", "trailer_plates"],
      });
      renderManual(<ManualTicketPage />);
      await stepHeading("O ticket");
      await userEvent.type(screen.getByRole("textbox", { name: "Placa do cavalo" }), "ABC1D23");
      await next("As pesagens");
      expect(moreData()).toHaveAttribute("aria-expanded", "true");
      expect(screen.getByRole("button", { name: "Adicionar placa da carreta" })).toBeInTheDocument();
    });

    it("restores a draft of the longer form with everything typed, and asks only for the plates again", async () => {
      const served = serveManual();
      writeDraft(draftKey(ME_ID, activeCompany.id, "ticket-manual"), {
        version: 1,
        savedAt: "2026-12-15T14:50:00.000Z",
        step: "transporte",
        furthest: "transporte",
        values: {
          ...manualTicketDefaults("2026-12-15"),
          direction: "inbound",
          product_id: soja.id,
          producer: joao.id,
          customer: magno.id,
          harvest_id: safra.id,
          gross_weight_kg: 32_500,
          tare_weight_kg: 14_500,
          manual_discounts: { moisture: "4", impurity: "", burnt: "", broken: "", damaged: "" },
          second_time: "09:12",
          first_date: "2026-12-15",
          first_time: "08:00",
          reason: "other",
          reason_text: "Balança sem energia",
          source_document: "8841",
          carrier: joao.id,
          tractor_plate: undefined,
          trailer_plates: undefined,
        },
        omitted: ["tractor_plate"],
      });
      renderManual(<ManualTicketPage />);
      await stepHeading("O ticket");
      expect(screen.getByText("Por segurança, não guardamos: placa do cavalo. Preencha de novo.")).toBeInTheDocument();
      await userEvent.type(screen.getByRole("textbox", { name: "Placa do cavalo" }), "ABC1D23");
      await next("As pesagens");
      expect(moreData()).toHaveAttribute("aria-expanded", "true");
      expect(screen.getByRole("textbox", { name: "Umidade" })).toHaveValue("4");
      await next("Conferir");
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await waitFor(() => expect(served.created).toHaveLength(1));
      expect(served.created[0]).toEqual({
        direction: "inbound",
        product_id: soja.id,
        partners: { producer: joao.id, customer: magno.id, carrier: joao.id },
        own_stock: false,
        harvest_id: safra.id,
        gross_weight_kg: 32_500,
        tare_weight_kg: 14_500,
        manual_discounts: { moisture: "4" },
        first_weighing_at: "2026-12-15T08:00:00-03:00",
        second_weighing_at: "2026-12-15T09:12:00-03:00",
        tractor_plate: "ABC1D23",
        reason: "other",
        reason_text: "Balança sem energia",
        source_document: "8841",
        weight_confirmed: false,
      });
    });
  });
});
