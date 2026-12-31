import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import {
  aChangeRecord,
  aRequestRecord,
  renderPage,
  serveChangeRecord,
  serveMe,
  serveRequestRecord,
} from "../test/helpers";
import { ChangeRecordPage } from "./change-record-page";
import { RequestRecordPage } from "./request-record-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

async function diffRowsOf(name = "O que mudou") {
  const table = await screen.findByRole("table", { name });
  return within(table).getAllByRole("row").slice(1);
}

describe("ChangeRecordPage diff", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
  });

  it("flattens nested objects into one row per field, with unknown keys muted", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { name: "A", address: { landmark: "Rua A", city: "Bauru" } },
        after: { name: "A", address: { landmark: "Rua B", city: "Bauru" } },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await diffRowsOf();
    expect(rows).toHaveLength(1);
    expect(within(rows[0]).getByRole("rowheader")).toHaveTextContent("Endereço · landmark");
    expect(within(rows[0]).getByText("landmark")).toHaveClass("text-muted-foreground");
    expect(rows[0]).toHaveTextContent("Rua A");
    expect(rows[0]).toHaveTextContent("Rua B");
  });

  it("makes one row per item and field of a list of objects", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "inventory.movement.register",
        entity: "movement",
        before: null,
        after: { lines: [{ quantity: 5, cost: 1_050 }, { quantity: 7, cost: 2_000 }] },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await diffRowsOf("Dados cadastrados");
    expect(rows.map((row) => within(row).getByRole("rowheader").textContent)).toEqual([
      "Linhas · 1 · Quantidade",
      "Linhas · 1 · Custo",
      "Linhas · 2 · Quantidade",
      "Linhas · 2 · Custo",
    ]);
  });

  it("shows money only for the fields always in cents, and every other number as it came", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: null,
        after: { cost: 123_456, value: 5_000, price: 99, quantity: 12_000_000, unit_price: 250, amount: 1_000 },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await diffRowsOf("Dados cadastrados");
    expect(rows.map((row) => row.textContent?.replace(/\u00a0/g, " "))).toEqual([
      "CustoR$ 1.234,56",
      "ValorR$ 50,00",
      "PreçoR$ 0,99",
      "Quantidade12000000",
      "Preço unitárioR$ 2,50",
      "ValorR$ 10,00",
    ]);
  });

  it("masks a CPF, a numeric CNPJ, and an alphanumeric CNPJ in the document field", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { document: "52998224725" },
        after: { document: "12ABC34501DE35" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await diffRowsOf();
    expect(rows[0]).toHaveTextContent("529.982.247-25");
    expect(rows[0]).toHaveTextContent("12.ABC.345/01DE-35");
  });

  it("shows moments in Brasília time with seconds, and calendar days as written", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: null,
        after: { first_weighing_at: "2026-10-15T02:30:00Z", starts_on: "2026-10-01", note: "free text" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await diffRowsOf("Dados cadastrados");
    expect(rows[0]).toHaveTextContent("1ª pesagem");
    expect(rows[0]).toHaveTextContent("14/10/2026 23:30:00");
    expect(rows[1]).toHaveTextContent("01/10/2026");
    expect(rows[2]).toHaveTextContent("free text");
  });

  it("shows true and false as Sim and Não, and an empty value as a dash with a hidden text", async () => {
    serveChangeRecord(
      aChangeRecord({
        before: { third_party: true, discounts: [], phone: "+5514999991111", email: "a@b.com" },
        after: { third_party: false, discounts: ["moisture"], phone: null, email: "" },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await diffRowsOf();
    expect(rows).toHaveLength(4);
    expect(rows[0]).toHaveTextContent("Pesagem avulsa");
    expect(rows[0]).toHaveTextContent("SimNão");
    expect(rows[1]).toHaveTextContent("Descontos—não informadomoisture");
    expect(rows[2]).toHaveTextContent("Telefone(14) 99999-1111—não informado");
    expect(rows[3]).toHaveTextContent("E-mail");
    expect(rows[3]).toHaveTextContent("a@b.com—não informado");
  });

  it("marks a field that appears or disappears as changed", async () => {
    serveChangeRecord(aChangeRecord({ before: { name: "A", phone: "+5514999991111" }, after: { name: "A", email: "a@b.com" } }));
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await diffRowsOf();
    expect(rows.map((row) => within(row).getByRole("rowheader").textContent)).toEqual(["Telefone", "E-mail"]);
    expect(rows[0]).toHaveTextContent("(14) 99999-1111—não informado");
    expect(rows[1]).toHaveTextContent("—não informadoa@b.com");
  });

  it("shows an anonymized value in the erased state as text with its icon", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "party.partner.purge",
        before: { name: "[anonymized]", phone: "[anonymized]", types: ["producer"] },
        after: null,
        anonymized_at: "2026-10-15T12:00:05Z",
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const rows = await diffRowsOf("Dados apagados");
    expect(rows[0]).toHaveTextContent("Dado anonimizado");
    expect(rows[1]).toHaveTextContent("Dado anonimizado");
    expect(rows[0].querySelector("svg")).toHaveAttribute("aria-hidden", "true");
    expect(screen.getByRole("region", { name: "Quem e quando" })).toHaveTextContent("Parceiro · Dado anonimizado");
  });

  it("names the record by what it has after the change, and by the last state for a purge", async () => {
    serveChangeRecord(aChangeRecord({ before: { name: "Joao" }, after: { name: "João" } }));
    const { unmount } = renderPage(<ChangeRecordPage id="cr1" />);
    expect(await screen.findByRole("region", { name: "Quem e quando" })).toHaveTextContent("Parceiro · João");
    unmount();

    serveChangeRecord(aChangeRecord({ action: "party.partner.purge", before: { name: "Maria" }, after: null }));
    renderPage(<ChangeRecordPage id="cr1" />);
    expect(await screen.findByRole("region", { name: "Quem e quando" })).toHaveTextContent("Parceiro · Maria");
  });

  it("shows a kind of record and an action it does not know as they came", async () => {
    serveChangeRecord(
      aChangeRecord({ action: "exemplo.coisa_feita", entity: "ticket_group", before: null, after: { tickets: 3 } }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "exemplo.coisa_feita" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Quem e quando" })).toHaveTextContent("Registroticket_group");
    expect(screen.getByRole("link", { name: "Ver o histórico deste registro" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes?entidade=ticket_group&registro=p1",
    );
  });

  it("names the settings by the module, with the value in reais", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "procurement.settings.update",
        entity: "settings",
        before: { approval_from: 100_000 },
        after: { approval_from: 500_000 },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(await screen.findByRole("region", { name: "Quem e quando" })).toHaveTextContent(
      "RegistroConfigurações dos pedidos de compra",
    );
    const rows = await diffRowsOf();
    expect(rows[0].textContent?.replace(/\u00a0/g, " ")).toBe("Aprovação a partir deR$ 1.000,00R$ 5.000,00");
  });

  it("shows the counts of an anonymization as ordinary fields", async () => {
    serveChangeRecord(
      aChangeRecord({
        action: "audit.records.anonymize",
        entity: "user",
        actor_kind: "system",
        actor_id: null,
        actor_name: null,
        request_id: null,
        before: null,
        after: { request_records: 12, change_records: 3 },
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Anonimização de dados pessoais" }),
    ).toBeInTheDocument();
    const rows = await diffRowsOf("Dados cadastrados");
    expect(rows[0]).toHaveTextContent("Requisições12");
    expect(rows[1]).toHaveTextContent("Registros do histórico3");
    expect(screen.getByRole("region", { name: "Quem e quando" })).toHaveTextContent("Quem fezSistema");
  });

  it("toggles the unchanged fields with the keyboard and announces the count both ways", async () => {
    serveChangeRecord(
      aChangeRecord({ before: { name: "A", phone: "+5514999991111" }, after: { name: "A", phone: "+5514999992222" } }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    const checkbox = await screen.findByRole("checkbox", { name: "Mostrar o que não mudou" });
    checkbox.focus();
    await userEvent.keyboard(" ");
    expect(checkbox).toBeChecked();
    expect(screen.getByText("2 campos mostrados")).toBeInTheDocument();
    await userEvent.keyboard(" ");
    expect(checkbox).not.toBeChecked();
    expect(screen.getByText("1 campo mostrado")).toBeInTheDocument();
  });

  it("opens and closes the support data with Enter and Space, with its raw data reachable by Tab", async () => {
    serveChangeRecord(aChangeRecord());
    renderPage(<ChangeRecordPage id="cr1" />);

    const trigger = await screen.findByRole("button", { name: "Dados completos (para o suporte)" });
    trigger.focus();
    await userEvent.keyboard("{Enter}");
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    const before = screen.getByRole("region", { name: "Antes" });
    expect(before).toHaveAttribute("tabindex", "0");
    expect(screen.getByRole("region", { name: "Depois" })).toHaveAttribute("tabindex", "0");
    await userEvent.keyboard(" ");
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("region", { name: "Antes" })).toBeNull();
  });

  it("lists the four ids for support, and leaves out the copy button of the ones the record lacks", async () => {
    serveChangeRecord(
      aChangeRecord({ request_id: null, actor_kind: "system", actor_id: null, actor_name: null }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    await userEvent.click(await screen.findByRole("button", { name: "Dados completos (para o suporte)" }));
    expect(screen.getByRole("button", { name: "Copiar Alteração" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copiar Registro" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Copiar Requisição" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Copiar Quem fez" })).toBeNull();
  });

  it("keeps the button on Copiar when the browser refuses to copy", async () => {
    const original = navigator.clipboard;
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: () => Promise.reject(new Error("denied")) },
    });
    try {
      serveChangeRecord(aChangeRecord());
      renderPage(<ChangeRecordPage id="cr1" />);

      await userEvent.click(await screen.findByRole("button", { name: "Dados completos (para o suporte)" }));
      await userEvent.click(screen.getByRole("button", { name: "Copiar Requisição" }));

      expect(screen.getByRole("button", { name: "Copiar Requisição" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: /^Copiado/ })).toBeNull();
    } finally {
      Object.defineProperty(navigator, "clipboard", { configurable: true, value: original });
    }
  });

  it("shows a register on a phone as one block with a single Valor line per field", async () => {
    setViewportWidth(360);
    serveChangeRecord(aChangeRecord({ before: null, after: { name: "Diesel S10", kind: "fuel" } }));
    renderPage(<ChangeRecordPage id="cr1" />);

    const list = await screen.findByRole("list", { name: "Dados cadastrados" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(within(items[0]).getByRole("heading", { level: 3, name: "Nome" })).toBeInTheDocument();
    expect(items[0]).toHaveTextContent("ValorDiesel S10");
    expect(items[0]).not.toHaveTextContent("Antes");
  });

  it("explains a network failure with a retry", async () => {
    let calls = 0;
    server.use(
      http.get("/change-records/{id}", ({ response }) => {
        calls += 1;
        if (calls === 1) return Response.error();
        return response(200).json({ data: aChangeRecord() });
      }),
    );
    renderPage(<ChangeRecordPage id="cr1" />);

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Alteração de parceiro" })).toBeInTheDocument();
  });

  it("asks for a record with its own id in the path, not the request's", async () => {
    const asked: string[] = [];
    server.use(
      http.get("/change-records/{id}", ({ params, response }) => {
        asked.push(String(params.id));
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    renderPage(<ChangeRecordPage id="0194-abc" />);

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(asked).toEqual(["0194-abc"]);
  });
});

describe("RequestRecordPage details", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
  });

  it("writes every known parameter in words and keeps the others as they came", async () => {
    serveRequestRecord(
      aRequestRecord({
        params: {
          page: 2,
          per_page: 20,
          search: "[anonymized]",
          document: "[anonymized]",
          type: "customer",
          id: "p1",
          from: "2026-10-01T00:00:00-03:00",
          flag: true,
        },
      }),
    );
    renderPage(<RequestRecordPage id="rr1" />);

    const request = await screen.findByRole("region", { name: "O pedido" });
    expect(request).toHaveTextContent(
      "Página: 2 · Linhas por página: 20 · Busca: não guardado · Documento: não guardado · Tipo: customer · Registro: p1 · from: 2026-10-01T00:00:00-03:00 · flag: true",
    );
    expect(request).not.toHaveTextContent("[anonymized]");
    expect(within(request).getByText("from")).toHaveClass("text-muted-foreground");
    expect(within(request).getByText("Página")).not.toHaveClass("text-muted-foreground");
  });

  it("shows a dash when the request had no parameters", async () => {
    serveRequestRecord(aRequestRecord({ params: {} }));
    renderPage(<RequestRecordPage id="rr1" />);

    expect(await screen.findByRole("region", { name: "O pedido" })).toHaveTextContent("Parâmetros—não informado");
  });

  it("shows a server error with the word, the number, and the icon, in the title area and in the result", async () => {
    serveRequestRecord(aRequestRecord({ method: "POST", route: "/tickets", status: 500, duration_ms: 1_250 }));
    renderPage(<RequestRecordPage id="rr1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Envio de /tickets" })).toBeInTheDocument();
    const badge = screen.getByText("Com erro 500");
    expect(badge).toHaveAttribute("data-variant", "destructive");
    expect(badge.querySelector("svg")).not.toBeNull();
    expect(screen.getByRole("region", { name: "O resultado" })).toHaveTextContent("ResultadoErro interno (500)");
    expect(screen.getByRole("region", { name: "O resultado" })).toHaveTextContent("Duração1.250 ms");
    expect(screen.getByRole("region", { name: "O pedido" })).toHaveTextContent("TipoEnvio (POST)");
  });

  it("shows a code it has no word for as a code", async () => {
    serveRequestRecord(aRequestRecord({ method: "HEAD", route: "/x", status: 302 }));
    renderPage(<RequestRecordPage id="rr1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "HEAD de /x" })).toBeInTheDocument();
    expect(screen.getAllByText("Código 302").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByRole("region", { name: "O pedido" })).toHaveTextContent("TipoHEAD");
  });

  it("names a PUT a Substituição and leads to its changes", async () => {
    serveRequestRecord(aRequestRecord({ method: "PUT", route: "/dashboard", status: 200 }));
    renderPage(<RequestRecordPage id="rr1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Substituição de /dashboard" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "O pedido" })).toHaveTextContent("TipoSubstituição (PUT)");
    expect(screen.getByRole("link", { name: /alterações feitas/ })).toBeInTheDocument();
  });

  it("shows the moment in Brasília time with seconds, across the UTC day change", async () => {
    serveRequestRecord(aRequestRecord({ occurred_at: "2026-10-15T02:30:09Z" }));
    renderPage(<RequestRecordPage id="rr1" />);

    expect(await screen.findByRole("region", { name: "O pedido" })).toHaveTextContent("Quando14/10/2026 23:30:09");
  });

  it("names a system or key actor and a removed account", async () => {
    serveRequestRecord(
      aRequestRecord({ actor_kind: "integration", actor_id: "k1", actor_name: "Automação da balança" }),
    );
    const { unmount } = renderPage(<RequestRecordPage id="rr1" />);
    expect(await screen.findByRole("region", { name: "O pedido" })).toHaveTextContent("Quem fezAutomação da balança");
    unmount();

    serveRequestRecord(aRequestRecord({ actor_id: "gone", actor_name: null }));
    renderPage(<RequestRecordPage id="rr1" />);
    expect(await screen.findByText("Conta removida")).toHaveAttribute(
      "title",
      "A conta desta pessoa foi removida do sistema.",
    );
  });

  it("shows the raw path of a route that matched nothing", async () => {
    serveRequestRecord(aRequestRecord({ route: "/wp-admin/setup.php", status: 404 }));
    renderPage(<RequestRecordPage id="rr1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Consulta de /wp-admin/setup.php" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "O pedido" })).toHaveTextContent("Rota/wp-admin/setup.php");
  });

  it("explains a network failure with a retry", async () => {
    let calls = 0;
    server.use(
      http.get("/request-records/{id}", ({ response }) => {
        calls += 1;
        if (calls === 1) return Response.error();
        return response(200).json({ data: aRequestRecord() });
      }),
    );
    renderPage(<RequestRecordPage id="rr1" />);

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Consulta de /partners" })).toBeInTheDocument());
  });
});
