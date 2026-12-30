import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aCompany, aPartner, aPartnerListItem, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { serveOpenItems } from "../test/partner-open-items";
import { PartnersPage } from "./partners-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const joao = aPartner({ id: "p1" });
const alfa = aPartner({
  id: "p2",
  name: "Transportes Alfa",
  document: "11222333000181",
  phone: "+551433332222",
  types: ["carrier", "grain_merchant"],
});

type Served = { queries: URLSearchParams[] };

function servePartners(
  pick: (query: URLSearchParams) => ReturnType<typeof aPartner>[] = () => [joao, alfa],
  total?: number,
): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/partners", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const rows = pick(query);
      return response(200).json({
        data: rows.map(aPartnerListItem),
        meta: { page: Number(query.get("page")), per_page: 20, total: total ?? rows.length },
      });
    }),
  );
  return served;
}

function renderPartners({
  company,
  membership,
  searchParams = "",
  onUrlUpdate,
}: {
  company?: ActiveCompany["company"];
  membership?: ActiveCompany["membership"];
  searchParams?: string;
  onUrlUpdate?: OnUrlUpdateFunction;
} = {}) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <PartnersPage />
    </NuqsTestingAdapter>,
    { ...(company ? { company } : {}), ...(membership ? { membership } : {}) },
  );
}

async function openActions(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações de ${name}` }));
  return screen.getByRole("menu");
}

describe("PartnersPage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("links the list of sócios only for who can see it", async () => {
    servePartners();
    const { unmount } = renderPartners();
    expect(await screen.findByRole("link", { name: "Posição dos sócios" })).toHaveAttribute(
      "href",
      "/financeiro/posicao-de-socios",
    );
    unmount();
    renderPartners({ membership: restrictedTo("partner:read") });
    expect(screen.queryByRole("link", { name: "Posição dos sócios" })).not.toBeInTheDocument();
  });

  it("shows a dash with the hidden text for a partner without phone", async () => {
    servePartners(() => [aPartner({ id: "p3", name: "Sem Fone", phone: null })], 1);
    renderPartners();
    const table = await screen.findByRole("table", { name: "Lista de parceiros" });
    const [, row] = within(table).getAllByRole("row");
    expect(within(row).getByText("Sem telefone")).toBeInTheDocument();
    expect(within(row).getByText("529.982.247-25")).toBeInTheDocument();
  });

  it("lists the partners with masked documents and phones and their types", async () => {
    const served = servePartners();
    renderPartners();

    expect(screen.getByRole("heading", { level: 1, name: "Parceiros" })).toBeInTheDocument();
    expect(screen.getByRole("search", { name: "Buscar parceiros" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Buscar parceiros" })).toHaveAttribute(
      "placeholder",
      "Buscar por nome, documento ou telefone",
    );
    expect(screen.getByRole("combobox", { name: "Tipo: Todos" })).toBeInTheDocument();
    expect(screen.getAllByTestId("loading-row")).toHaveLength(8);

    const table = await screen.findByRole("table", { name: "Lista de parceiros" });
    expect(screen.getByText("2 parceiros")).toBeInTheDocument();
    const [, first, second] = within(table).getAllByRole("row");
    expect(within(first).getByRole("link", { name: "João da Silva" })).toHaveAttribute(
      "href",
      "/parceiros/p1",
    );
    expect(within(first).getByText("529.982.247-25")).toBeInTheDocument();
    expect(within(first).getByText("(14) 99999-2222")).toBeInTheDocument();
    expect(within(first).getByText("Produtor")).toBeInTheDocument();
    expect(within(second).getByText("11.222.333/0001-81")).toBeInTheDocument();
    expect(within(second).getByText("(14) 3333-2222")).toBeInTheDocument();
    expect(within(second).getByText("Transportadora")).toBeInTheDocument();
    expect(within(second).getByText("Cerealista")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Novo parceiro" })).toHaveAttribute(
      "href",
      "/parceiros/novo",
    );
    expect(served.queries[0]?.toString()).toBe("page=1&per_page=20");
  });

  it("shows +N after the principal phone when a partner has more phones", async () => {
    const many = aPartner({
      id: "p3",
      name: "Maria",
      phone: "+5514999990000",
      phones: [
        { phone: "+5514999990000", label: null, is_main: true },
        { phone: "+551433330000", label: null, is_main: false },
        { phone: "+551433331111", label: null, is_main: false },
      ],
    });
    servePartners(() => [joao, many]);
    renderPartners();
    const table = await screen.findByRole("table", { name: "Lista de parceiros" });
    const [, first, second] = within(table).getAllByRole("row");
    expect(within(second).getByText("(14) 99999-0000")).toBeInTheDocument();
    expect(within(second).getByText("+2")).toBeInTheDocument();
    expect(within(second).getByText("e mais 2 telefones")).toBeInTheDocument();
    expect(within(first).queryByText(/^\+\d$/)).toBeNull();
  });

  it("reads the search, the type, and the page from the URL", async () => {
    const served = servePartners(() => [alfa], 21);
    renderPartners({ searchParams: "?busca=alfa&tipo=carrier&pagina=2" });

    await screen.findByRole("table", { name: "Lista de parceiros" });
    expect(served.queries[0]?.toString()).toBe("page=2&per_page=20&search=alfa&type=carrier");
    expect(screen.getByRole("textbox", { name: "Buscar parceiros" })).toHaveValue("alfa");
    expect(screen.getByRole("combobox", { name: "Tipo: Transportadora" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Limpar filtros" })).toBeInTheDocument();
  });

  it("searches as the clerk types, back on page 1, and announces the result", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = servePartners((query) => (query.get("search") ? [joao] : [joao, alfa]));
    renderPartners({ searchParams: "?pagina=3", onUrlUpdate });

    await screen.findByRole("table", { name: "Lista de parceiros" });
    await userEvent.type(screen.getByRole("textbox", { name: "Buscar parceiros" }), "joao");

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?busca=joao"));
    await waitFor(() => expect(served.queries.at(-1)?.get("search")).toBe("joao"));
    expect(served.queries.at(-1)?.get("page")).toBe("1");
    expect(await screen.findByText("1 parceiro encontrado")).toBeInTheDocument();
  });

  it("filters by type", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = servePartners((query) => (query.get("type") === "carrier" ? [alfa] : [joao, alfa]));
    renderPartners({ onUrlUpdate });

    await screen.findByRole("table", { name: "Lista de parceiros" });
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo: Todos" }));
    await userEvent.click(screen.getByRole("option", { name: "Transportadora" }));

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?tipo=carrier"));
    await waitFor(() => expect(served.queries.at(-1)?.get("type")).toBe("carrier"));
    expect(await screen.findByText("1 parceiro encontrado")).toBeInTheDocument();
  });

  it("invites to register the first partner, and only who may create sees the button", async () => {
    servePartners(() => []);
    const first = renderPartners();

    expect(await screen.findByRole("heading", { name: "Nenhum parceiro cadastrado" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cadastre quem negocia com a companhia: clientes, produtores, transportadoras e motoristas.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar parceiro" })).toHaveAttribute(
      "href",
      "/parceiros/novo",
    );
    first.unmount();

    renderPartners({ membership: restrictedTo("partner:read") });
    expect(await screen.findByRole("heading", { name: "Nenhum parceiro cadastrado" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar parceiro" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Novo parceiro" })).not.toBeInTheDocument();
  });

  it("says nothing was found for a search and clears the filters", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    servePartners((query) => (query.get("search") ? [] : [joao]));
    renderPartners({ searchParams: "?busca=zzz", onUrlUpdate });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    const clear = screen.getAllByRole("button", { name: "Limpar filtros" });
    await userEvent.click(clear[clear.length - 1]);

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""));
    expect(await screen.findByRole("link", { name: "João da Silva" })).toBeInTheDocument();
  });

  it("offers Ver to a reader and Editar with Remover to who may change", async () => {
    servePartners();
    const first = renderPartners({ membership: restrictedTo("partner:read") });

    const reader = await openActions("João da Silva");
    expect(within(reader).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver"]);
    await userEvent.keyboard("{Escape}");
    first.unmount();

    renderPartners({ membership: restrictedTo("partner:read", "partner:update", "partner:delete") });
    const editor = await openActions("João da Silva");
    expect(within(editor).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Editar",
      "Remover",
    ]);
  });

  it("leaves the withheld taxes out of the menu in a farm, which has none", async () => {
    servePartners();
    renderPartners({ company: aCompany({ kind: "farm" }) });

    const menu = await openActions("João da Silva");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Editar",
      "Contas para pagamento",
      "Remover",
    ]);
  });

  it("links the partner's payment accounts and withheld taxes to who may read them", async () => {
    servePartners();
    const first = renderPartners();

    const owner = await openActions("João da Silva");
    expect(within(owner).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Editar",
      "Contas para pagamento",
      "Impostos retidos",
      "Remover",
    ]);
    expect(within(owner).getByRole("menuitem", { name: "Contas para pagamento" })).toHaveAttribute(
      "href",
      "/parceiros/p1/contas-para-pagamento",
    );
    expect(within(owner).getByRole("menuitem", { name: "Impostos retidos" })).toHaveAttribute(
      "href",
      "/parceiros/p1/impostos-retidos",
    );
    await userEvent.keyboard("{Escape}");
    first.unmount();

    renderPartners({ membership: restrictedTo("partner:read", "partner_payment_account:read") });
    const reader = await openActions("João da Silva");
    expect(within(reader).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver",
      "Contas para pagamento",
    ]);
  });

  it("removes a partner after confirming and reads the list again", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    let gone = false;
    serveOpenItems({ contract: 1 });
    const served = servePartners(() => (gone ? [alfa] : [joao, alfa]));
    server.use(
      http.delete("/partners/{id}", ({ response }) => {
        gone = true;
        return response(200).json({ data: { ...joao, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    renderPartners();

    const menu = await openActions("João da Silva");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover o parceiro João da Silva?" });
    expect(dialog).toHaveAccessibleDescription(
      "Ele sai da lista de parceiros. Esta ação não pode ser desfeita.",
    );
    expect(await within(dialog).findByRole("link", { name: /^1 contrato de compra ou venda aberto/ })).toHaveAttribute(
      "href",
      "/comercial/contratos?parceiro=p1&safra=todas",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover mesmo assim" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Parceiro removido."));
    await waitFor(() => expect(screen.queryByRole("link", { name: "João da Silva" })).not.toBeInTheDocument());
    expect(served.queries.length).toBeGreaterThan(1);
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Parceiros" })).toHaveFocus(),
    );
  });

  it("shows a partner already gone in a toast and reads the list again", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveOpenItems();
    const served = servePartners();
    server.use(
      http.delete("/partners/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPartners();

    const menu = await openActions("Transportes Alfa");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const confirm = within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover" });
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);

    await waitFor(() => expect(error).toHaveBeenCalledWith("Registro não encontrado."));
    await waitFor(() => expect(served.queries.length).toBe(2));
  });

  it("shows the API's message with Tentar de novo when the list fails", async () => {
    let fail = true;
    server.use(
      http.get("/partners", ({ response }) =>
        fail
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [joao].map(aPartnerListItem), meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    renderPartners();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: "João da Silva" })).toBeInTheDocument();
  });

  it("shows the forbidden state on a 403, and without partner:read asks nothing", async () => {
    server.use(
      http.get("/partners", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const first = renderPartners({ membership: restrictedTo("partner:read") });
    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
    first.unmount();

    const served = servePartners();
    renderPartners({ membership: restrictedTo("member:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
  });

  it("shows the pager past 20 partners", async () => {
    servePartners(() => [joao, alfa], 134);
    renderPartners();

    expect(await screen.findByText("1–20 de 134")).toBeInTheDocument();
    expect(screen.getByText("134 parceiros")).toBeInTheDocument();
  });

  it("turns each partner into a list item on a phone", async () => {
    setViewportWidth(360);
    servePartners();
    renderPartners();

    const list = await screen.findByRole("list", { name: "Lista de parceiros" });
    const [, item] = within(list).getAllByRole("listitem");
    expect(within(item).getByRole("link", { name: "Transportes Alfa" })).toBeInTheDocument();
    expect(within(item).getByText("11.222.333/0001-81")).toBeInTheDocument();
    expect(within(item).getByText("Transportadora")).toBeInTheDocument();
    expect(within(item).getByRole("button", { name: "Ações de Transportes Alfa" })).toBeInTheDocument();
  });
});
