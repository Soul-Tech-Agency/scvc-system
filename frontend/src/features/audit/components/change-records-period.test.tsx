import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { aChangeRecord, lastQuery, renderPage, serveChangeRecords, serveMe } from "../test/helpers";
import { ChangeRecordsPage } from "./change-records-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const record = aChangeRecord();
const TABLE = "Registros de alterações";

function setNow(iso: string) {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(iso));
}

describe("ChangeRecordsPage period and paging", () => {
  beforeEach(() => {
    resetNavigation();
    setNow("2026-10-15T15:00:00Z");
    serveMe();
  });

  afterEach(() => vi.useRealTimers());

  it("still asks for the 15th at 23:30 in Brasília, when it is already the 16th in UTC", async () => {
    setNow("2026-10-16T02:30:00Z");
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />, { searchParams: "?periodo=hoje" });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("from")).toBe("2026-10-15T00:00:00.000-03:00");
    expect(lastQuery(served).get("to")).toBe("2026-10-15T23:59:59.999-03:00");
  });

  it("asks for the 15th just after midnight in Brasília", async () => {
    setNow("2026-10-15T03:00:30Z");
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />, { searchParams: "?periodo=hoje" });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("from")).toBe("2026-10-15T00:00:00.000-03:00");
  });

  it("always sends an offset on both ends of every preset", async () => {
    const served = serveChangeRecords(() => [record]);
    for (const preset of ["hoje", "ontem", "7d", "30d", "mes"]) {
      const { unmount } = renderPage(<ChangeRecordsPage />, { searchParams: `?periodo=${preset}` });
      await screen.findByRole("table", { name: TABLE });
      const query = lastQuery(served);
      expect(query.get("from")).toMatch(/^\d{4}-\d{2}-\d{2}T00:00:00\.000[+-]\d{2}:\d{2}$/);
      expect(query.get("to")).toMatch(/^\d{4}-\d{2}-\d{2}T23:59:59\.999[+-]\d{2}:\d{2}$/);
      unmount();
    }
  });

  it("covers the whole current month", async () => {
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />, { searchParams: "?periodo=mes" });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("from")).toBe("2026-10-01T00:00:00.000-03:00");
    expect(lastQuery(served).get("to")).toBe("2026-10-31T23:59:59.999-03:00");
  });

  it("sends a custom period from the URL with the offset of those days", async () => {
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />, {
      searchParams: "?periodo=personalizado&de=2018-12-01&ate=2018-12-31",
    });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("from")).toBe("2018-12-01T00:00:00.000-02:00");
    expect(lastQuery(served).get("to")).toBe("2018-12-31T23:59:59.999-02:00");
    expect(screen.getByRole("button", { name: "Período: 01/12/2018 a 31/12/2018" })).toBeInTheDocument();
  });

  it("falls back to the last 7 days when the custom period in the URL ends before it starts", async () => {
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />, {
      searchParams: "?periodo=personalizado&de=2026-10-10&ate=2026-10-01",
    });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("from")).toBe("2026-10-09T00:00:00.000-03:00");
    expect(lastQuery(served).get("to")).toBe("2026-10-15T23:59:59.999-03:00");
    expect(screen.getByRole("button", { name: "Período: Últimos 7 dias" })).toBeInTheDocument();
  });

  it("falls back to the last 7 days for a custom period with an impossible date", async () => {
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />, {
      searchParams: "?periodo=personalizado&de=2026-02-30&ate=2026-03-01",
    });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("from")).toBe("2026-10-09T00:00:00.000-03:00");
  });

  it("ignores a period name it does not know", async () => {
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />, { searchParams: "?periodo=amanha" });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("from")).toBe("2026-10-09T00:00:00.000-03:00");
    expect(screen.getByRole("button", { name: "Período: Últimos 7 dias" })).toBeInTheDocument();
  });

  it("does not offer Todo o período unless the page was opened from a record", async () => {
    serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(screen.getByRole("button", { name: "Período: Últimos 7 dias" }));
    const group = await screen.findByRole("radiogroup");
    expect(within(group).getAllByRole("radio").map((radio) => radio.textContent)).toEqual([
      "Hoje",
      "Ontem",
      "Últimos 7 dias",
      "Últimos 30 dias",
      "Este mês",
      "Mês passado",
      "Personalizado",
    ]);
  });

  it("applies a period chosen after opening a record's history, keeping the record", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />, { searchParams: "?entidade=partner&registro=p1", onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).has("from")).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: "Período: Todo o período" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Hoje" }));

    await waitFor(() => expect(lastQuery(served).get("from")).toBe("2026-10-15T00:00:00.000-03:00"));
    expect(lastQuery(served).get("entity_id")).toBe("p1");
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toContain("periodo=hoje");
  });

  it("applies a custom period chosen in the popover, back to page 1", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveChangeRecords(() => [record], 500);
    renderPage(<ChangeRecordsPage />, { searchParams: "?pagina=3", onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("page")).toBe("3");
    await userEvent.click(screen.getByRole("button", { name: "Período: Últimos 7 dias" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Personalizado" }));
    await userEvent.type(screen.getByRole("textbox", { name: "De" }), "01102026");
    await userEvent.type(screen.getByRole("textbox", { name: "Até" }), "05102026{Enter}");

    await waitFor(() => expect(lastQuery(served).get("from")).toBe("2026-10-01T00:00:00.000-03:00"));
    expect(lastQuery(served).get("to")).toBe("2026-10-05T23:59:59.999-03:00");
    expect(lastQuery(served).get("page")).toBe("1");
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(
      "?periodo=personalizado&de=2026-10-01&ate=2026-10-05",
    );
  });

  it("does not ask the API when the popover end is before the start", async () => {
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    const calls = served.queries.length;
    await userEvent.click(screen.getByRole("button", { name: "Período: Últimos 7 dias" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Personalizado" }));
    await userEvent.type(screen.getByRole("textbox", { name: "De" }), "14102026");
    await userEvent.type(screen.getByRole("textbox", { name: "Até" }), "01102026{Enter}");

    expect(screen.getByRole("textbox", { name: "Até" })).toHaveAccessibleDescription(
      "A data final não pode ser antes da inicial.",
    );
    expect(served.queries).toHaveLength(calls);
  });

  it("goes back to page 1 when the period changes", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveChangeRecords(() => [record], 500);
    renderPage(<ChangeRecordsPage />, { searchParams: "?pagina=4&por_pagina=50", onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("page")).toBe("4");
    expect(lastQuery(served).get("per_page")).toBe("50");
    await userEvent.click(screen.getByRole("button", { name: "Período: Últimos 7 dias" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Últimos 30 dias" }));

    await waitFor(() => expect(lastQuery(served).get("page")).toBe("1"));
    expect(lastQuery(served).get("per_page")).toBe("50");
    expect(lastQuery(served).get("from")).toBe("2026-09-16T00:00:00.000-03:00");
  });

  it("reads the page and the page size from the URL and follows the pager", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveChangeRecords(() => [record], 1248);
    renderPage(<ChangeRecordsPage />, { searchParams: "?pagina=3&por_pagina=50", onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("page")).toBe("3");
    expect(lastQuery(served).get("per_page")).toBe("50");
    expect(screen.getByText("101–150 de 1.248")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Ir para a próxima página" }));
    await waitFor(() => expect(lastQuery(served).get("page")).toBe("4"));
    expect(screen.getByText("151–200 de 1.248")).toBeInTheDocument();
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toContain("pagina=4");
  });

  it("goes back to page 1 when the filters are cleared from a later page", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveChangeRecords(() => [record], 500);
    renderPage(<ChangeRecordsPage />, { searchParams: "?pagina=3&entidade=partner", onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""));
    await waitFor(() => expect(lastQuery(served).get("page")).toBe("1"));
    expect(lastQuery(served).has("entity")).toBe(false);
  });

  it("clears the record filters and the period when opened from a request", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />, {
      searchParams: "?requisicao=rq1&registro=p1&entidade=partner&quem=u-ana&acao=party.partner.update",
      onUrlUpdate,
    });

    await screen.findByRole("table", { name: TABLE });
    expect(screen.getByText("Só este registro")).toBeInTheDocument();
    expect(screen.getByText("Só esta requisição")).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""));
    await waitFor(() => expect(lastQuery(served).has("request_id")).toBe(false));
    expect(lastQuery(served).has("entity_id")).toBe(false);
    expect(lastQuery(served).has("actor_id")).toBe(false);
    expect(lastQuery(served).get("from")).toBe("2026-10-09T00:00:00.000-03:00");
    expect(screen.queryByText("Só este registro")).toBeNull();
  });

  it("offers a kind of record and an action seen in the data that the registry lacks, as they came", async () => {
    const odd = aChangeRecord({
      id: "cr9",
      action: "weighing.partner_purged",
      entity: "ticket_group",
      before: null,
      after: { tickets: 3 },
    });
    serveChangeRecords(() => [record, odd]);
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    expect(screen.getByRole("link", { name: "weighing.partner_purged" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Registro: Todos" }));
    const kinds = (await screen.findAllByRole("option")).map((option) => option.textContent);
    expect(kinds.at(-1)).toBe("ticket_group");
    expect(kinds).toContain("Parceiro");
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("combobox", { name: "Ação: Todas" }));
    const actions = (await screen.findAllByRole("option")).map((option) => option.textContent);
    expect(actions.at(-1)).toBe("weighing.partner_purged");
  });

  it("lets a code it has not seen be searched by what is typed", async () => {
    serveChangeRecords(() => [record]);
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(screen.getByRole("combobox", { name: "Registro: Todos" }));
    await userEvent.type(await screen.findByRole("combobox", { name: "Buscar registro" }), "conta");

    await waitFor(() => {
      const labels = screen.getAllByRole("option").map((option) => option.textContent);
      expect(labels).toEqual(["Conta para pagamento do parceiro", "Conta bancária ou caixa", "Conta a pagar ou a receber", "Conta de acesso"]);
    });
  });

  it("shows the header and the filter bar while the first load is running", async () => {
    server.use(
      http.get("/change-records", async ({ response }) => {
        await new Promise((resolve) => setTimeout(resolve, 400));
        return response(200).json({ data: [record], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<ChangeRecordsPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Registro de alterações" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Período: Últimos 7 dias" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Registro: Todos" })).toBeInTheDocument();
    expect(screen.getAllByTestId("loading-row")).toHaveLength(8);
    expect(await screen.findByRole("table", { name: TABLE })).toBeInTheDocument();
    expect(screen.queryAllByTestId("loading-row")).toHaveLength(0);
  });

  it("keeps the old rows and marks the table busy while a filter reloads", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    let calls = 0;
    server.use(
      http.get("/change-records", async ({ response }) => {
        calls += 1;
        if (calls > 1) await gate;
        return response(200).json({ data: [record], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(screen.getByRole("button", { name: "Período: Últimos 7 dias" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Hoje" }));

    await waitFor(() => expect(screen.getByRole("table", { name: TABLE })).toHaveAttribute("aria-busy", "true"));
    expect(screen.getByRole("link", { name: "Alteração de parceiro" })).toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.getByRole("table", { name: TABLE })).not.toHaveAttribute("aria-busy"));
  });

  it("announces the new count politely after a filter changes, and not on the first load", async () => {
    serveChangeRecords((query) => (query.get("from")?.startsWith("2026-10-15") ? [record] : []), 21);
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("heading", { name: "Nenhuma alteração neste período" });
    const live = () => document.querySelector("[aria-live='polite']");
    expect(live()?.textContent).toBe("");
    await userEvent.click(screen.getByRole("button", { name: "Período: Últimos 7 dias" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Hoje" }));

    await waitFor(() => expect(live()?.textContent).toBe("21 registros encontrados"));
  });

  it("keeps what the user chose when the API fails with a server error, and recovers on retry", async () => {
    let calls = 0;
    server.use(
      http.get("/change-records", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [record], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<ChangeRecordsPage />, { searchParams: "?entidade=partner&periodo=30d" });

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Registro: Parceiro" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Período: Últimos 30 dias" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("link", { name: "Alteração de parceiro" })).toBeInTheDocument();
  });

  it("explains a network failure and recovers on retry", async () => {
    let calls = 0;
    server.use(
      http.get("/change-records", ({ response }) => {
        calls += 1;
        if (calls === 1) return Response.error();
        return response(200).json({ data: [record], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<ChangeRecordsPage />);

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: "Alteração de parceiro" })).toBeInTheDocument();
  });
});
