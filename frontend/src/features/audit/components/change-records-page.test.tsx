import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aMember, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  aChangeRecord,
  ana,
  lastQuery,
  me,
  renderPage,
  serveActors,
  serveChangeRecords,
  serveMe,
} from "../test/helpers";
import { ChangeRecordsPage } from "./change-records-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const partnerUpdate = aChangeRecord();
const mine = aChangeRecord({
  id: "cr2",
  actor_id: me.id,
  actor_name: me.name,
  action: "inventory.product.register",
  entity: "product",
  entity_id: "d1",
  before: null,
  after: { name: "Diesel S10" },
  occurred_at: "2026-10-14T12:02:41Z",
});
const bySystem = aChangeRecord({
  id: "cr3",
  request_id: null,
  actor_kind: "system",
  actor_id: null,
  actor_name: null,
  action: "inventory.movement.register",
  entity: "movement",
  before: null,
  after: { quantity: 1 },
});
const removedAccount = aChangeRecord({
  id: "cr4",
  actor_name: null,
  actor_id: "gone",
  before: { name: "[anonymized]" },
  after: null,
  action: "party.partner.purge",
});
const keyWithoutName = aChangeRecord({
  id: "cr5",
  actor_kind: "integration",
  actor_id: "k1",
  actor_name: null,
  action: "weighing.partner_purged",
  entity: "ticket",
});

describe("ChangeRecordsPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-15T15:00:00Z"));
    serveMe();
  });

  afterEach(() => vi.useRealTimers());

  it("lists who did what, to which record, and when, with seconds", async () => {
    serveChangeRecords(() => [partnerUpdate, mine, bySystem, removedAccount, keyWithoutName], 1248);
    renderPage(<ChangeRecordsPage />);

    const table = await screen.findByRole("table", { name: "Registros de alterações" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "O que foi feito",
      "Quem fez",
      "Registro",
      "Quando",
    ]);
    expect(within(rows[1]).getByRole("link", { name: "Alteração de parceiro" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes/cr1",
    );
    expect(rows[1]).toHaveTextContent("Ana Souza");
    expect(rows[1]).toHaveTextContent("ParceiroJoão da Silva");
    expect(rows[1]).toHaveTextContent("14/10/2026 14:30:07");
    expect(within(rows[2]).getByRole("link", { name: "Cadastro de produto" })).toBeInTheDocument();
    await waitFor(() => expect(rows[2]).toHaveTextContent(`${me.name}Você`));
    expect(rows[2]).toHaveTextContent("Diesel S10");
    expect(rows[3]).toHaveTextContent("Registro de movimento");
    expect(rows[3]).toHaveTextContent("Sistema");
    expect(within(rows[4]).getByText("Conta removida")).toHaveAttribute(
      "title",
      "A conta desta pessoa foi removida do sistema.",
    );
    expect(rows[4]).toHaveTextContent("Dado anonimizado");
    expect(within(rows[5]).getByRole("link", { name: "Dados do parceiro apagados dos tickets" })).toBeInTheDocument();
    expect(rows[5]).toHaveTextContent("Chave de integração");
    expect(screen.getByText("1.248 registros")).toBeInTheDocument();
    expect(table).not.toHaveTextContent("cr1");
  });

  it("names the settings by the module that was changed", async () => {
    serveChangeRecords(() => [
      aChangeRecord({ action: "finance.settings.update", entity: "settings", before: null, after: {} }),
      aChangeRecord({ id: "cr2", action: "procurement.settings.update", entity: "settings", before: null, after: {} }),
    ]);
    renderPage(<ChangeRecordsPage />);

    const table = await screen.findByRole("table", { name: "Registros de alterações" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getAllByRole("cell")[2]).toHaveTextContent("Configurações do financeiro");
    expect(within(rows[2]).getAllByRole("cell")[2]).toHaveTextContent("Configurações dos pedidos de compra");
  });

  it("shows a restricted name as such in the record column", async () => {
    serveChangeRecords(() => [
      aChangeRecord({ before: { name: "[restricted]" }, after: { name: "[restricted]", pix_key: "[restricted]" } }),
    ]);
    renderPage(<ChangeRecordsPage />);

    const table = await screen.findByRole("table", { name: "Registros de alterações" });
    const row = within(table).getAllByRole("row")[1];
    const record = within(row).getAllByRole("cell")[2];
    expect(record).toHaveTextContent("ParceiroDado restrito");
    expect(within(record).getByText("Dado restrito")).toHaveAttribute(
      "title",
      "Você não tem permissão para ver este dado.",
    );
    expect(row).not.toHaveTextContent("[restricted]");
  });

  it("asks for the last 7 days by default, in Brasília time", async () => {
    const served = serveChangeRecords(() => [partnerUpdate]);
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: "Registros de alterações" });
    const query = lastQuery(served);
    expect(query.get("from")).toBe("2026-10-09T00:00:00.000-03:00");
    expect(query.get("to")).toBe("2026-10-15T23:59:59.999-03:00");
    expect(query.get("page")).toBe("1");
    expect(query.get("per_page")).toBe("20");
    expect(screen.getByRole("button", { name: "Período: Últimos 7 dias" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Limpar filtros" })).toBeNull();
  });

  it("maps the URL filters to the API", async () => {
    serveActors();
    const served = serveChangeRecords(() => [partnerUpdate]);
    renderPage(<ChangeRecordsPage />, {
      searchParams: "?quem=u-ana&entidade=partner&acao=party.partner.update&periodo=hoje",
    });

    await screen.findByRole("table", { name: "Registros de alterações" });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const query = lastQuery(served);
    expect(query.get("actor_id")).toBe("u-ana");
    expect(query.get("entity")).toBe("partner");
    expect(query.get("action")).toBe("party.partner.update");
    expect(query.get("from")).toBe("2026-10-15T00:00:00.000-03:00");
    expect(screen.getByRole("combobox", { name: "Registro: Parceiro" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Ação: Alteração de parceiro" })).toBeInTheDocument();
    expect(await screen.findByRole("combobox", { name: "Quem fez: Ana Souza" })).toBeInTheDocument();
  });

  it("opens a record's history with no period and a removable chip", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveChangeRecords(() => [partnerUpdate]);
    renderPage(<ChangeRecordsPage />, { searchParams: "?entidade=partner&registro=p1", onUrlUpdate });

    await screen.findByRole("table", { name: "Registros de alterações" });
    let query = lastQuery(served);
    expect(query.get("entity_id")).toBe("p1");
    expect(query.has("from")).toBe(false);
    expect(query.has("to")).toBe(false);
    expect(screen.getByRole("button", { name: "Período: Todo o período" })).toBeInTheDocument();
    expect(screen.getByText("Só este registro")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Só este registro (remover filtro)" }));

    await waitFor(() => expect(lastQuery(served).has("entity_id")).toBe(false));
    query = lastQuery(served);
    expect(query.get("from")).toBe("2026-10-09T00:00:00.000-03:00");
    expect(query.get("entity")).toBe("partner");
    expect(screen.getByRole("button", { name: /^Mais filtros/ })).toHaveFocus();
  });

  it("opens the changes of one request", async () => {
    const served = serveChangeRecords(() => [partnerUpdate]);
    renderPage(<ChangeRecordsPage />, { searchParams: "?requisicao=rq1" });

    await screen.findByRole("table", { name: "Registros de alterações" });
    expect(lastQuery(served).get("request_id")).toBe("rq1");
    expect(lastQuery(served).has("from")).toBe(false);
    expect(screen.getByRole("button", { name: "Só esta requisição (remover filtro)" })).toBeInTheDocument();
  });

  it("filters by kind of record, keeps only its actions, and goes back to page 1", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveChangeRecords(() => [partnerUpdate]);
    renderPage(<ChangeRecordsPage />, {
      searchParams: "?pagina=3&acao=party.partner.update",
      onUrlUpdate,
    });

    await screen.findByRole("table", { name: "Registros de alterações" });
    await userEvent.click(screen.getByRole("combobox", { name: "Registro: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Produto" }));

    await waitFor(() => expect(lastQuery(served).get("entity")).toBe("product"));
    expect(lastQuery(served).has("action")).toBe(false);
    expect(lastQuery(served).get("page")).toBe("1");
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?entidade=product");

    await userEvent.click(screen.getByRole("combobox", { name: "Ação: Todas" }));
    const options = await screen.findAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual([
      "Todas",
      "Cadastro de produto",
      "Alteração de produto",
      "Remoção de produto",
      "Apagamento de produto",
      "Alteração do produto do resíduo",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "Remoção de produto" }));
    await waitFor(() => expect(lastQuery(served).get("action")).toBe("inventory.product.remove"));
  });

  it("filters by who did it: you, the members by user, and the keys", async () => {
    const served = serveChangeRecords(() => [partnerUpdate]);
    const actors = serveActors({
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
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: "Registros de alterações" });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    expect(actors.queries).toHaveLength(0);
    await userEvent.click(screen.getByRole("combobox", { name: "Quem fez: Todos" }));

    const you = await screen.findByRole("option", { name: /^Você/ });
    expect(you).toHaveTextContent("Pessoa");
    const key = await screen.findByRole("option", { name: /Automação da balança/ });
    expect(key).toHaveTextContent("Chave de integração");
    expect(screen.queryAllByRole("option", { name: new RegExp(me.name) })).toHaveLength(0);
    await userEvent.click(screen.getByRole("option", { name: /Ana Souza/ }));

    await waitFor(() => expect(lastQuery(served).get("actor_id")).toBe("u-ana"));
    expect(await screen.findByText("1 registro encontrado")).toBeInTheDocument();
  });

  it("invites to change the period when the default view is empty", async () => {
    serveChangeRecords(() => []);
    renderPage(<ChangeRecordsPage />);

    expect(await screen.findByRole("heading", { name: "Nenhuma alteração neste período" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mudar o período" }));

    expect(await screen.findByRole("radio", { name: "Últimos 30 dias" })).toBeInTheDocument();
  });

  it("says nothing was found under filters and clears them back to 7 days", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveChangeRecords(() => []);
    renderPage(<ChangeRecordsPage />, { searchParams: "?entidade=partner&periodo=hoje", onUrlUpdate });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""));
  });

  it("shows the API's error with a retry", async () => {
    let calls = 0;
    server.use(
      http.get("/change-records", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(400).json(errorBody("bad_request", "Parâmetro inválido."))
          : response(200).json({ data: [partnerUpdate], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<ChangeRecordsPage />);

    expect(await screen.findByText("Parâmetro inválido.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("link", { name: "Alteração de parceiro" })).toBeInTheDocument();
  });

  it("shows the API's 422 on the period", async () => {
    server.use(
      http.get("/change-records", ({ response }) =>
        response(422).json(errorBody("invalid", "A data final não pode ser antes da inicial.", "to")),
      ),
    );
    renderPage(<ChangeRecordsPage />);

    expect(await screen.findByText("A data final não pode ser antes da inicial.")).toBeInTheDocument();
  });

  it("shows the forbidden state without the permission or on a 403", async () => {
    const served = serveChangeRecords(() => [partnerUpdate]);
    const { unmount } = renderPage(<ChangeRecordsPage />, { membership: restrictedTo("partner:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
    unmount();

    server.use(
      http.get("/change-records", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ChangeRecordsPage />, { membership: restrictedTo("change_record:read") });
    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });

  it("shows list items and a filters sheet on a phone", async () => {
    setViewportWidth(360);
    serveChangeRecords(() => [partnerUpdate]);
    renderPage(<ChangeRecordsPage />);

    const list = await screen.findByRole("list", { name: "Registros de alterações" });
    expect(within(list).getByRole("link", { name: "Alteração de parceiro" })).toBeInTheDocument();
    expect(list).toHaveTextContent("Ana Souza");
    expect(list).toHaveTextContent("14/10/2026 14:30:07");
    expect(list).toHaveTextContent("João da Silva");
    expect(screen.queryByRole("button", { name: "Período: Últimos 7 dias" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Quem fez: Todos" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Registro: Todos" })).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    expect(await screen.findByRole("combobox", { name: "Registro: Todos" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Período: Últimos 7 dias" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Quem fez: Todos" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Ação: Todas" })).toBeInTheDocument();
  });

  it("names an actor that is in no list as not found, never by its id", async () => {
    serveActors({ members: [ana], keys: [] });
    serveChangeRecords(() => []);
    renderPage(<ChangeRecordsPage />, { searchParams: "?quem=01960000-0000-7000-8000-00000000dead" });

    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    expect(await screen.findByRole("combobox", { name: "Quem fez: Pessoa não encontrada" })).toBeInTheDocument();
    expect(screen.queryByText(/00000000dead/)).toBeNull();
  });

  it("loads every page of members and keys before offering them", async () => {
    const pages: string[] = [];
    serveChangeRecords(() => [partnerUpdate]);
    server.use(
      http.get("/members", ({ request, response }) => {
        const page = new URL(request.url).searchParams.get("page") ?? "1";
        pages.push(`members:${page}`);
        const member =
          page === "1" ? ana : aMember({ id: "m-late", user_id: "u-late", name: "Zélia Martins" });
        return response(200).json({ data: [member], meta: { page: Number(page), per_page: 100, total: 2 } });
      }),
      http.get("/integration-keys", ({ response }) => {
        pages.push("keys:1");
        return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      }),
    );
    renderPage(<ChangeRecordsPage />);

    await screen.findByRole("table", { name: "Registros de alterações" });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Quem fez: Todos" }));

    expect(await screen.findByRole("option", { name: /Zélia Martins/ })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: /Ana Souza/ })).toBeInTheDocument();
    expect(pages).toEqual(expect.arrayContaining(["members:1", "members:2", "keys:1"]));
  });

  it("offers the anonymization under a partner", async () => {
    serveChangeRecords(() => [partnerUpdate]);
    renderPage(<ChangeRecordsPage />, { searchParams: "?entidade=partner" });

    await screen.findByRole("table", { name: "Registros de alterações" });
    await userEvent.click(screen.getByRole("combobox", { name: "Ação: Todas" }));
    expect(await screen.findByRole("option", { name: "Anonimização de dados pessoais" })).toBeInTheDocument();
  });
});
