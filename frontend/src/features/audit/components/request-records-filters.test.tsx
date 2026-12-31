import { configure, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aMember } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  aRequestRecordSummary,
  ana,
  lastQuery,
  me,
  renderPage,
  serveActors,
  serveMe,
  serveRequestRecords,
} from "../test/helpers";
import { RequestRecordsPage } from "./request-records-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const read = aRequestRecordSummary();
const TABLE = "Registros de requisições";

function setNow(iso: string) {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(iso));
}

describe("RequestRecordsPage filters and period", () => {
  beforeEach(() => {
    resetNavigation();
    setNow("2026-10-15T15:00:00Z");
    serveMe();
  });

  afterEach(() => vi.useRealTimers());

  it("still asks for the 15th at 23:30 in Brasília, when it is already the 16th in UTC", async () => {
    setNow("2026-10-16T02:30:00Z");
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("from")).toBe("2026-10-15T00:00:00.000-03:00");
    expect(lastQuery(served).get("to")).toBe("2026-10-15T23:59:59.999-03:00");
  });

  it("offers Hoje first and no Todo o período", async () => {
    serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(screen.getByRole("button", { name: "Período: Hoje" }));
    const radios = await screen.findAllByRole("radio");
    expect(radios.map((radio) => radio.textContent)).toEqual([
      "Hoje",
      "Ontem",
      "Últimos 7 dias",
      "Últimos 30 dias",
      "Este mês",
      "Mês passado",
      "Personalizado",
    ]);
  });

  it("sends a custom period with its offset and goes back to page 1", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveRequestRecords(() => [read], 500);
    renderPage(<RequestRecordsPage />, { searchParams: "?pagina=5", onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("page")).toBe("5");
    await userEvent.click(screen.getByRole("button", { name: "Período: Hoje" }));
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

  it("falls back to today when the custom period in the URL ends before it starts", async () => {
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, {
      searchParams: "?periodo=personalizado&de=2026-10-10&ate=2026-10-01",
    });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("from")).toBe("2026-10-15T00:00:00.000-03:00");
    expect(screen.getByRole("button", { name: "Período: Hoje" })).toBeInTheDocument();
  });

  it("accepts the limits of the result code, 100 and 599, and ignores anything outside them", async () => {
    const served = serveRequestRecords(() => [read]);
    const { unmount } = renderPage(<RequestRecordsPage />, { searchParams: "?resultado=100" });
    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("status")).toBe("100");
    expect(screen.getByRole("combobox", { name: "Resultado: Código 100" })).toBeInTheDocument();
    unmount();

    const upper = renderPage(<RequestRecordsPage />, { searchParams: "?resultado=599" });
    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("status")).toBe("599");
    upper.unmount();

    for (const bad of ["99", "600", "4xx", "-200", "20.5", "0", ""]) {
      const { unmount: close } = renderPage(<RequestRecordsPage />, { searchParams: `?resultado=${bad}` });
      await screen.findByRole("table", { name: TABLE });
      expect(lastQuery(served).has("status"), `resultado=${bad}`).toBe(false);
      close();
    }
  });

  it("reads the verb in any case and sends it in capitals", async () => {
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, { searchParams: "?metodo=patch" });

    await screen.findByRole("table", { name: TABLE });
    expect(lastQuery(served).get("method")).toBe("PATCH");
    expect(screen.getByRole("combobox", { name: "Tipo: Alteração (PATCH)" })).toBeInTheDocument();
  });

  it("filters by Substituição, the requests that store a whole thing over the old one", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, { onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Substituição (PUT)" }));

    await waitFor(() => expect(lastQuery(served).get("method")).toBe("PUT"));
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?metodo=PUT");
    expect(screen.getByRole("combobox", { name: "Tipo: Substituição (PUT)" })).toBeInTheDocument();
  });

  it("lists the types and the common results in the order of the spec", async () => {
    serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo: Todos" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual([
      "Todos",
      "Consulta (GET)",
      "Envio (POST)",
      "Alteração (PATCH)",
      "Substituição (PUT)",
      "Remoção (DELETE)",
    ]);
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("combobox", { name: "Resultado: Todos" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual([
      "Todos",
      "Concluída (200)",
      "Criada (201)",
      "Aceita (202)",
      "Concluída sem retorno (204)",
      "Pedido inválido (400)",
      "Sem login (401)",
      "Sem permissão (403)",
      "Não encontrada (404)",
      "Conflito (409)",
      "Dados recusados (422)",
      "Muitas tentativas (429)",
      "Erro interno (500)",
      "Serviço externo (502)",
      "Sistema ocupado (503)",
    ]);
  });

  it("goes back to all types when Todos is chosen", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, { searchParams: "?metodo=POST&pagina=2", onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo: Envio (POST)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Todos" }));

    await waitFor(() => expect(lastQuery(served).has("method")).toBe(false));
    expect(lastQuery(served).get("page")).toBe("1");
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("");
  });

  it("applies the route at once on Enter and drops it when the text is emptied", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, { searchParams: "?pagina=2", onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const input = screen.getByRole("textbox", { name: "Rota" });
    await userEvent.type(input, "/partners/{{id}{Enter}");
    await waitFor(() => expect(lastQuery(served).get("route")).toBe("/partners/{id}"));
    expect(lastQuery(served).get("page")).toBe("1");
    expect(new URLSearchParams(onUrlUpdate.mock.lastCall?.[0].queryString).get("rota")).toBe("/partners/{id}");

    await userEvent.clear(input);
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(lastQuery(served).has("route")).toBe(false));
  });

  it("does not ask for a route made only of spaces", async () => {
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const calls = served.queries.length;
    await userEvent.type(screen.getByRole("textbox", { name: "Rota" }), "   {Enter}");

    expect(served.queries).toHaveLength(calls);
  });

  it("waits for a pause before asking, so typing sends one request", async () => {
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const calls = served.queries.length;
    const input = screen.getByRole("textbox", { name: "Rota" });
    fireEvent.change(input, { target: { value: "/p" } });
    fireEvent.change(input, { target: { value: "/pa" } });
    fireEvent.change(input, { target: { value: "/par" } });

    await waitFor(() => expect(lastQuery(served).get("route")).toBe("/par"));
    expect(served.queries.filter((query) => query.has("route"))).toHaveLength(1);
    expect(served.queries.length).toBe(calls + 1);
  });

  it("drops a route typed just before Limpar filtros", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, { searchParams: "?metodo=GET", onUrlUpdate });

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    fireEvent.change(screen.getByRole("textbox", { name: "Rota" }), { target: { value: "/tickets" } });
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);
    await new Promise((resolve) => setTimeout(resolve, 900));

    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("");
    expect(lastQuery(served).has("route")).toBe(false);
  });

  it("empties the route field when the filters are cleared", async () => {
    serveRequestRecords(() => []);
    renderPage(<RequestRecordsPage />, { searchParams: "?rota=%2Ftickets&metodo=POST&resultado=500" });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    expect(screen.getByRole("textbox", { name: "Rota" })).toHaveValue("/tickets");
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);

    if (!screen.queryByRole("textbox", { name: "Rota" })) {
      await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    }
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Rota" })).toHaveValue(""));
    expect(screen.getByRole("combobox", { name: "Tipo: Todos" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Resultado: Todos" })).toBeInTheDocument();
  });

  it("filters by who did it with the user id of the member, and the key by its id", async () => {
    const served = serveRequestRecords(() => [read]);
    serveActors({
      members: [ana, aMember({ id: "m-me", user_id: me.id, name: me.name })],
      keys: [
        {
          id: "k1",
          name: "Automação da balança",
          last_four: "a1b2",
          permissions: ["ticket:create"],
          created_at: "2026-10-01T10:00:00Z",
          created_by: me.id,
          revoked_at: null,
        },
      ],
    });
    renderPage(<RequestRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Quem fez: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: /Ana Souza/ }));
    await waitFor(() => expect(lastQuery(served).get("actor_id")).toBe("u-ana"));

    await userEvent.click(screen.getByRole("combobox", { name: "Quem fez: Ana Souza" }));
    await userEvent.click(await screen.findByRole("option", { name: /Automação da balança/ }));
    await waitFor(() => expect(lastQuery(served).get("actor_id")).toBe("k1"));

    await userEvent.click(screen.getByRole("combobox", { name: "Quem fez: Automação da balança" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Você/ }));
    await waitFor(() => expect(lastQuery(served).get("actor_id")).toBe(me.id));
  });

  it("narrows the people by what is typed, ignoring accents and case", async () => {
    serveRequestRecords(() => [read]);
    serveActors({ members: [ana, aMember({ id: "m2", user_id: "u-jose", name: "José Álvares" })] });
    renderPage(<RequestRecordsPage />);

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Quem fez: Todos" }));
    await userEvent.type(await screen.findByRole("combobox", { name: "Buscar quem fez" }), "alvares");

    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
    expect(screen.getByRole("option")).toHaveTextContent("José Álvares");
  });

  it("offers only the people when the viewer may not read the integration keys", async () => {
    const asked: string[] = [];
    server.use(
      http.get("/members", ({ request, response }) => {
        asked.push(new URL(request.url).pathname);
        return response(200).json({ data: [ana], meta: { page: 1, per_page: 100, total: 1 } });
      }),
      http.get("/integration-keys", ({ request, response }) => {
        asked.push(new URL(request.url).pathname);
        return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      }),
    );
    serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, {
      membership: restrictedTo("request_record:read", "member:read"),
    });

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Quem fez: Todos" }));
    expect(await screen.findByRole("option", { name: /Ana Souza/ })).toHaveTextContent("Pessoa");
    expect(asked).toEqual(["/members"]);
  });

  it("offers only Você and the options of the data it can read when the viewer reads neither list", async () => {
    const asked: string[] = [];
    server.use(
      http.get("/members", ({ request, response }) => {
        asked.push(new URL(request.url).pathname);
        return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      }),
      http.get("/integration-keys", ({ request, response }) => {
        asked.push(new URL(request.url).pathname);
        return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      }),
    );
    serveRequestRecords(() => [read]);
    renderPage(<RequestRecordsPage />, { membership: restrictedTo("request_record:read") });

    await screen.findByRole("table", { name: TABLE });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Quem fez: Todos" }));
    const options = await screen.findAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual(["Todos", "VocêPessoa"]);
    expect(asked).toEqual([]);
  });

  it("shows the name of the person in the filter from the rows while the lists load", async () => {
    serveRequestRecords(() => [read]);
    serveActors();
    renderPage(<RequestRecordsPage />, { searchParams: "?quem=u-ana" });

    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    expect(await screen.findByRole("combobox", { name: "Quem fez: Ana Souza" })).toBeInTheDocument();
  });
});
