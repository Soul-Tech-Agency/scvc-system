import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany, anInvoice, anIssue, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { NumberVoiding, VoidingPreview } from "../api/number-voidings";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";
import { NumberVoidingsPage, VOIDINGS_TEXTS } from "./number-voidings-page";
import { VOID_TEXTS } from "./void-numbers-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NOTE_ID = "01960000-0000-7000-8000-0000000000d9";
const SALE_ID = "01960000-0000-7000-8000-0000000000e1";
const REASON = "Número pulado por falha na emissão";

function aVoiding(overrides: Partial<NumberVoiding> = {}): NumberVoiding {
  return {
    id: "01960000-0000-7000-8000-0000000000f1",
    environment: "production",
    series: 1,
    first_number: 14,
    last_number: 15,
    count: 2,
    reason: REASON,
    status: "registered",
    late: false,
    sent_by: null,
    sent_by_name: "Ana Souza",
    sent_at: "2026-10-15T13:00:00Z",
    protocol: "141260000000077",
    registered_at: "2026-10-15T13:00:02Z",
    code: "102",
    message: "Inutilização de número homologado",
    ...overrides,
  };
}

function aPreview(overrides: Partial<VoidingPreview> = {}): VoidingPreview {
  return {
    environment: "production",
    series: 1,
    first_number: 14,
    last_number: 15,
    count: 2,
    next_number: 20,
    reason: REASON,
    rejected_notes: [{ id: NOTE_ID, number: "14", sale_id: SALE_ID, recipient_name: "João da Silva" }],
    preview_sha256: "abc",
    ...overrides,
  };
}

function serve(rows: NumberVoiding[] = []) {
  const state = { rows, previews: [] as unknown[], sent: [] as unknown[] };
  server.use(
    http.get("/number-voidings", ({ response }) =>
      response(200).json({ data: state.rows, meta: { page: 1, per_page: 20, total: state.rows.length } }),
    ),
    http.post("/number-voidings/preview", async ({ request, response }) => {
      const asked = await request.json();
      state.previews.push(asked);
      const { first_number, last_number } = asked;
      return response(200).json({ data: aPreview({ first_number, last_number, count: last_number - first_number + 1 }) });
    }),
    http.post("/number-voidings", async ({ request, response }) => {
      state.sent.push(await request.json());
      state.rows = [aVoiding()];
      return response(201).json({ data: aVoiding() });
    }),
  );
  return state;
}

function refuseSending(status: 409 | 422 | 502 | 503, code: string, message: string) {
  server.use(
    http.post("/number-voidings", ({ response }) =>
      response.untyped(
        new Response(JSON.stringify(errorBody(code, message)), {
          status,
          headers: { "Content-Type": "application/json" },
        }),
      ),
    ),
  );
}

const button = (dialog: HTMLElement, name: string) => within(dialog).getByRole("button", { name });

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: VOID_TEXTS.title }));
  return screen.findByRole("dialog", { name: VOID_TEXTS.title });
}

async function reachConfirmation() {
  const dialog = await openDialog();
  await userEvent.type(within(dialog).getByRole("textbox", { name: VOID_TEXTS.first }), "14");
  await userEvent.type(within(dialog).getByRole("textbox", { name: VOID_TEXTS.last }), "15");
  await userEvent.type(within(dialog).getByRole("textbox", { name: VOID_TEXTS.reason }), REASON);
  await userEvent.click(button(dialog, VOID_TEXTS.check));
  return screen.findByRole("dialog", { name: VOID_TEXTS.confirmTitle });
}

beforeEach(() => resetNavigation());

describe("NumberVoidingsPage", () => {
  it("lists each request with its numbers, reason, author and SEFAZ's answer", async () => {
    serve([
      aVoiding(),
      aVoiding({ id: "s", first_number: 8, last_number: 8, count: 1, status: "sending", protocol: null, environment: "homologation" }),
      aVoiding({ id: "l", first_number: 9, last_number: 9, count: 1, status: "sending", protocol: null, late: true }),
      aVoiding({ id: "r", first_number: 3, last_number: 3, count: 1, status: "rejected", protocol: null, code: "241", message: "Um número da faixa já foi utilizado" }),
    ]);
    renderPage(<NumberVoidingsPage />);

    const table = await screen.findByRole("table", { name: VOIDINGS_TEXTS.caption });
    const [registered, sending, late, rejected] = within(table).getAllByRole("row").slice(1) as [
      HTMLElement,
      HTMLElement,
      HTMLElement,
      HTMLElement,
    ];
    expect(registered).toHaveTextContent("14 a 15Série 1");
    expect(registered).toHaveTextContent("RegistradaProtocolo 141260000000077");
    expect(registered).toHaveTextContent(REASON);
    expect(registered).toHaveTextContent("15/10/2026 10:00 por Ana Souza");
    expect(registered).not.toHaveTextContent("Homologação");
    expect(within(registered).getByRole("button", { name: "Baixar XML dos números 14 a 15, série 1" })).toBeVisible();
    expect(sending).toHaveTextContent(`Enviando à SEFAZ${VOID_TEXTS.gateway}`);
    expect(sending).toHaveTextContent("Homologação");
    expect(late).toHaveTextContent(VOID_TEXTS.late);
    expect(rejected).toHaveTextContent("Recusada pela SEFAZ241 · Um número da faixa já foi utilizado");
    expect(within(table).getAllByRole("button")).toHaveLength(1);
  });

  it("names the only number of a request in the singular", async () => {
    serve([aVoiding({ first_number: 10, last_number: 10, count: 1 })]);
    renderPage(<NumberVoidingsPage />);

    expect(await screen.findByRole("button", { name: "Baixar XML do número 10, série 1" })).toBeVisible();
  });

  it("only shows the list to who can read it and the button to who can change notes", async () => {
    serve();
    const { unmount } = renderPage(<NumberVoidingsPage />, { membership: restrictedTo("invoice:read") });
    expect(await screen.findByText(VOIDINGS_TEXTS.emptyTitle)).toBeInTheDocument();
    expect(screen.getByText(VOIDINGS_TEXTS.emptyText)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: VOID_TEXTS.title })).not.toBeInTheDocument();
    unmount();

    renderPage(<NumberVoidingsPage />, { membership: restrictedTo("invoice:update") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("says why a company with a CPF can't void in place of the button, to who could", async () => {
    serve();
    const company = aCompany({ document: "52998224725" });
    const { unmount } = renderPage(<NumberVoidingsPage />, { company });
    expect(await screen.findByText(VOID_TEXTS.needsCnpj)).toBeVisible();
    expect(screen.queryByRole("button", { name: VOID_TEXTS.title })).not.toBeInTheDocument();
    unmount();

    renderPage(<NumberVoidingsPage />, { company, membership: restrictedTo("invoice:read") });
    expect(await screen.findByText(VOIDINGS_TEXTS.emptyTitle)).toBeInTheDocument();
    expect(screen.queryByText(VOID_TEXTS.needsCnpj)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: VOID_TEXTS.title })).not.toBeInTheDocument();
  });

  it("doesn't invite a company with a CPF to void", async () => {
    serve();
    renderPage(<NumberVoidingsPage />, { company: aCompany({ document: "52998224725" }) });

    expect(await screen.findByText(VOIDINGS_TEXTS.emptyTitle)).toBeInTheDocument();
    expect(screen.queryByText(VOIDINGS_TEXTS.emptyText)).not.toBeInTheDocument();
  });

  it("shows what will be voided before sending and sends exactly that", async () => {
    const success = vi.spyOn(notify, "success");
    const state = serve();
    renderPage(<NumberVoidingsPage />);

    const dialog = await reachConfirmation();

    expect(state.previews).toEqual([{ first_number: 14, last_number: 15, reason: REASON }]);
    expect(state.sent).toEqual([]);
    expect(within(dialog).getByText(VOID_TEXTS.warning)).toHaveFocus();
    expect(dialog).toHaveTextContent(VOID_TEXTS.production);
    expect(dialog).toHaveTextContent("Números14 a 15");
    expect(dialog).toHaveTextContent("Quantidade2");
    const notes = within(dialog).getByRole("list", { name: VOID_TEXTS.notes });
    expect(notes).toHaveTextContent("Nota 14João da Silva");
    expect(within(notes).getByRole("link", { name: "Ver a venda" })).toHaveAttribute("href", `/comercial/vendas/${SALE_ID}`);

    await userEvent.click(button(dialog, VOID_TEXTS.confirm));

    await waitFor(() => expect(success).toHaveBeenCalledWith(VOID_TEXTS.success));
    expect(state.sent).toEqual([{ first_number: 14, last_number: 15, reason: REASON, preview_sha256: "abc" }]);
    expect(await screen.findByText("Protocolo 141260000000077")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("shows that voiding in production is closed and sends nothing", async () => {
    const state = serve();
    const closed = "A inutilização de números em produção ainda não está liberada neste sistema. Use o ambiente de homologação.";
    server.use(
      http.post("/number-voidings/preview", ({ response }) =>
        response(422).json(errorBody("production_voiding_closed", closed)),
      ),
    );
    renderPage(<NumberVoidingsPage />);

    const dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox", { name: VOID_TEXTS.first }), "14");
    await userEvent.type(within(dialog).getByRole("textbox", { name: VOID_TEXTS.last }), "15");
    await userEvent.type(within(dialog).getByRole("textbox", { name: VOID_TEXTS.reason }), REASON);
    await userEvent.click(button(dialog, VOID_TEXTS.check));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(closed);
    expect(state.sent).toEqual([]);
  });

  it("keeps what was typed when going back and writes the quotes SEFAZ accepts", async () => {
    serve();
    renderPage(<NumberVoidingsPage />);

    const dialog = await reachConfirmation();
    await userEvent.click(button(dialog, VOID_TEXTS.back));

    const reason = within(dialog).getByRole("textbox", { name: VOID_TEXTS.reason });
    expect(reason).toHaveValue(REASON);
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: VOID_TEXTS.first })).toHaveFocus());
    await userEvent.type(reason, " “A” –");
    expect(reason).toHaveValue(`${REASON} "A" -`);
  });

  it("shows why the numbers can't be voided without leaving the form", async () => {
    const message = "Só é possível inutilizar números que o sistema já passou. O próximo número da série é 12.";
    serve();
    server.use(
      http.post("/number-voidings/preview", ({ response }) =>
        response(422).json(errorBody("numbers_not_skipped", message)),
      ),
    );
    renderPage(<NumberVoidingsPage />);
    const dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox", { name: VOID_TEXTS.first }), "14");
    await userEvent.type(within(dialog).getByRole("textbox", { name: VOID_TEXTS.last }), "15");
    await userEvent.type(within(dialog).getByRole("textbox", { name: VOID_TEXTS.reason }), REASON);
    await userEvent.click(button(dialog, VOID_TEXTS.check));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("textbox", { name: VOID_TEXTS.reason })).toHaveValue(REASON);
  });

  it.each([
    [422, "voiding_needs_cnpj", VOID_TEXTS.needsCnpj, VOID_TEXTS.needsCnpj],
    [422, "voiding_rejected", "Um número da faixa já foi utilizado", "A SEFAZ recusou a inutilização: Um número da faixa já foi utilizado"],
    [409, "voiding_preview_changed", "Os números mudaram depois da prévia. Gere uma nova prévia.", "Os números mudaram depois da prévia. Gere uma nova prévia."],
  ] as const)("goes back to the form after a %i %s", async (status, code, message, shown) => {
    serve();
    refuseSending(status, code, message);
    renderPage(<NumberVoidingsPage />);

    await userEvent.click(button(await reachConfirmation(), VOID_TEXTS.confirm));

    const dialog = await screen.findByRole("dialog", { name: VOID_TEXTS.title });
    expect(within(dialog).getByRole("alert")).toHaveTextContent(shown);
    expect(button(dialog, VOID_TEXTS.check)).toBeEnabled();
  });

  it.each([
    [502, "gateway_error", VOID_TEXTS.gateway],
    [503, "timeout", VOID_TEXTS.unknown],
  ] as const)("doesn't offer to send again after a %i %s", async (status, code, shown) => {
    serve();
    refuseSending(status, code, "Sem resposta.");
    renderPage(<NumberVoidingsPage />);

    const dialog = await reachConfirmation();
    await userEvent.click(button(dialog, VOID_TEXTS.confirm));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(shown);
    expect(within(dialog).queryByRole("button", { name: VOID_TEXTS.confirm })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getAllByRole("button", { name: VOID_TEXTS.close })[0]!);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("voiding the number of a rejected note", () => {
  function serveNote(status: "rejected" | "authorized" = "rejected") {
    const note = { status: status as string };
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(200).json({
          data: anInvoice({ id: NOTE_ID, number: "14", issue: anIssue({ status: note.status, environment: "production" }) }),
        }),
      ),
      http.get("/invoices", ({ response }) =>
        response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
      ),
      http.get("/sales/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    return note;
  }

  async function check() {
    await userEvent.click(await screen.findByRole("button", { name: VOID_TEXTS.titleOfNote }));
    const dialog = await screen.findByRole("dialog", { name: `${VOID_TEXTS.titleOfNote}: 14` });
    const reason = within(dialog).getByRole("textbox", { name: VOID_TEXTS.reason });
    expect(reason).toHaveFocus();
    expect(within(dialog).queryByRole("textbox", { name: VOID_TEXTS.first })).not.toBeInTheDocument();
    await userEvent.type(reason, REASON);
    await userEvent.click(button(dialog, VOID_TEXTS.check));
    return dialog;
  }

  it("asks only the reason and shows the note as voided", async () => {
    const state = serve();
    const note = serveNote();
    renderPage(<InvoicePage id={NOTE_ID} />);

    await check();
    const confirmation = await screen.findByRole("dialog", { name: VOID_TEXTS.confirmTitle });
    expect(confirmation).toHaveTextContent(VOID_TEXTS.warningOfOne);
    expect(confirmation).toHaveTextContent("Número14Quantidade1");
    note.status = "voided";
    await userEvent.click(button(confirmation, VOID_TEXTS.confirm));

    const heading = await screen.findByRole("heading", { name: "Situação: Inutilizada" });
    expect(state.previews).toEqual([{ first_number: 14, last_number: 14, reason: REASON }]);
    expect(screen.queryByRole("button", { name: VOID_TEXTS.titleOfNote })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reenviar nota" })).not.toBeInTheDocument();
    await waitFor(() => expect(heading).toHaveFocus());
  });

  it("doesn't go on when the note is of another series or environment", async () => {
    serve();
    server.use(
      http.post("/number-voidings/preview", ({ response }) =>
        response(200).json({ data: aPreview({ rejected_notes: [] }) }),
      ),
    );
    serveNote();
    renderPage(<InvoicePage id={NOTE_ID} />);

    const dialog = await check();

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(VOID_TEXTS.otherNumbering);
    expect(button(dialog, VOID_TEXTS.check)).toBeEnabled();
  });

  it("says why a company with a CPF can't void in place of the button, to who could", async () => {
    serve();
    serveNote();
    const company = aCompany({ document: "52998224725" });
    const { unmount } = renderPage(<InvoicePage id={NOTE_ID} />, { company });
    expect(await screen.findByText(VOID_TEXTS.needsCnpj)).toBeVisible();
    expect(screen.queryByRole("button", { name: VOID_TEXTS.titleOfNote })).not.toBeInTheDocument();
    unmount();

    renderPage(<InvoicePage id={NOTE_ID} />, { company, membership: restrictedTo("invoice:read", "invoice:create") });
    await screen.findByRole("heading", { name: "Situação: Rejeitada" });
    expect(screen.queryByText(VOID_TEXTS.needsCnpj)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: VOID_TEXTS.titleOfNote })).not.toBeInTheDocument();
  });

  it("is only offered on a rejected note, to who can change notes", async () => {
    serve();
    serveNote("authorized");
    const { unmount } = renderPage(<InvoicePage id={NOTE_ID} />);
    await screen.findByRole("heading", { name: "Situação: Autorizada" });
    expect(screen.queryByRole("button", { name: VOID_TEXTS.titleOfNote })).not.toBeInTheDocument();
    unmount();

    serveNote();
    renderPage(<InvoicePage id={NOTE_ID} />, { membership: restrictedTo("invoice:read", "invoice:create") });
    await screen.findByRole("heading", { name: "Situação: Rejeitada" });
    expect(screen.queryByRole("button", { name: VOID_TEXTS.titleOfNote })).not.toBeInTheDocument();
  });
});
