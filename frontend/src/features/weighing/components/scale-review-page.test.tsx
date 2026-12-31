import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";
import { notify } from "@/lib/notify";

import type { Ticket } from "../api/tickets";
import { CAME_BACK, CONSUMED_GUIDE, LINKS_NOT_READ, OUT_OF_STOCK } from "../lib/scale-removal";
import { TICKET_ID, aScale, aScaleRemoval, aTicket } from "../test/factories";
import { renderPage, serveScales, serveTickets, type Served } from "../test/helpers";
import { aB3Ticket, aScaleChange } from "../test/scale-b3";
import { ScaleReviewPage } from "./scale-review-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const SECOND_ID = "01960000-0000-7000-8000-000000000e02";

function serveSummary(summary = { removals: 2, changes: 0, reasons_pending: 1, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true }) {
  server.use(http.get("/scale-reviews/summary", ({ response }) => response(200).json({ data: summary })));
}

function linkedTicket(overrides: Partial<Ticket> = {}): Ticket {
  return aTicket({
    product: { ...aTicket().product!, product_name: "Soja", name: "SOJA" },
    scale_removal: aScaleRemoval({
      reasons: ["linked", "daily_cap", "brand_new_code"],
      links: [
        { kind: "nfe", reference: "1234", record_id: "n1", detail: { number: "1234", series: "1", status: "authorized" } },
        {
          kind: "sale",
          reference: null,
          record_id: "s1",
          detail: { contract_id: "c1", fixation_ids: [], title_id: "t1", title_amount_cents: 150000, title_settled_cents: 50000 },
        },
        { kind: "freight", reference: null, record_id: "f1", detail: null },
      ],
    }),
    ...overrides,
  });
}

function serveQueue(rows: (query: URLSearchParams) => Ticket[]): Served {
  serveScales([aScale()]);
  return serveTickets(rows);
}

describe("ScaleReviewPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
  });

  it("lists the deletions in review with the reasons, the chips, the money of the links, and the decisions", async () => {
    serveSummary();
    const served = serveQueue(() => [linkedTicket()]);
    renderPage(<ScaleReviewPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Balança: para revisar" })).toBeInTheDocument();
    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(served.queries.at(-1)?.get("scale_review")).toBe("removal");
    expect(served.queries.at(-1)?.get("per_page")).toBe("20");
    expect(within(item).getByText("Excluído na balança · para revisar")).toBeInTheDocument();
    expect(within(item).getByText("Tem lançamentos ligados:")).toBeInTheDocument();
    expect(within(item).getByText("Limite diário de estornos automáticos atingido.")).toBeInTheDocument();
    expect(within(item).getByText("Motivo: brand_new_code")).toBeInTheDocument();
    expect(within(item).getByRole("link", { name: "NF-e 1234" })).toHaveAttribute("href", "/fiscal/notas/n1");
    expect(within(item).getByRole("link", { name: /^Venda com contrato · R\$\s1\.500,00, baixado R\$\s500,00$/ })).toBeInTheDocument();
    expect(within(item).getByRole("link", { name: /^Venda com título/ })).toBeInTheDocument();
    expect(within(item).getByRole("link", { name: "Frete" })).toHaveAttribute("href", "/financeiro/fretes/f1");
    expect(within(item).getByText(/Excluído na balança em .* por Operador Teste · detectado em/)).toBeInTheDocument();
    expect(within(item).getByText("Motivo pendente")).toBeInTheDocument();
    expect(within(item).getByRole("button", { name: "Aceitar: ticket 48213" })).toBeInTheDocument();
    expect(within(item).getByRole("button", { name: "Manter como está: ticket 48213" })).toBeInTheDocument();
    expect(await screen.findByRole("tab", { name: "Exclusões, 2 para revisar" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("button", { name: "Sem motivo (1)" })).toHaveAttribute("aria-pressed", "false");
  });

  it("says how to get out of grain already consumed for a deletion, and not for a correction", async () => {
    serveSummary();
    serveQueue(() => [aTicket({ scale_removal: aScaleRemoval({ reasons: ["insufficient_stock"] }) })]);
    const deletions = renderPage(<ScaleReviewPage />);
    const deletion = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(deletion).getByText(CONSUMED_GUIDE)).toBeInTheDocument();
    deletions.unmount();

    serveQueue(() => [aB3Ticket({ scale_change: aScaleChange({ reasons: ["insufficient_stock"] }) })]);
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });
    const correction = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(correction).getByText("Grão já consumido")).toBeInTheDocument();
    expect(within(correction).queryByText(CONSUMED_GUIDE)).not.toBeInTheDocument();
  });

  it("shows links without money when the API leaves the values out", async () => {
    serveSummary();
    serveQueue(() => [
      linkedTicket({
        scale_removal: aScaleRemoval({
          links: [{ kind: "sale", reference: null, record_id: "s1", detail: { contract_id: "c1", fixation_ids: [], title_id: null } }],
        }),
      }),
    ]);
    renderPage(<ScaleReviewPage />, { membership: restrictedTo("ticket:read") });

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).getByText("Venda com contrato")).toBeInTheDocument();
    expect(within(item).queryByRole("link", { name: /Venda/ })).not.toBeInTheDocument();
    expect(within(item).queryByText(/R\$/)).not.toBeInTheDocument();
    expect(screen.getByText("Você pode ver estes tickets, mas não pode decidir. Peça a quem corrige tickets.")).toBeInTheDocument();
    expect(within(item).queryByRole("button", { name: /Aceitar|Manter|Informar motivo/ })).not.toBeInTheDocument();
  });

  it("asks for the reason before reverting and then confirms the reversal", async () => {
    serveSummary();
    let removed = false;
    serveQueue(() => (removed ? [] : [linkedTicket()]));
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/scale-removal/revert", async ({ request, response }) => {
        bodies.push(await request.json());
        await delay(200);
        removed = true;
        return response(200).json({
          data: aTicket({ scale_removal: aScaleRemoval({ status: "reverting", reason: "other", reason_note: "Pesagem de teste repetida" }) }),
        });
      }),
    );
    server.use(
      http.get("/scale-reviews/summary", ({ response }) =>
        response(200).json({ data: { removals: removed ? 1 : 2, changes: 0, reasons_pending: 1, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true } }),
      ),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<ScaleReviewPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Aceitar: ticket 48213" }));
    const dialog = await screen.findByRole("dialog", { name: "Aceitar a exclusão e desfazer o lançamento do ticket 48213?" });
    expect(within(dialog).getByText(/A NF-e 1234 continua emitida/)).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Abrir a NF-e" })).toHaveAttribute("href", "/fiscal/notas/n1");
    expect(within(dialog).getByText(/o financeiro não cria nem cancela cobrança/)).toBeInTheDocument();
    expect(within(dialog).getByText("O frete continua; ajuste-o no registro de cada um.")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Aceitar" }));
    expect(await within(dialog).findByText("Informe o motivo da exclusão para continuar.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.click(within(dialog).getByRole("combobox", { name: "Motivo da exclusão" }));
    await userEvent.click(await screen.findByRole("option", { name: "Outro" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Explique o motivo" }), "curto");
    await userEvent.click(within(dialog).getByRole("button", { name: "Aceitar" }));
    expect(await within(dialog).findByText("Descreva o motivo com pelo menos 10 caracteres.")).toBeInTheDocument();

    await userEvent.type(within(dialog).getByRole("textbox", { name: "Explique o motivo" }), " demais aqui");
    await userEvent.click(within(dialog).getByRole("button", { name: "Aceitar" }));

    expect(await within(dialog).findByRole("button", { name: "Desfazendo…" })).toBeDisabled();
    await waitFor(() => expect(bodies).toEqual([{ reason: "other", note: "curto demais aqui" }]));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Estorno pedido. O estoque está estornando o ticket 48213."),
    );
    expect(await screen.findByText("Nenhuma exclusão da balança para revisar.")).toBeInTheDocument();
    expect(
      screen.getByText("Estorno pedido. O estoque está estornando o ticket 48213. Resta 1 exclusão para revisar."),
    ).toBeInTheDocument();
  });

  it("keeps with the reason already set and shows a conflict inside the dialog", async () => {
    serveSummary();
    serveQueue(() => [
      linkedTicket({
        stock_status: "reverted",
        scale_removal: aScaleRemoval({
          reason: "duplicate",
          reason_set_at: "2026-12-03T14:00:00Z",
          reason_set_by: { kind: "user", user_id: "u1", name: "Ana Souza" },
        }),
      }),
    ]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/scale-removal/keep", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(409).json(errorBody("conflict", "Outra pessoa decidiu este ticket."));
      }),
    );
    renderPage(<ScaleReviewPage />);

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).getByText("Motivo da exclusão: Pesagem duplicada")).toBeInTheDocument();
    expect(within(item).getByText(/^por Ana Souza, /)).toBeInTheDocument();
    expect(within(item).getByRole("button", { name: "Aceitar: ticket 48213" })).toBeInTheDocument();

    await userEvent.click(within(item).getByRole("button", { name: "Manter como está: ticket 48213" }));
    const dialog = await screen.findByRole("dialog", { name: "Manter o ticket 48213 no sistema?" });
    expect(within(dialog).getByText(/O lançamento no estoque já foi desfeito: o ticket fica como «Lançamento desfeito»/)).toBeInTheDocument();
    expect(within(dialog).getByText("Motivo da exclusão: Pesagem duplicada")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Manter como está" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Outra pessoa decidiu este ticket.");
    expect(bodies).toEqual([{}]);
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("puts the API's reason refusal under the field", async () => {
    serveSummary();
    serveQueue(() => [linkedTicket()]);
    server.use(
      http.post("/tickets/{id}/scale-removal/keep", ({ response }) =>
        response(422).json(errorBody("scale_removal_reason_required", "Informe o motivo da exclusão antes de confirmar.")),
      ),
    );
    renderPage(<ScaleReviewPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Manter como está: ticket 48213" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Motivo da exclusão" }));
    await userEvent.click(await screen.findByRole("option", { name: "Teste" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Manter como está" }));
    expect(await within(dialog).findByText("Informe o motivo da exclusão para continuar.")).toBeInTheDocument();
  });

  it("keeps and goes to the correction in one flow", async () => {
    serveSummary();
    serveQueue(() => [linkedTicket()]);
    server.use(
      http.post("/tickets/{id}/scale-removal/keep", ({ response }) =>
        response(200).json({ data: aTicket({ scale_removal: aScaleRemoval({ status: "kept", reason: "test" }) }) }),
      ),
    );
    renderPage(<ScaleReviewPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações: ticket 48213" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Corrigir ticket" }));
    const dialog = await screen.findByRole("dialog", { name: "Manter o ticket 48213 no sistema e corrigi-lo?" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Motivo da exclusão" }));
    await userEvent.click(await screen.findByRole("option", { name: "Teste" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Manter e corrigir" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}/corrigir`));
  });

  it("fills the reasons one after the other in the Sem motivo view", async () => {
    serveSummary();
    const served = serveQueue(() => [
      aTicket({ scale_removal: aScaleRemoval({ status: "excluded", outcome: "reversed_by_system", reasons: [] }) }),
      aTicket({ id: SECOND_ID, scale_code: "48214", scale_removal: aScaleRemoval({ status: "excluded", outcome: "not_in_stock", reasons: [] }) }),
    ]);
    const saved: string[] = [];
    server.use(
      http.put("/tickets/{id}/scale-removal/reason", async ({ params, request, response }) => {
        saved.push(`${params.id}:${JSON.stringify(await request.json())}`);
        return response(200).json({ data: aTicket({ id: params.id, scale_removal: aScaleRemoval({ reason: "test" }) }) });
      }),
    );
    renderPage(<ScaleReviewPage />, { searchParams: "?mostrar=sem-motivo" });

    const first = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(served.queries.at(-1)?.get("scale_review")).toBe("reason_pending");
    expect(within(first).getByText("Excluído na balança · estoque estornado")).toBeInTheDocument();
    expect(within(first).queryByRole("button", { name: /Aceitar/ })).not.toBeInTheDocument();
    await userEvent.click(within(first).getByRole("button", { name: "Informar motivo: ticket 48213" }));
    let dialog = await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    expect(within(dialog).getByText(/Ticket 48213 · excluído na balança em .* por Operador Teste\./)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Motivo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Teste" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar e próximo" }));

    dialog = await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    await waitFor(() => expect(within(dialog).getByText(/Ticket 48214/)).toBeInTheDocument());
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Motivo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Pesagem duplicada" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar e próximo" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(saved).toEqual([`${TICKET_ID}:{"reason":"test"}`, `${SECOND_ID}:{"reason":"duplicate"}`]);
    expect(await screen.findByText("Todos os motivos preenchidos.")).toBeInTheDocument();
  });

  it("shows the empty states, the filtered empty state and the Alterações tab", async () => {
    serveSummary({ removals: 0, changes: 0, reasons_pending: 0, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true });
    const served = serveQueue(() => []);
    renderPage(<ScaleReviewPage />);

    expect(await screen.findByText("Nenhuma exclusão da balança para revisar.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("tab", { name: /Alterações/ }));
    expect(await screen.findByText("Nenhuma alteração da balança para revisar.")).toBeInTheDocument();
    await waitFor(() => expect(served.queries.at(-1)?.get("scale_review")).toBe("change"));
    expect(screen.queryByRole("group", { name: "Mostrar" })).not.toBeInTheDocument();

    await userEvent.type(screen.getByRole("textbox", { name: "Buscar tickets para revisar" }), "48");
    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
    await waitFor(() => expect(served.queries.at(-1)?.get("search")).toBe("48"));
  });

  it("says when the links of a deletion were not read yet, also before accepting it", async () => {
    serveSummary();
    serveQueue(() => [aTicket({ scale_removal: aScaleRemoval({ reasons: ["auto_off"], links_checked_at: null }) })]);
    renderPage(<ScaleReviewPage />);

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).getByText(LINKS_NOT_READ)).toBeInTheDocument();
    await userEvent.click(within(item).getByRole("button", { name: "Aceitar: ticket 48213" }));
    expect(within(await screen.findByRole("dialog")).getByText(LINKS_NOT_READ)).toBeInTheDocument();
  });

  it.each([
    ["with its number", "4821", "A nota 4821 continua ligada ao ticket."],
    ["with no number for who can't see notes", null, "A nota continua ligada ao ticket."],
  ])("says before accepting a deletion that the received note stays tied, %s", async (_what, reference, text) => {
    serveSummary();
    serveQueue(() => [aTicket({ scale_removal: aScaleRemoval({ reasons: ["auto_off"] }) })]);
    server.use(
      http.get("/tickets/{id}/links", ({ response }) =>
        response(200).json({ data: [{ kind: "nfe", reference, record_id: "n1", detail: null }] }),
      ),
    );
    renderPage(<ScaleReviewPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Aceitar: ticket 48213" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText(text)).toBeInTheDocument();
    expect(within(dialog).queryByText(/continua emitida/)).not.toBeInTheDocument();
  });

  it("accepts a deletion when what is linked now can't be read", async () => {
    serveSummary();
    serveQueue(() => [
      aTicket({
        scale_removal: aScaleRemoval({
          reasons: ["auto_off"],
          reason: "duplicate",
          reason_set_at: "2026-12-03T14:00:00Z",
          reason_set_by: { kind: "user", user_id: "u1", name: "Ana" },
        }),
      }),
    ]);
    let reads = 0;
    const accepted: string[] = [];
    server.use(
      http.get("/tickets/{id}/links", ({ response }) => {
        reads += 1;
        return response(500).json(errorBody("internal", "Erro interno."));
      }),
      http.post("/tickets/{id}/scale-removal/revert", ({ params, response }) => {
        accepted.push(params.id);
        return response(200).json({ data: aTicket({ scale_removal: aScaleRemoval({ status: "reverting" }) }) });
      }),
    );
    const { queryClient } = renderPage(<ScaleReviewPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Aceitar: ticket 48213" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(reads).toBeGreaterThan(0));
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    await userEvent.click(within(dialog).getByRole("button", { name: "Aceitar" }));
    await waitFor(() => expect(accepted).toEqual([TICKET_ID]));
  });

  it("shows the error with a retry and the forbidden state", async () => {
    serveSummary();
    serveScales([aScale()]);
    server.use(http.get("/tickets", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))));
    const { unmount } = renderPage(<ScaleReviewPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    unmount();

    renderPage(<ScaleReviewPage />, { membership: restrictedTo("scale:read") });
    expect(await screen.findByRole("heading", { level: 1 })).not.toHaveTextContent("Balança: para revisar");
  });

  it("says a reversed ticket is out of the stock, that it came back, and what it is linked to", async () => {
    serveSummary();
    const events = [
      { kind: "returned", at: "2026-12-03T15:00:00Z", actor: { kind: "integration", user_id: null, name: null }, reason: null, before_reason: null },
    ] as const;
    const reversed = (withEvents: boolean) =>
      aTicket({
        stock_status: "reverted",
        scale_removal: aScaleRemoval({
          reasons: ["auto_off"],
          reversed_at: "2026-12-03T14:00:00Z",
          links: [{ kind: "purchase", reference: null, record_id: "p1", detail: null }],
          ...(withEvents ? { events: [...events] } : {}),
        }),
      });
    serveQueue(() => [reversed(false)]);
    server.use(http.get("/tickets/{id}", ({ response }) => response(200).json({ data: reversed(true) })));
    renderPage(<ScaleReviewPage />);

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).getByText(OUT_OF_STOCK)).toBeInTheDocument();
    expect(await within(item).findByText(CAME_BACK)).toBeInTheDocument();
    expect(within(item).getByText("Lançamentos ligados:")).toBeInTheDocument();
    expect(within(item).getByRole("link", { name: "Compra" })).toHaveAttribute("href", "/comercial/compras/p1");
  });
});
