import { configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  aRequestRecordSummary,
  lastQuery,
  me,
  renderPage,
  serveMe,
  serveRequestRecords,
} from "../test/helpers";
import { RequestRecordsPage } from "./request-records-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const read = aRequestRecordSummary();
const refused = aRequestRecordSummary({
  id: "rr2",
  actor_id: me.id,
  actor_name: me.name,
  method: "DELETE",
  route: "/partners/{id}",
  status: 403,
  duration_ms: 1_250,
  occurred_at: "2026-10-14T17:29:40Z",
});
const failed = aRequestRecordSummary({
  id: "rr3",
  actor_kind: "integration",
  actor_id: "k1",
  actor_name: "Automação da balança",
  method: "POST",
  route: "/tickets",
  status: 500,
});
const odd = aRequestRecordSummary({ id: "rr4", method: "HEAD", status: 302, actor_kind: "anonymous", actor_id: null, actor_name: null });

describe("RequestRecordsPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-15T15:00:00Z"));
    serveMe();
  });

  afterEach(() => vi.useRealTimers());

  it("lists what was asked, by whom, the result, the duration, and when", async () => {
    serveRequestRecords(() => [read, refused, failed, odd], 3812);
    renderPage(<RequestRecordsPage />);

    const table = await screen.findByRole("table", { name: "Registros de requisições" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "O que foi pedido",
      "Quem fez",
      "Resultado",
      "Duração",
      "Quando",
    ]);
    expect(within(rows[1]).getByRole("link", { name: "Consulta" })).toHaveAttribute(
      "href",
      "/auditoria/requisicoes/rr1",
    );
    expect(rows[1]).toHaveTextContent("/partners");
    expect(rows[1]).toHaveTextContent("Ana Souza");
    expect(rows[1]).toHaveTextContent("Concluída 200");
    expect(rows[1]).toHaveTextContent("42 ms");
    expect(rows[1]).toHaveTextContent("14/10/2026 14:31:02");
    expect(within(rows[2]).getByRole("link", { name: "Remoção" })).toBeInTheDocument();
    expect(rows[2]).toHaveTextContent("/partners/{id}");
    expect(rows[2]).toHaveTextContent("Recusada 403");
    expect(rows[2]).toHaveTextContent("1.250 ms");
    await waitFor(() => expect(rows[2]).toHaveTextContent(`${me.name}Você`));
    expect(rows[3]).toHaveTextContent("Envio");
    expect(rows[3]).toHaveTextContent("Automação da balança");
    expect(rows[3]).toHaveTextContent("Com erro 500");
    expect(within(rows[4]).getByRole("link", { name: "HEAD" })).toBeInTheDocument();
    expect(rows[4]).toHaveTextContent("Código 302");
    expect(rows[4]).toHaveTextContent("Sem login");
    expect(screen.getByText("3.812 registros")).toBeInTheDocument();
  });

  it("asks for today by default, in Brasília time", async () => {
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />);

    await screen.findByRole("table", { name: "Registros de requisições" });
    const query = lastQuery(served);
    expect(query.get("from")).toBe("2026-10-15T00:00:00.000-03:00");
    expect(query.get("to")).toBe("2026-10-15T23:59:59.999-03:00");
    expect(screen.getByRole("button", { name: "Período: Hoje" })).toBeInTheDocument();
  });

  it("maps the URL filters to the API", async () => {
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, {
      searchParams: "?metodo=delete&resultado=403&rota=%2Fpartners%2F%7Bid%7D&quem=u-ana&periodo=7d",
    });

    await screen.findByRole("table", { name: "Registros de requisições" });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const query = lastQuery(served);
    expect(query.get("method")).toBe("DELETE");
    expect(query.get("status")).toBe("403");
    expect(query.get("route")).toBe("/partners/{id}");
    expect(query.get("actor_id")).toBe("u-ana");
    expect(query.get("from")).toBe("2026-10-09T00:00:00.000-03:00");
    expect(screen.getByRole("combobox", { name: "Tipo: Remoção (DELETE)" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Resultado: Sem permissão (403)" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Rota" })).toHaveValue("/partners/{id}");
  });

  it("ignores a result code out of range in the URL", async () => {
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, { searchParams: "?resultado=999&metodo=TRACE" });

    await screen.findByRole("table", { name: "Registros de requisições" });
    expect(lastQuery(served).has("status")).toBe(false);
    expect(lastQuery(served).has("method")).toBe(false);
  });

  it("filters by type and by result, back to page 1", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, { searchParams: "?pagina=2", onUrlUpdate });

    await screen.findByRole("table", { name: "Registros de requisições" });
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Envio (POST)" }));
    await waitFor(() => expect(lastQuery(served).get("method")).toBe("POST"));
    expect(lastQuery(served).get("page")).toBe("1");

    await userEvent.click(screen.getByRole("combobox", { name: "Resultado: Todos" }));
    await userEvent.type(screen.getByRole("combobox", { name: "Buscar resultado" }), "permis");
    await userEvent.click(await screen.findByRole("option", { name: "Sem permissão (403)" }));
    await waitFor(() => expect(lastQuery(served).get("status")).toBe("403"));
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?metodo=POST&resultado=403");
  });

  it("filters by the whole route after a pause, trimmed", async () => {
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />);

    await screen.findByRole("table", { name: "Registros de requisições" });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const input = screen.getByRole("textbox", { name: "Rota" });
    expect(input).toHaveAccessibleDescription("Use o caminho como aparece na lista.");
    expect(input).toHaveAttribute("placeholder", "Ex.: /partners/{id}");
    expect(input).toHaveAttribute("maxlength", "200");
    fireEvent.change(input, { target: { value: " /tickets " } });

    await waitFor(() => expect(lastQuery(served).get("route")).toBe("/tickets"));
  });

  it("says nothing was found and clears every filter back to today", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveRequestRecords(() => []);
    renderPage(<RequestRecordsPage />, { searchParams: "?metodo=GET&periodo=30d", onUrlUpdate });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""));
  });

  it("invites to change the period when today is empty", async () => {
    serveRequestRecords(() => []);
    renderPage(<RequestRecordsPage />);

    expect(await screen.findByRole("heading", { name: "Nenhuma requisição neste período" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mudar o período" }));
    expect(await screen.findByRole("radio", { name: "Últimos 7 dias" })).toBeInTheDocument();
  });

  it("shows the API's error and the forbidden state", async () => {
    server.use(
      http.get("/request-records", ({ response }) =>
        response(422).json(errorBody("invalid", "Rota inválida.", "route")),
      ),
    );
    const { unmount } = renderPage(<RequestRecordsPage />);
    expect(await screen.findByText("Rota inválida.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    unmount();

    renderPage(<RequestRecordsPage />, { membership: restrictedTo("change_record:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows list items and a filters sheet on a phone", async () => {
    setViewportWidth(360);
    serveRequestRecords(() => [refused]);
    renderPage(<RequestRecordsPage />);

    const list = await screen.findByRole("list", { name: "Registros de requisições" });
    expect(within(list).getByRole("link", { name: "Remoção" })).toBeInTheDocument();
    expect(list).toHaveTextContent("/partners/{id}");
    expect(list).toHaveTextContent("Recusada 403");
    expect(screen.queryByRole("button", { name: "Período: Hoje" })).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Rota" })).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    expect(await screen.findByRole("textbox", { name: "Rota" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Período: Hoje" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Tipo: Todos" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Resultado: Todos" })).toBeInTheDocument();
  });

  it("ignores a route in the URL longer than the API takes", async () => {
    const served = serveRequestRecords(() => [read]);
    const long = `/${"a".repeat(200)}`;
    const { unmount } = renderPage(<RequestRecordsPage />, {
      searchParams: `?rota=${encodeURIComponent(long)}`,
    });

    await screen.findByRole("table", { name: "Registros de requisições" });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    expect(lastQuery(served).has("route")).toBe(false);
    expect(screen.getByRole("textbox", { name: "Rota" })).toHaveValue("");
    unmount();

    const fits = `/${"a".repeat(199)}`;
    renderPage(<RequestRecordsPage />, { searchParams: `?rota=${encodeURIComponent(fits)}` });
    await waitFor(() => expect(lastQuery(served).get("route")).toBe(fits));
  });
});
