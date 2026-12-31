import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { APP_NAME } from "@/lib/brand";
import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aChangeRecord, me, renderPage, serveChangeRecord, serveMe } from "../test/helpers";
import { ChangeRecordPage } from "./change-record-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const update = aChangeRecord({
  before: { name: "João da Silva", phone: "+5514999991111", types: ["producer"], document: "52998224725" },
  after: {
    name: "João da Silva",
    phone: "+5514999992222",
    types: ["producer", "customer"],
    document: "52998224725",
  },
});

describe("ChangeRecordPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
  });

  afterEach(() => vi.useRealTimers());

  it("shows who, when, the action, the record, and only the fields that changed", async () => {
    serveChangeRecord(update);
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Alteração de parceiro" })).toBeInTheDocument();
    await waitFor(() => expect(document.title).toBe(`Alteração de parceiro · ${APP_NAME}`));
    const trail = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(within(trail).getByRole("link", { name: "Registro de alterações" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes",
    );
    const who = screen.getByRole("region", { name: "Quem e quando" });
    expect(who).toHaveTextContent("Quando14/10/2026 14:30:07");
    expect(who).toHaveTextContent("Quem fezAna Souza");
    expect(who).toHaveTextContent("AçãoAlteração de parceiro");
    expect(who).toHaveTextContent("RegistroParceiro · João da Silva");
    expect(who).not.toHaveTextContent("Dados pessoais");

    const table = screen.getByRole("table", { name: "O que mudou" });
    expect(within(table).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Campo",
      "Antes",
      "Depois",
    ]);
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows).toHaveLength(2);
    expect(within(rows[0]).getByRole("rowheader")).toHaveTextContent("Telefone");
    expect(rows[0]).toHaveTextContent("(14) 99999-1111");
    expect(rows[0]).toHaveTextContent("(14) 99999-2222");
    expect(rows[1]).toHaveTextContent("Tipos");
    expect(rows[1]).toHaveTextContent("Produtor, Cliente");
  });

  it("shows the unchanged fields on request and announces how many", async () => {
    serveChangeRecord(update);
    renderPage(<ChangeRecordPage id="cr1" />);

    const checkbox = await screen.findByRole("checkbox", { name: "Mostrar o que não mudou" });
    expect(checkbox).not.toBeChecked();
    await userEvent.click(checkbox);

    const table = screen.getByRole("table", { name: "O que mudou" });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows).toHaveLength(4);
    expect(rows[0]).toHaveTextContent("Nome");
    expect(rows[0]).toHaveClass("text-muted-foreground");
    expect(rows[3]).toHaveTextContent("529.982.247-25");
    expect(screen.getByText("4 campos mostrados")).toBeInTheDocument();
  });

  it("links to the other changes of the request and to the record's history", async () => {
    serveChangeRecord(update);
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(
      await screen.findByRole("link", { name: "Ver as outras alterações desta mesma requisição" }),
    ).toHaveAttribute("href", "/auditoria/alteracoes?requisicao=rq1&periodo=personalizado&de=2026-10-07&ate=2026-10-21");
    expect(screen.getByRole("link", { name: "Ver o histórico deste registro" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes?entidade=partner&registro=p1",
    );
  });

  it("leaves out the request link for a job, and marks your own change", async () => {
    serveChangeRecord(aChangeRecord({ request_id: null, actor_id: me.id, actor_name: me.name }));
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(await screen.findByRole("link", { name: "Ver o histórico deste registro" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /mesma requisição/ })).toBeNull();
    await waitFor(() =>
      expect(screen.getByRole("region", { name: "Quem e quando" })).toHaveTextContent(`${me.name}Você`),
    );
  });

  it("shows a register as the saved data", async () => {
    serveChangeRecord(
      aChangeRecord({ action: "party.partner.register", before: null, after: { name: "João", third_party: false } }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const table = await screen.findByRole("table", { name: "Dados cadastrados" });
    expect(screen.getByRole("heading", { level: 2, name: "Dados cadastrados" })).toBeInTheDocument();
    expect(within(table).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Campo",
      "Valor",
    ]);
    expect(table).toHaveTextContent("Pesagem avulsaNão");
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("shows a purge as the last state", async () => {
    serveChangeRecord(aChangeRecord({ action: "party.partner.purge", after: null }));
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(await screen.findByRole("table", { name: "Dados apagados" })).toHaveTextContent("João da Silva");
  });

  it("says when the data is no longer kept, or when no field changed", async () => {
    serveChangeRecord(aChangeRecord({ before: null, after: null }));
    const { unmount } = renderPage(<ChangeRecordPage id="cr1" />);
    expect(await screen.findByText("Os dados desta alteração não são mais guardados.")).toBeInTheDocument();
    unmount();

    serveChangeRecord(aChangeRecord({ before: { name: "A" }, after: { name: "A" } }));
    renderPage(<ChangeRecordPage id="cr1" />);
    expect(await screen.findByText("Nenhum campo mudou.")).toBeInTheDocument();
    expect(screen.queryByRole("table")).toBeNull();
    await userEvent.click(screen.getByRole("checkbox", { name: "Mostrar o que não mudou" }));
    expect(screen.getByRole("table", { name: "O que mudou" })).toHaveTextContent("NomeAA");
  });

  it("shows anonymized personal data as text with an icon", async () => {
    serveChangeRecord(
      aChangeRecord({
        anonymized_at: "2026-10-15T12:00:05Z",
        before: { name: "[anonymized]", phone: "[anonymized]" },
        after: { name: "[anonymized]", phone: "[anonymized]", kind: "producer" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const who = await screen.findByRole("region", { name: "Quem e quando" });
    expect(who).toHaveTextContent("Anonimizados em 15/10/2026 09:00:05");
    expect(who).toHaveTextContent("A pessoa a quem esses dados pertencem foi apagada do sistema.");
    expect(who).toHaveTextContent("Parceiro · Dado anonimizado");
    await userEvent.click(screen.getByRole("checkbox", { name: "Mostrar o que não mudou" }));
    const table = screen.getByRole("table", { name: "O que mudou" });
    expect(within(table).getAllByText("Dado anonimizado")[0]).toHaveAttribute(
      "title",
      "Dado pessoal anonimizado porque a pessoa foi apagada do sistema.",
    );
    expect(table).toHaveTextContent("Tipo—não informadoproducer");
  });

  it("shows restricted values as text with a lock, always among the changed fields", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: {
          name: "[restricted]",
          pix_key: "[restricted]",
          holder: { document: "[restricted]", city: "Bauru" },
          documents: ["[restricted]"],
          bank: "001",
        },
        after: {
          name: "[restricted]",
          pix_key: "[restricted]",
          holder: { document: "[restricted]", city: "Bauru" },
          documents: ["[restricted]"],
          bank: "001",
        },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const who = await screen.findByRole("region", { name: "Quem e quando" });
    expect(who).toHaveTextContent("RegistroParceiro · Dado restrito");
    expect(screen.queryByText("Nenhum campo mudou.")).toBeNull();
    const table = screen.getByRole("table", { name: "O que mudou" });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows.map((row) => row.textContent)).toEqual([
      "NomeDado restritoDado restrito",
      "Chave PIXDado restritoDado restrito",
      "Titular · DocumentoDado restritoDado restrito",
      "documentsDado restritoDado restrito",
    ]);
    rows.forEach((row) => expect(row).not.toHaveClass("text-muted-foreground"));
    const restricted = within(rows[1]).getAllByText("Dado restrito")[0];
    expect(restricted).toHaveAttribute("title", "Você não tem permissão para ver este dado.");
    expect(restricted).toHaveClass("italic");
    expect(restricted.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
    expect(within(rows[2]).getAllByText("Dado restrito")[0]).toHaveAttribute(
      "title",
      "Você não tem permissão para ver este dado.",
    );
    expect(table).not.toHaveTextContent("[restricted]");
    expect(table).not.toHaveTextContent("Bauru");
  });

  it("keeps the ids and the raw data closed for support, with copy buttons", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    serveChangeRecord(update);
    renderPage(<ChangeRecordPage id="cr1" />);

    const trigger = await screen.findByRole("button", { name: "Dados completos (para o suporte)" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("cr1")).toBeNull();
    await user.click(trigger);

    expect(screen.getByText("cr1")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Antes" })).toHaveTextContent('"phone": "+5514999991111"');
    await user.click(screen.getByRole("button", { name: "Copiar Requisição" }));
    expect(await navigator.clipboard.readText()).toBe("rq1");
    expect(screen.getByRole("button", { name: "Copiado Requisição" })).toBeInTheDocument();

    act(() => {
      vi.advanceTimersByTime(3_000);
    });
    expect(screen.getByRole("button", { name: "Copiar Requisição" })).toBeInTheDocument();
  });

  it("shows the not-found state", async () => {
    serveChangeRecord(null);
    renderPage(<ChangeRecordPage id="x" />);

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para o registro de alterações" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes",
    );
  });

  it("shows the API's error with a retry", async () => {
    let calls = 0;
    server.use(
      http.get("/change-records/{id}", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: update });
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Alteração de parceiro" })).toBeInTheDocument();
  });

  it("shows the forbidden state without the permission or on a 403", async () => {
    const { unmount } = renderPage(<ChangeRecordPage id="cr1" />, { membership: restrictedTo() });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    unmount();

    server.use(
      http.get("/change-records/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ChangeRecordPage id="cr1" />, { membership: restrictedTo("change_record:read") });
    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });

  it("shows one block per field on a phone", async () => {
    setViewportWidth(360);
    serveChangeRecord(update);
    renderPage(<ChangeRecordPage id="cr1" />);

    const list = await screen.findByRole("list", { name: "O que mudou" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(within(items[0]).getByRole("heading", { level: 3, name: "Telefone" })).toBeInTheDocument();
    expect(items[0]).toHaveTextContent("Antes(14) 99999-1111");
    expect(items[0]).toHaveTextContent("Depois(14) 99999-2222");
  });

  it("shows text that only looks like a date as it came, without breaking the page", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "party.partner.register",
        before: null,
        after: { at: "2026-02-30T10:00:00Z", on: "2026-13-45" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const table = await screen.findByRole("table", { name: "Dados cadastrados" });
    expect(table).toHaveTextContent("Quando2026-02-30T10:00:00Z");
    expect(table).toHaveTextContent("on2026-13-45");
  });

  it("names the address fields and shows partner types, roles, and company kinds in words", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "party.partner.register",
        before: null,
        after: {
          types: ["producer", "driver"],
          role: "owner",
          kind: "farm",
          address: { street: "Rua A", number: "10", city: "Bauru", state: "SP", zip: "17010000" },
        },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const table = await screen.findByRole("table", { name: "Dados cadastrados" });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows.map((row) => row.textContent)).toEqual([
      "TiposProdutor, Motorista",
      "PerfilDono",
      "TipoFazenda",
      "Endereço · RuaRua A",
      "Endereço · Número10",
      "Endereço · MunicípioBauru",
      "Endereço · UFSP",
      "Endereço · CEP17010-000",
    ]);
  });

  it("tells to copy by hand when the browser refuses the clipboard", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const user = userEvent.setup();
    const refuse = vi
      .spyOn(navigator.clipboard, "writeText")
      .mockRejectedValue(new DOMException("Denied", "NotAllowedError"));
    serveChangeRecord(update);
    renderPage(<ChangeRecordPage id="cr1" />);

    await user.click(await screen.findByRole("button", { name: "Dados completos (para o suporte)" }));
    await user.click(screen.getByRole("button", { name: "Copiar Requisição" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Não foi possível copiar. Selecione o texto e copie."),
    );
    expect(refuse).toHaveBeenCalledWith("rq1");
    expect(screen.getByRole("button", { name: "Copiar Requisição" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Copiado Requisição" })).toBeNull();
    expect(screen.getByText("rq1")).toHaveClass("select-text");
    expect(screen.getByText("rq1")).not.toHaveClass("select-none");
    error.mockRestore();
    refuse.mockRestore();
  });
});
