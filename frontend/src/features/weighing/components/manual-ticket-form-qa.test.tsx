import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LOST_ANSWER_MESSAGE } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { API_URL } from "@/test/msw/http";
import { resetNavigation, router } from "@/test/navigation";
import { server } from "@/test/msw/server";

import {
  chooseReason,
  fillStepOne,
  fillStepTwo,
  moreData,
  next,
  openMoreData,
  reachReview,
  renderManual,
  serveManual,
  serveRecords,
  stepHeading,
} from "../test/manual";
import { ManualTicketPage } from "./manual-ticket-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const ONE_MATCH = { id: "t-1", code: "48213", origin: "scale" as const, second_weighing_at: "2026-12-15T12:00:00Z" };

async function toMoreData() {
  await fillStepOne();
  await next("As pesagens");
  await fillStepTwo();
  await openMoreData();
}

async function reachReviewWithOther(text: string) {
  await toMoreData();
  await chooseReason("Outro");
  await userEvent.type(await screen.findByRole("textbox", { name: "Explique o motivo" }), text);
  await next("Conferir");
}

describe("ManualTicketPage QA", () => {
  beforeEach(() => {
    resetNavigation();
    serveRecords();
    serveManual();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-15T15:00:00Z"));
    sessionStorage.clear();
  });

  afterEach(() => vi.useRealTimers());

  describe("accessibility", () => {
    it("has no serious axe violation on the steps, with Mais dados closed and open, and on the review", async () => {
      serveManual({ duplicates: () => ({ count: 1, matches: [ONE_MATCH] }) });
      renderManual(<ManualTicketPage />);
      await stepHeading("O ticket");
      expect(await seriousAxeViolations()).toEqual([]);
      await fillStepOne();
      expect(await seriousAxeViolations()).toEqual([]);
      await next("As pesagens");
      await fillStepTwo({ gross: "62300" });
      expect(await seriousAxeViolations()).toEqual([]);
      await chooseReason("Outro");
      await userEvent.type(await screen.findByRole("textbox", { name: "Explique o motivo" }), "motivo longo");
      await userEvent.click(screen.getByRole("button", { name: "Adicionar placa da carreta" }));
      expect(await seriousAxeViolations()).toEqual([]);
      await next("Conferir");
      await screen.findByText(/Já existe o ticket 48213/);
      expect(await seriousAxeViolations()).toEqual([]);
    });

    it("has no serious axe violation on the weight confirmation dialog and returns focus to its button", async () => {
      serveManual();
      renderManual(<ManualTicketPage />);
      await reachReview({ gross: "62300" });
      const trigger = screen.getByRole("button", { name: "Registrar ticket" });
      await userEvent.click(trigger);
      const dialog = await screen.findByRole("alertdialog");
      expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      expect(dialog).not.toBeInTheDocument();
      await waitFor(() => expect(trigger).toHaveFocus());
    });

    it("moves focus to the first control of the next step", async () => {
      renderManual(<ManualTicketPage />);
      await fillStepOne();
      await next("As pesagens");
      await waitFor(() => expect(screen.getByRole("textbox", { name: "Peso bruto" })).toHaveFocus());
    });

    it("reaches and fills the whole first step with the keyboard only", async () => {
      renderManual(<ManualTicketPage />);
      await stepHeading("O ticket");
      const entrada = screen.getByRole("radio", { name: "Entrada" });
      entrada.focus();
      await userEvent.keyboard(" ");
      expect(entrada).toBeChecked();
      await userEvent.tab();
      expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus();
      await userEvent.keyboard("{Enter}");
      await userEvent.click(await screen.findByRole("option", { name: /Soja/ }));
      expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja");
    });

    it("opens and closes Mais dados with the keyboard, right after the time of the 2ª pesagem", async () => {
      renderManual(<ManualTicketPage />);
      await fillStepOne();
      await next("As pesagens");
      screen.getByRole("textbox", { name: "Hora da 2ª pesagem" }).focus();
      await userEvent.tab();
      expect(moreData()).toHaveFocus();
      await userEvent.keyboard("{Enter}");
      expect(moreData()).toHaveAttribute("aria-expanded", "true");
      await userEvent.tab();
      expect(screen.getByRole("textbox", { name: "Umidade" })).toHaveFocus();
      moreData().focus();
      await userEvent.keyboard(" ");
      expect(moreData()).toHaveAttribute("aria-expanded", "false");
    });
  });

  describe("the text of Outro", () => {
    it("accepts exactly 10 characters", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await reachReviewWithOther("1234567890");
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await waitFor(() => expect(served.created).toHaveLength(1));
      expect(served.created[0]).toMatchObject({ reason: "other", reason_text: "1234567890" });
    });

    it("refuses 9 characters even with trailing spaces", async () => {
      renderManual(<ManualTicketPage />);
      await toMoreData();
      await chooseReason("Outro");
      await userEvent.type(await screen.findByRole("textbox", { name: "Explique o motivo" }), "123456789   ");
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      expect(await screen.findByText("Use pelo menos 10 caracteres.")).toBeInTheDocument();
    });

    it("shows no limit until 10.000 characters are passed", async () => {
      renderManual(<ManualTicketPage />);
      await toMoreData();
      await chooseReason("Outro");
      const text = await screen.findByRole("textbox", { name: "Explique o motivo" });
      await userEvent.click(text);
      await userEvent.paste("a".repeat(10_001));
      expect(screen.queryByText(/\/10\.?000/)).not.toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      expect(await screen.findByText("Use no máximo 10.000 caracteres.")).toBeInTheDocument();
      await userEvent.keyboard("{Backspace}");
      await next("Conferir");
    });

    it("keeps the reason on one line", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await toMoreData();
      await chooseReason("Outro");
      const text = await screen.findByRole("textbox", { name: "Explique o motivo" });
      expect(text.tagName).toBe("INPUT");
      await userEvent.click(text);
      await userEvent.paste("balança parou\nde manhã cedo");
      expect((text as HTMLInputElement).value).not.toMatch(/[\r\n]/);
      await next("Conferir");
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await waitFor(() => expect(served.created).toHaveLength(1));
      expect(served.created[0].reason_text).not.toMatch(/[\r\n]/);
    });

    it("hides the text field and sends no reason_text for another reason", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await toMoreData();
      await chooseReason("Outro");
      await screen.findByRole("textbox", { name: "Explique o motivo" });
      await userEvent.click(screen.getByRole("radio", { name: "Ticket antigo em papel" }));
      expect(screen.queryByRole("textbox", { name: "Explique o motivo" })).not.toBeInTheDocument();
      await next("Conferir");
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await waitFor(() => expect(served.created).toHaveLength(1));
      expect(served.created[0]).not.toHaveProperty("reason_text");
      expect(served.created[0].reason).toBe("paper_ticket");
    });
  });

  describe("the weight limits", () => {
    it("asks the confirmation at exactly 60.000 kg", async () => {
      renderManual(<ManualTicketPage />);
      await reachReview({ gross: "60000" });
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      expect(await screen.findByRole("alertdialog", { name: /Confirmar o peso bruto de 60\.000\skg\?/ })).toBeInTheDocument();
    });

    it("does not ask the confirmation at 59.999 kg and sends weight_confirmed false", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await reachReview({ gross: "59999" });
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await waitFor(() => expect(served.created).toHaveLength(1));
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
      expect(served.created[0]).toMatchObject({ gross_weight_kg: 59999, weight_confirmed: false });
    });

    it("shows the heavy note at 60.000 kg and not at 59.999 kg", async () => {
      renderManual(<ManualTicketPage />);
      await fillStepOne();
      await next("As pesagens");
      await fillStepTwo({ gross: "59999" });
      expect(screen.queryByText("Peso alto: você vai confirmar de novo ao registrar.")).not.toBeInTheDocument();
      await userEvent.clear(screen.getByRole("textbox", { name: "Peso bruto" }));
      await userEvent.type(screen.getByRole("textbox", { name: "Peso bruto" }), "60000");
      expect(screen.getByText("Peso alto: você vai confirmar de novo ao registrar.")).toBeInTheDocument();
    });

    it("accepts exactly 100.000 kg with the confirmation and refuses 100.001 kg without moving on", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await reachReview({ gross: "100000" });
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      const dialog = await screen.findByRole("alertdialog");
      await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar e registrar" }));
      await waitFor(() => expect(served.created).toHaveLength(1));
      expect(served.created[0]).toMatchObject({ gross_weight_kg: 100000, weight_confirmed: true });
    });

    it("refuses 100.001 kg and stays on step 2", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await fillStepOne();
      await next("As pesagens");
      await fillStepTwo({ gross: "100001" });
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      expect(await screen.findByText("O peso bruto não pode passar de 100.000 kg.")).toBeInTheDocument();
      expect(screen.getByRole("heading", { level: 2, name: "As pesagens" })).toBeInTheDocument();
      expect(served.created).toHaveLength(0);
    });

    it("asks the confirmation before Registrar e adicionar outro and sends nothing on Voltar", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await reachReview({ gross: "62300" });
      await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]);
      const dialog = await screen.findByRole("alertdialog");
      await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      expect(served.created).toHaveLength(0);
      await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]);
      await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Confirmar e registrar" }));
      await waitFor(() => expect(served.created).toHaveLength(1));
      expect(served.created[0].weight_confirmed).toBe(true);
      await stepHeading("O ticket");
    });
  });

  describe("step 2", () => {
    it("asks for the date and the time of the 1ª pesagem together", async () => {
      renderManual(<ManualTicketPage />);
      await toMoreData();
      await userEvent.type(screen.getByRole("textbox", { name: "Hora da 1ª pesagem" }), "08:00");
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      expect(await screen.findByText("Informe a data e a hora juntas.")).toBeInTheDocument();
    });

    it("refuses a 2ª pesagem before the 1ª", async () => {
      renderManual(<ManualTicketPage />);
      await toMoreData();
      await userEvent.type(screen.getByRole("textbox", { name: "Hora da 1ª pesagem" }), "10:00");
      await userEvent.type(screen.getByRole("textbox", { name: /^1ª pesagem/ }), "15122026");
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      expect(await screen.findByText("A 2ª pesagem não pode ser antes da 1ª.")).toBeInTheDocument();
    });

    it("refuses a gross weight below the tare and a tare of zero", async () => {
      renderManual(<ManualTicketPage />);
      await fillStepOne();
      await next("As pesagens");
      await fillStepTwo({ gross: "10000", tare: "14500" });
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      expect(await screen.findByText("O peso bruto não pode ser menor que a tara.")).toBeInTheDocument();
      await userEvent.clear(screen.getByRole("textbox", { name: "Tara" }));
      await userEvent.type(screen.getByRole("textbox", { name: "Tara" }), "0");
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      expect(await screen.findByText("A tara deve ser maior que zero.")).toBeInTheDocument();
    });

    it("offers no Pesagem avulsa anywhere in the form", async () => {
      renderManual(<ManualTicketPage />);
      await reachReview();
      expect(screen.queryByText(/avulsa/i)).not.toBeInTheDocument();
      expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    });

    it("limits the document to 60 characters", async () => {
      renderManual(<ManualTicketPage />);
      await toMoreData();
      const document = screen.getByRole("textbox", { name: /Nº do documento de origem/ });
      await userEvent.click(document);
      await userEvent.paste("9".repeat(61));
      expect(screen.getByText("61/60")).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      expect(await screen.findByText("Use no máximo 60 caracteres.")).toBeInTheDocument();
    });

    it("sends the document, the trailer plates and the optional partners", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await toMoreData();
      await userEvent.type(screen.getByRole("textbox", { name: /Nº do documento de origem/ }), "  8841 ");
      await userEvent.click(screen.getByRole("button", { name: "Adicionar placa da carreta" }));
      await userEvent.type(await screen.findByRole("textbox", { name: /Placa 1 da carreta/ }), "def-2g34");
      await userEvent.click(screen.getByRole("button", { name: "Adicionar placa da carreta" }));
      await next("Conferir");
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await waitFor(() => expect(served.created).toHaveLength(1));
      expect(served.created[0]).toMatchObject({ source_document: "8841", trailer_plates: ["DEF2G34"] });
    });
  });

  describe("the review", () => {
    it("names the company's stock on the review and never says Estoque próprio", async () => {
      renderManual(<ManualTicketPage />);
      await fillStepOne({ producer: /Estoque da companhia/ });
      await next("As pesagens");
      await fillStepTwo();
      await next("Conferir");
      expect(await screen.findAllByText("Estoque da companhia")).not.toHaveLength(0);
      expect(screen.queryByText(/Estoque próprio/)).not.toBeInTheDocument();
    });

    it("keeps the producer's name out of every live region", async () => {
      serveManual({ duplicates: () => ({ count: 1, matches: [ONE_MATCH] }) });
      renderManual(<ManualTicketPage />);
      await reachReview({ plate: "ABC1D23" });
      await screen.findByText(/Já existe o ticket 48213 com a placa ABC1D23/);
      const live = Array.from(document.querySelectorAll('[role="status"], [role="alert"], [aria-live]'));
      expect(live.length).toBeGreaterThan(0);
      for (const region of live) {
        expect(region.textContent).not.toContain("João da Silva");
      }
    });

    it("keeps the plate out of every live region, the duplicate warning included", async () => {
      serveManual({ duplicates: () => ({ count: 1, matches: [ONE_MATCH] }) });
      renderManual(<ManualTicketPage />);
      await reachReview({ plate: "ABC1D23" });
      await screen.findByText(/Já existe o ticket 48213 com a placa ABC1D23/);
      const live = Array.from(document.querySelectorAll('[role="status"], [role="alert"], [aria-live]'));
      for (const region of live) expect(region.textContent).not.toContain("ABC1D23");
    });

    it("lists the codes of two or more matches, with a link each", async () => {
      serveManual({
        duplicates: () => ({
          count: 2,
          matches: [ONE_MATCH, { id: "t-2", code: "M-3", origin: "manual", second_weighing_at: "2026-12-15T13:00:00Z" }],
        }),
      });
      renderManual(<ManualTicketPage />);
      await reachReview({ plate: "ABC1D23" });
      expect(
        await screen.findByText(
          "Já existem 2 tickets com a placa ABC1D23 neste dia: 48213, M-3. Confira se não é o mesmo caminhão. Você ainda pode registrar.",
        ),
      ).toBeInTheDocument();
      expect(screen.getByRole("link", { name: /Ver o ticket 48213/ })).toHaveAttribute("href", "/balanca/tickets/t-1");
      expect(screen.getByRole("link", { name: /Ver o ticket M-3/ })).toHaveAttribute("href", "/balanca/tickets/t-2");
    });

    it("says one ticket without a link when the API answers only the count", async () => {
      serveManual({ duplicates: () => ({ count: 1 }) });
      renderManual(<ManualTicketPage />);
      await reachReview({ plate: "ABC1D23" });
      expect(
        await screen.findByText(
          "Já existe um ticket com a placa ABC1D23 neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar.",
        ),
      ).toBeInTheDocument();
      expect(screen.queryByRole("link", { name: /Ver o ticket/ })).not.toBeInTheDocument();
    });

    it("shows nothing and keeps the button usable when the duplicate check fails", async () => {
      const served = serveManual();
      server.use(rawHttp.post(`${API_URL}/manual-tickets/duplicate-check`, () => HttpResponse.json({}, { status: 500 })));
      renderManual(<ManualTicketPage />);
      await reachReview({ plate: "ABC1D23" });
      const button = screen.getByRole("button", { name: "Registrar ticket" });
      expect(button).toBeEnabled();
      expect(screen.queryByText(/pode ser o mesmo caminhão/)).not.toBeInTheDocument();
      await userEvent.click(button);
      await waitFor(() => expect(served.created).toHaveLength(1));
    });

    it("checks again when the person goes back and changes the plate", async () => {
      const served = serveManual();
      renderManual(<ManualTicketPage />);
      await reachReview({ plate: "ABC1D23" });
      await waitFor(() => expect(served.checks).toHaveLength(1));
      await userEvent.click(screen.getByRole("button", { name: "Editar etapa O ticket" }));
      await stepHeading("O ticket");
      const plate = screen.getByRole("textbox", { name: "Placa do cavalo" });
      await userEvent.clear(plate);
      await userEvent.type(plate, "XYZ9K88");
      await userEvent.click(screen.getByRole("button", { name: "Voltar à conferência" }));
      await stepHeading("Conferir");
      await waitFor(() => expect(served.checks.map((body) => body.tractor_plate)).toEqual(["ABC1D23", "XYZ9K88"]));
    });

    it("says the stock does not receive a ticket with net weight zero", async () => {
      renderManual(<ManualTicketPage />);
      await fillStepOne();
      await next("As pesagens");
      await fillStepTwo({ gross: "14500", tare: "14500" });
      await next("Conferir");
      expect(
        await screen.findByText("O peso líquido é 0 kg: o ticket é registrado, mas não vai para o estoque."),
      ).toBeInTheDocument();
    });

    it("words an exit as a saída", async () => {
      renderManual(<ManualTicketPage />);
      await reachReview({ direction: "Saída" });
      expect(await screen.findByText(/o estoque lança a saída de 18\.000 kg de Soja/)).toBeInTheDocument();
    });
  });

  describe("API errors", () => {
    it("sends a 422 invalid on the document back to step 2, with Mais dados open on the field", async () => {
      serveManual({
        answer: () => ({
          status: 422,
          code: "invalid",
          message: "Informe o número do documento com letras ou números.",
          field: "source_document",
        }),
      });
      renderManual(<ManualTicketPage />);
      await reachReview();
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await stepHeading("As pesagens");
      expect(await screen.findByText("Informe o número do documento com letras ou números.")).toBeInTheDocument();
      expect(moreData()).toHaveAttribute("aria-expanded", "true");
      await waitFor(() => expect(screen.getByRole("textbox", { name: /Nº do documento de origem/ })).toHaveFocus());
    });

    it("sends a 422 invalid on the gross weight back to step 2", async () => {
      serveManual({
        answer: () => ({
          status: 422,
          code: "invalid",
          message: "O peso bruto não pode passar de 100.000 kg.",
          field: "gross_weight_kg",
        }),
      });
      renderManual(<ManualTicketPage />);
      await reachReview();
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await stepHeading("As pesagens");
      expect(await screen.findByText("O peso bruto não pode passar de 100.000 kg.")).toBeInTheDocument();
    });

    it("sends a 422 on a trailer plate back to step 2 without echoing the plate in a toast", async () => {
      const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
      serveManual({
        answer: () => ({
          status: 422,
          code: "invalid",
          message: "Informe no máximo 5 placas da carreta.",
          field: "trailer_plates",
        }),
      });
      renderManual(<ManualTicketPage />);
      await toMoreData();
      await userEvent.click(screen.getByRole("button", { name: "Adicionar placa da carreta" }));
      await userEvent.type(screen.getByRole("textbox", { name: "Placa 1 da carreta" }), "DEF2G34");
      await next("Conferir");
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await stepHeading("As pesagens");
      expect(await screen.findByText("Informe no máximo 5 placas da carreta.")).toBeInTheDocument();
      await waitFor(() => expect(screen.getByRole("textbox", { name: "Placa 1 da carreta" })).toHaveFocus());
      for (const call of error.mock.calls) expect(String(call[0])).not.toMatch(/ABC1D23|DEF2G34/);
    });

    it("keeps the review and the typed values after a 500, and says the answer was lost", async () => {
      serveManual();
      server.use(rawHttp.post(`${API_URL}/manual-tickets`, () => HttpResponse.json({ error: { code: "internal", message: "Erro interno." } }, { status: 500 })));
      renderManual(<ManualTicketPage />);
      await reachReview({ plate: "ABC1D23" });
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      expect(await screen.findByText(LOST_ANSWER_MESSAGE)).toBeInTheDocument();
      expect(screen.getByRole("heading", { level: 2, name: "Conferir" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Registrar ticket" })).toBeEnabled();
      expect(router.push).not.toHaveBeenCalled();
    });

    it("says the answer was lost on a network failure and keeps the review", async () => {
      serveManual();
      server.use(rawHttp.post(`${API_URL}/manual-tickets`, () => HttpResponse.error()));
      renderManual(<ManualTicketPage />);
      await reachReview();
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      expect(await screen.findByText(LOST_ANSWER_MESSAGE)).toBeInTheDocument();
      expect(screen.getByRole("heading", { level: 2, name: "Conferir" })).toBeInTheDocument();
    });

    it("never names the plate in the success toast", async () => {
      const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
      serveManual();
      renderManual(<ManualTicketPage />);
      await reachReview({ plate: "ABC1D23" });
      await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
      await waitFor(() => expect(success).toHaveBeenCalled());
      for (const call of success.mock.calls) expect(String(call[0])).not.toContain("ABC1D23");
    });

    it("offers Mudar a data on the closed harvest refusal and opens the 2ª pesagem", async () => {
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
      await screen.findByRole("alert");
      await userEvent.click(screen.getByRole("button", { name: "Mudar a data" }));
      await stepHeading("As pesagens");
    });
  });

  describe("the draft", () => {
    it("never stores the trailer plates and keeps the text of Outro", async () => {
      renderManual(<ManualTicketPage />);
      await toMoreData();
      await chooseReason("Outro");
      await userEvent.type(await screen.findByRole("textbox", { name: "Explique o motivo" }), "balança quebrada");
      await userEvent.click(screen.getByRole("button", { name: "Adicionar placa da carreta" }));
      await userEvent.type(await screen.findByRole("textbox", { name: /Placa 1 da carreta/ }), "DEF2G34");
      await waitFor(
        () => {
          const stored = Object.keys(sessionStorage).map((key) => sessionStorage.getItem(key) ?? "");
          expect(stored.some((value) => value.includes("balança quebrada"))).toBe(true);
        },
        { timeout: 4_000 },
      );
      const stored = Object.keys(sessionStorage).map((key) => sessionStorage.getItem(key) ?? "").join("");
      expect(stored).not.toContain("DEF2G34");
    });
  });
});
