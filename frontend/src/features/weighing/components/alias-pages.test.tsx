import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aPartner, aProduct } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { location, resetNavigation, router, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aDiscountAlias, aParticipantAlias, aProductAlias, aScale } from "../test/factories";
import {
  lastQuery,
  renderPage,
  serveDiscountAliases,
  serveParticipantAliases,
  serveProductAliases,
  serveScales,
} from "../test/helpers";
import { CodesRedirect } from "./codes-redirect";
import { DiscountAliasesPage } from "./discount-aliases-page";
import { ParticipantAliasesPage } from "./participant-aliases-page";
import { ProductAliasesPage } from "./product-aliases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const marco = aParticipantAlias();
const pedro = aParticipantAlias({ id: "a41", partner_type: "driver", external_id: "41", name: "Pedro" });
const joao = aParticipantAlias({
  id: "a8",
  external_id: "8",
  name: "João da Silva",
  partner_id: "p1",
  partner_name: "João da Silva",
});
const unnamed = aParticipantAlias({ id: "a99", external_id: "99", name: null });

describe("ParticipantAliasesPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/balanca/codigos/participantes");
    serveScales([aScale(), aScale({ id: "s2", name: "Balança da filial" })]);
  });

  it("starts on the codes without a link and shows each link", async () => {
    const served = serveParticipantAliases([marco, pedro, joao, unnamed], 9);
    renderPage(<ParticipantAliasesPage />);

    const table = await screen.findByRole("table", { name: "Códigos de participantes da balança" });
    expect(lastQuery(served).get("linked")).toBe("false");
    expect(screen.getByText("9 códigos sem vínculo")).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Códigos da balança" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Participantes" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("combobox", { name: "Vínculo: Sem vínculo" })).toBeInTheDocument();
    expect(
      screen.getByText("Um produtor sem vínculo impede os tickets dele de entrar no estoque. Os outros papéis podem ficar sem vínculo."),
    ).toBeInTheDocument();
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("Marco");
    expect(rows[1]).toHaveTextContent("código 15");
    expect(rows[1]).toHaveTextContent("Produtor");
    expect(rows[1]).toHaveTextContent("Sem vínculo");
    expect(within(rows[1]).getByRole("button", { name: "Vincular o código 15, Marco" })).toBeInTheDocument();
    expect(within(rows[3]).getByRole("link", { name: "João da Silva" })).toHaveAttribute("href", "/parceiros/p1");
    expect(within(rows[3]).getByRole("button", { name: "Trocar vínculo do código 8, João da Silva" })).toBeInTheDocument();
    expect(rows[4]).toHaveTextContent("Código 99");
  });

  it("sends the filters and shows everything with Vínculo: Todos", async () => {
    const served = serveParticipantAliases([joao], 134);
    renderPage(<ParticipantAliasesPage />, {
      searchParams: "?vinculado=todos&papel=driver&balanca=s2&busca=marco",
    });

    await screen.findByRole("table");
    const query = lastQuery(served);
    expect(query.get("linked")).toBeNull();
    expect(query.get("partner_type")).toBe("driver");
    expect(query.get("scale_id")).toBe("s2");
    expect(query.get("search")).toBe("marco");
    expect(screen.getByText("134 códigos")).toBeInTheDocument();
  });

  it("explains the empty default view and offers all codes", async () => {
    const served = serveParticipantAliases([]);
    renderPage(<ParticipantAliasesPage />);

    expect(await screen.findByText("Nenhum código sem vínculo")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver todos os códigos" }));
    await waitFor(() => expect(lastQuery(served).get("linked")).toBeNull());
    expect(await screen.findByText("Nenhum participante ainda")).toBeInTheDocument();
  });

  it("links a driver to a partner, and only producers get the company's stock", async () => {
    serveParticipantAliases([pedro]);
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [aPartner({ id: "p7", name: "Pedro Transportes" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    const bodies: unknown[] = [];
    server.use(
      http.patch("/participant-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...pedro, partner_id: "p7", partner_name: "Pedro Transportes" } });
      }),
    );
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 41, Pedro" }));
    const dialog = await screen.findByRole("dialog", { name: "Vincular «Pedro»" });
    expect(dialog).toHaveTextContent("O vínculo vale para todos os tickets deste código, os de agora e os próximos.");
    expect(dialog).not.toHaveTextContent("Os que esperavam este vínculo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));
    expect(await within(dialog).findByText("Escolha o parceiro.")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parceiro" }));
    expect(screen.queryByRole("option", { name: "Estoque da companhia" })).not.toBeInTheDocument();
    await userEvent.click(await screen.findByRole("option", { name: /Pedro Transportes/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    await waitFor(() => expect(bodies).toEqual([{ partner_id: "p7" }]));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("undoes a link after the confirmation", async () => {
    serveParticipantAliases([joao]);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/participant-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...joao, partner_id: null, partner_name: null } });
      }),
    );
    renderPage(<ParticipantAliasesPage />, { searchParams: "?vinculado=true" });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de João da Silva (código 8)" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Desfazer vínculo" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer o vínculo de «João da Silva»?" });
    expect(dialog).toHaveTextContent("Os próximos tickets com este código esperam um novo vínculo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer vínculo" }));

    await waitFor(() => expect(bodies).toEqual([{ partner_id: null, own_stock: false }]));
  });

  it("only states the link for a member who may not change it", async () => {
    serveParticipantAliases([marco]);
    renderPage(<ParticipantAliasesPage />, { membership: restrictedTo("participant_alias:read", "ticket:read") });

    await screen.findByRole("table");
    expect(screen.queryByRole("button", { name: /Vincular/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ações de Marco (código 15)" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver tickets" })).toHaveAttribute(
      "href",
      `/balanca/tickets?participante=${marco.id}&periodo=todos`,
    );
    expect(screen.queryByRole("link", { name: "Produtos" })).not.toBeInTheDocument();
  });

  it("is forbidden without participant_alias:read", () => {
    renderPage(<ParticipantAliasesPage />, { membership: restrictedTo("product_alias:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});

describe("ProductAliasesPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/balanca/codigos/produtos");
    serveScales([aScale()]);
  });

  it("lists the product codes and links one to a product in kilograms only", async () => {
    const code = aProductAlias();
    serveProductAliases([code], 2);
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json({
          data: [
            aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" }),
            aProduct({ id: "p1", name: "Milho" }),
          ],
          meta: { page: 1, per_page: 20, total: 2 },
        }),
      ),
    );
    const bodies: unknown[] = [];
    server.use(
      http.patch("/product-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...code, product_id: "p1", product_name: "Milho" } });
      }),
    );
    renderPage(<ProductAliasesPage />);

    expect(await screen.findByText("2 códigos sem vínculo")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /Balança/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Vincular o código 3, MILHO EM GRAO" }));
    const dialog = await screen.findByRole("dialog", { name: "Vincular o produto «MILHO EM GRAO»" });
    expect(dialog).toHaveTextContent("A balança pesa em quilos: só dá para escolher produtos medidos em quilos.");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Produto" }));
    const diesel = await screen.findByRole("option", { name: /Diesel S10/ });
    expect(diesel).toHaveAttribute("aria-disabled", "true");
    expect(diesel).toHaveTextContent("Medido em litros: a balança pesa em quilos.");
    await userEvent.click(screen.getByRole("option", { name: /Milho/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    await waitFor(() => expect(bodies).toEqual([{ product_id: "p1" }]));
  });

  it("puts a product not in kilograms under the field", async () => {
    const code = aProductAlias({ product_id: "p0", product_name: "Soja" });
    serveProductAliases([code]);
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json({ data: [aProduct({ id: "p1", name: "Milho" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
      http.patch("/product-aliases/{id}", ({ response }) =>
        response(422).json({
          error: {
            code: "product_not_in_kilograms",
            message: "Só um produto medido em quilos pode ser vinculado, porque a balança pesa em quilos.",
            field: null,
          },
        }),
      ),
    );
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=true" });

    await userEvent.click(await screen.findByRole("button", { name: "Trocar vínculo do código 3, MILHO EM GRAO" }));
    const dialog = await screen.findByRole("dialog", { name: "Trocar o vínculo de «MILHO EM GRAO»" });
    expect(dialog).toHaveTextContent("Este código está vinculado a Soja. Os tickets que já estão no estoque continuam com o produto Soja.");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Novo produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /Milho/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar vínculo" }));

    expect(
      await within(dialog).findByText("Só um produto medido em quilos pode ser vinculado, porque a balança pesa em quilos."),
    ).toBeInTheDocument();
  });

  it("puts the two filters in the Filtros sheet on a phone", async () => {
    setViewportWidth(360);
    serveScales([aScale(), aScale({ id: "s2", name: "Balança da filial" })]);
    serveProductAliases([aProductAlias()]);
    renderPage(<ProductAliasesPage />);

    expect(await screen.findByRole("button", { name: "Filtros" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Vínculo: Sem vínculo" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Produto: Todos" })).not.toBeInTheDocument();
  });

  it("explains a scale with no product codes yet", async () => {
    serveProductAliases([]);
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=todos" });
    expect(await screen.findByText("Nenhum produto ainda")).toBeInTheDocument();
  });
});

describe("DiscountAliasesPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/balanca/codigos/descontos");
  });

  it("lists the discounts read-only, with a nameless code", async () => {
    serveScales([aScale(), aScale({ id: "s2", name: "Balança da filial" })]);
    const served = serveDiscountAliases([aDiscountAlias(), aDiscountAlias({ id: "d2", external_id: "2", name: null })]);
    renderPage(<DiscountAliasesPage />, { searchParams: "?balanca=s2" });

    const table = await screen.findByRole("table", { name: "Códigos de descontos da balança" });
    expect(table).toHaveTextContent("Umidade1Balança da matriz");
    expect(within(table).getByText("Código 2")).toHaveClass("text-muted-foreground");
    expect(lastQuery(served).get("scale_id")).toBe("s2");
    expect(screen.getByText("2 descontos")).toBeInTheDocument();
    expect(within(table).queryByRole("button")).not.toBeInTheDocument();
  });

  it("explains there is no discount yet", async () => {
    serveScales([aScale()]);
    serveDiscountAliases([]);
    renderPage(<DiscountAliasesPage />);
    expect(await screen.findByText("Nenhum desconto ainda")).toBeInTheDocument();
  });
});

describe("CodesRedirect", () => {
  beforeEach(() => resetNavigation());

  it("opens the first list the member may read", async () => {
    renderPage(<CodesRedirect />, { membership: restrictedTo("product_alias:read", "discount_alias:read") });
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/balanca/codigos/produtos"));
    expect(location.pathname).toBe("/");
  });

  it("is forbidden without any code permission", () => {
    renderPage(<CodesRedirect />, { membership: restrictedTo("ticket:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});
