import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { anInvoice, anIssue, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { InvoiceCorrection } from "../lib/invoice-corrections";
import { renderPage } from "../test/helpers";
import { CORRECT_TEXTS } from "./correct-invoice-dialog";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const ID = "01960000-0000-7000-8000-0000000000d9";
const SEND = "Enviar carta de correção";
const TEXT = "A transportadora correta é a Boa Viagem";

function aLetter(overrides: Partial<InvoiceCorrection> = {}): InvoiceCorrection {
  const sequence = overrides.sequence ?? 1;
  return {
    id: `letter-${sequence}-${overrides.status ?? "registered"}`,
    sequence,
    status: "registered",
    text: TEXT,
    sent_by: null,
    sent_by_name: "Ana Souza",
    sent_at: "2026-10-15T13:00:00Z",
    code: "135",
    message: "Evento registrado e vinculado a NF-e",
    protocol: "141260000000088",
    registered_at: "2026-10-15T13:00:02Z",
    in_force: true,
    late: false,
    ...overrides,
  };
}

function serve(
  corrections: InvoiceCorrection[] = [],
  overrides: Parameters<typeof anIssue>[0] = {},
  invoice: Parameters<typeof anInvoice>[0] = {},
) {
  const state = { corrections, reads: 0 };
  server.use(
    http.get("/invoices/{id}", ({ response }) => {
      state.reads += 1;
      return response(200).json({
        data: anInvoice({ id: ID, issue: anIssue(overrides), corrections: state.corrections, ...invoice }),
      });
    }),
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
    ),
  );
  return state;
}

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: SEND }));
  const dialog = await screen.findByRole("dialog", { name: "Carta de correção da nota 12" });
  return { dialog, field: within(dialog).getByRole("textbox", { name: "Texto da correção" }) };
}

const send = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: SEND }));

beforeEach(() => resetNavigation());

describe("correction letter", () => {
  it("sends the first letter of a note and lists it in force", async () => {
    const success = vi.spyOn(notify, "success");
    const state = serve();
    let body: unknown = null;
    server.use(
      http.post("/invoices/{id}/corrections", async ({ request, response }) => {
        body = await request.json();
        state.corrections = [aLetter()];
        return response(201).json({ data: aLetter() });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const { dialog, field } = await openDialog();
    expect(field).toHaveFocus();
    expect(field).toHaveValue("");
    expect(dialog).toHaveTextContent(CORRECT_TEXTS.limits);
    expect(dialog).toHaveTextContent(CORRECT_TEXTS.homologation);
    expect(dialog).not.toHaveTextContent(CORRECT_TEXTS.replaces);
    await userEvent.type(field, "curto{Enter}demais para valer");
    await send(dialog);
    expect(
      await within(dialog).findByText("A correção precisa ter de 15 a 1.000 caracteres, em uma só linha."),
    ).toBeInTheDocument();
    expect(body).toBeNull();

    await userEvent.clear(field);
    await userEvent.type(field, ` ${TEXT} `);
    await send(dialog);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Carta de correção registrada."));
    expect(body).toEqual({ text: TEXT, expected_sequence: 1 });
    const letters = await screen.findByRole("list", { name: "Cartas de correção" });
    expect(letters).toHaveTextContent("Carta 1");
    expect(letters).toHaveTextContent("em vigor");
    expect(screen.getByText("Com carta de correção")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("starts from the letter in force and takes the number a refused one left", async () => {
    serve(
      [
        aLetter({ sequence: 3, status: "rejected", code: "501", protocol: null, in_force: false }),
        aLetter({ sequence: 2 }),
      ],
      { environment: "production" },
    );
    let body: unknown = null;
    server.use(
      http.post("/invoices/{id}/corrections", async ({ request, response }) => {
        body = await request.json();
        return response(201).json({ data: aLetter({ sequence: 3 }) });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const { dialog, field } = await openDialog();
    expect(field).toHaveValue(TEXT);
    expect(dialog).toHaveTextContent(CORRECT_TEXTS.replaces);
    expect(dialog).toHaveTextContent(CORRECT_TEXTS.production);
    await userEvent.type(field, " Ltda");
    await send(dialog);

    await waitFor(() => expect(body).toEqual({ text: `${TEXT} Ltda`, expected_sequence: 3 }));
  });

  it("leaves a number that another event holds at SEFAZ", async () => {
    serve([aLetter({ sequence: 1, status: "rejected", code: "573", protocol: null, in_force: false })]);
    let body: unknown = null;
    server.use(
      http.post("/invoices/{id}/corrections", async ({ request, response }) => {
        body = await request.json();
        return response(201).json({ data: aLetter({ sequence: 2 }) });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const { dialog, field } = await openDialog();
    await userEvent.type(field, TEXT);
    await send(dialog);

    await waitFor(() => expect(body).toEqual({ text: TEXT, expected_sequence: 2 }));
  });

  it("shows a pasted text with plain quotes and dashes, and names a character SEFAZ does not accept", async () => {
    serve();
    renderPage(<InvoicePage id={ID} />);

    const { dialog, field } = await openDialog();
    await userEvent.click(field);
    await userEvent.paste("Transportadora “Boa Viagem” – placa ABC1D23 €");
    expect(field).toHaveValue('Transportadora "Boa Viagem" - placa ABC1D23 €');
    await send(dialog);

    expect(
      await within(dialog).findByText("A correção tem um caractere que a SEFAZ não aceita: €. Troque ou apague."),
    ).toBeInTheDocument();
  });

  it("keeps the caret where the user is typing when a quote becomes plain", async () => {
    serve([aLetter()]);
    renderPage(<InvoicePage id={ID} />);

    const { field } = await openDialog();
    const area = field as HTMLTextAreaElement;
    await userEvent.click(area);
    area.setSelectionRange(2, 2);
    await userEvent.paste("…");
    await userEvent.keyboard("x");

    expect(area).toHaveValue(`${TEXT.slice(0, 2)}...x${TEXT.slice(2)}`);
  });

  it("shows the letter that came in force meanwhile and keeps the typed text", async () => {
    const state = serve();
    server.use(
      http.post("/invoices/{id}/corrections", ({ response }) => {
        state.corrections = [aLetter({ text: "Placa correta ABC1D23" })];
        return response(409).json(
          errorBody("correction_preview_changed", "A nota mudou depois da prévia. Gere uma nova prévia."),
        );
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const { dialog, field } = await openDialog();
    await userEvent.type(field, TEXT);
    await send(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(CORRECT_TEXTS.changed);
    expect(await within(dialog).findByText("Carta em vigor agora: Placa correta ABC1D23")).toBeInTheDocument();
    expect(field).toHaveValue(TEXT);
  });

  it.each([
    [422, "correction_rejected", "Prazo superior ao permitido", "A SEFAZ recusou a carta de correção: Prazo superior ao permitido"],
    [409, "correction_pending", "A carta anterior ainda não teve resposta.", "A carta anterior ainda não teve resposta."],
    [502, "gateway_error", "Falha", CORRECT_TEXTS.gateway],
  ] as const)("keeps the dialog open on %i %s and reads the note again", async (status, code, message, shown) => {
    const state = serve();
    server.use(
      http.post("/invoices/{id}/corrections", ({ response }) => response(status).json(errorBody(code, message))),
    );
    renderPage(<InvoicePage id={ID} />);

    const { dialog, field } = await openDialog();
    await userEvent.type(field, TEXT);
    const reads = state.reads;
    await send(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(shown);
    await waitFor(() => expect(state.reads).toBeGreaterThan(reads));
  });

  it("lists every letter with its state and only offers the XML of the registered ones", async () => {
    serve([
      aLetter({ sequence: 4, status: "sending", code: null, message: null, protocol: null, in_force: false }),
      aLetter({ sequence: 3 }),
      aLetter({ sequence: 2, status: "rejected", code: "501", message: "Prazo vencido", protocol: null, in_force: false }),
      aLetter({ in_force: false }),
    ]);
    renderPage(<InvoicePage id={ID} />);

    const items = within(await screen.findByRole("list", { name: "Cartas de correção" })).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("Enviando à SEFAZ");
    expect(items[0]).toHaveTextContent(CORRECT_TEXTS.gateway);
    expect(items[1]).toHaveTextContent("Registrada");
    expect(items[1]).toHaveTextContent("em vigor");
    expect(items[1]).toHaveTextContent("Enviada em 15/10/2026 10:00 por Ana Souza. Protocolo 141260000000088.");
    expect(items[2]).toHaveTextContent("Recusada pela SEFAZ");
    expect(items[2]).toHaveTextContent("501 · Prazo vencido");
    expect(items[3]).toHaveTextContent("substituída");
    expect(screen.getAllByRole("button", { name: /^Baixar XML da carta/ }).map((button) => button.textContent)).toEqual([
      "Baixar XML da carta 3",
      "Baixar XML da carta 1",
    ]);
  });

  it.each([
    [31, true],
    [30, false],
  ])("on a note of %i days, warns that SEFAZ may refuse the letter: %s", async (days, warned) => {
    serve([], {}, { issued_on: addDays(todayInBrasilia(), -days) });
    renderPage(<InvoicePage id={ID} />);

    const { dialog } = await openDialog();

    expect(within(dialog).queryByText(CORRECT_TEXTS.old) !== null).toBe(warned);
    expect(within(dialog).getByRole("button", { name: SEND })).toBeEnabled();
  });

  it("asks to check the portal when a letter waits for more than an hour", async () => {
    serve([aLetter({ status: "sending", code: null, message: null, protocol: null, in_force: false, late: true })]);
    renderPage(<InvoicePage id={ID} />);

    const letters = await screen.findByRole("list", { name: "Cartas de correção" });
    expect(letters).toHaveTextContent(CORRECT_TEXTS.late);
    expect(letters).not.toHaveTextContent(CORRECT_TEXTS.gateway);
  });

  it("offers no letter without invoice:update nor on a note that is not authorized", async () => {
    serve();
    const { unmount } = renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read") });
    expect(await screen.findByRole("region", { name: "Situação: Autorizada" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: SEND })).toBeNull();
    unmount();

    serve([], { status: "denied" });
    renderPage(<InvoicePage id={ID} />);
    expect(await screen.findByRole("region", { name: "Situação: Denegada" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: SEND })).toBeNull();
  });
});
