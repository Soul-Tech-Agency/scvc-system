import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aProduct, errorBody, aPartnerListItem } from "@/test/factories";
import { notify } from "@/lib/notify";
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
  serveTickets,
} from "../test/helpers";
import { CodesRedirect } from "./codes-redirect";
import { DiscountAliasesPage } from "./discount-aliases-page";
import { ParticipantAliasesPage } from "./participant-aliases-page";
import { ProductAliasesPage } from "./product-aliases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const magno = aParticipantAlias();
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
    const served = serveParticipantAliases([magno, pedro, joao, unnamed], 9);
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
    expect(rows[1]).toHaveTextContent("Magno");
    expect(rows[1]).toHaveTextContent("código 15");
    expect(rows[1]).toHaveTextContent("Produtor");
    expect(rows[1]).toHaveTextContent("Sem vínculo");
    expect(within(rows[1]).getByRole("button", { name: "Vincular o código 15, Magno" })).toBeInTheDocument();
    expect(within(rows[3]).getByRole("link", { name: "João da Silva" })).toHaveAttribute("href", "/parceiros/p1");
    expect(within(rows[3]).getByRole("button", { name: "Trocar vínculo do código 8, João da Silva" })).toBeInTheDocument();
    expect(rows[4]).toHaveTextContent("Código 99");
  });

  it("sends the filters and shows everything with Vínculo: Todos", async () => {
    const served = serveParticipantAliases([joao], 134);
    renderPage(<ParticipantAliasesPage />, {
      searchParams: "?vinculado=todos&papel=driver&balanca=s2&busca=magno",
    });

    await screen.findByRole("table");
    const query = lastQuery(served);
    expect(query.get("linked")).toBeNull();
    expect(query.get("partner_type")).toBe("driver");
    expect(query.get("scale_id")).toBe("s2");
    expect(query.get("search")).toBe("magno");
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
        response(200).json({ data: [aPartnerListItem({ id: "p7", name: "Pedro Transportes" })], meta: { page: 1, per_page: 20, total: 1 } }),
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
    const dialog = await screen.findByRole("dialog", { name: "Vincular “Pedro”" });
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
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer o vínculo de “João da Silva”?" });
    expect(dialog).toHaveTextContent("Os próximos tickets com este código esperam um novo vínculo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer vínculo" }));

    await waitFor(() => expect(bodies).toEqual([{ partner_id: null, own_stock: false }]));
  });

  it("only states the link for a member who may not change it", async () => {
    serveParticipantAliases([magno]);
    renderPage(<ParticipantAliasesPage />, { membership: restrictedTo("participant_alias:read", "ticket:read") });

    await screen.findByRole("table");
    expect(screen.queryByRole("button", { name: /Vincular/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ações de Magno (código 15)" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver tickets" })).toHaveAttribute(
      "href",
      `/balanca/tickets?participante=${magno.id}&periodo=todos`,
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
    const dialog = await screen.findByRole("dialog", { name: "Vincular o produto “MILHO EM GRAO”" });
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
    serveTickets(() => []);
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=true" });

    await userEvent.click(await screen.findByRole("button", { name: "Trocar vínculo do código 3, MILHO EM GRAO" }));
    const dialog = await screen.findByRole("dialog", { name: "Trocar o vínculo de “MILHO EM GRAO”" });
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
    expect(screen.queryByRole("combobox", { name: "Vínculo: Sem vínculo" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Produto: Todos" })).not.toBeInTheDocument();
  });

  it("keeps Vínculo in the sheet draft on a phone until Aplicar", async () => {
    setViewportWidth(360);
    serveScales([aScale()]);
    const served = serveProductAliases([aProductAlias()]);
    renderPage(<ProductAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    await userEvent.click(within(sheet).getByRole("combobox", { name: "Vínculo: Sem vínculo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Todos" }));

    expect(within(sheet).getByRole("combobox", { name: "Vínculo: Todos" })).toBeInTheDocument();
    expect(served.queries.every((query) => query.get("linked") === "false")).toBe(true);
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));

    await waitFor(() => expect(served.queries.at(-1)?.has("linked")).toBe(false));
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
    expect(served.queries.findLast((query) => query.get("per_page") === "20")?.get("scale_id")).toBe("s2");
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

describe("DiscountAliasesPage moisture mark", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/balanca/codigos/descontos");
  });

  function serveCodes(rows: ReturnType<typeof aDiscountAlias>[]) {
    server.use(
      http.get("/discount-aliases", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        const moisture = query.get("moisture");
        const shown = rows.filter((row) => moisture === null || String(row.moisture) === moisture);
        return response(200).json({ data: shown, meta: { page: 1, per_page: 20, total: shown.length } });
      }),
    );
  }

  function holdPatches() {
    const releases = new Map<string, () => void>();
    return {
      wait: (id: string) => new Promise<void>((resolve) => releases.set(id, resolve)),
      release: async (id: string) => {
        await waitFor(() => expect([...releases.keys()]).toContain(id));
        releases.get(id)?.();
      },
    };
  }

  it("marks a code as moisture, keeps it in the list and drops the notice", async () => {
    serveScales([aScale()]);
    const row = aDiscountAlias({ moisture: false });
    serveCodes([row]);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/discount-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        row.moisture = true;
        return response(200).json({ data: row });
      }),
    );
    const { container } = renderPage(<DiscountAliasesPage />);

    expect(await screen.findByText("Nenhum desconto está marcado como umidade.")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Sem isso, os contratos de serviço não conseguem calcular a secagem cobrada por ponto de umidade.");
    expect(await seriousAxeViolations(container)).toEqual([]);

    const toggle = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    expect(toggle).not.toBeChecked();
    await userEvent.click(toggle);

    await waitFor(() => expect(toggle).toBeChecked());
    expect(bodies).toEqual([{ moisture: true }]);
    expect(within(screen.getByRole("table")).getByText("Sim")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Nenhum desconto está marcado como umidade.")).not.toBeInTheDocument());
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("marks a code as impurity, and takes the switch back when the API refuses both marks", async () => {
    serveScales([aScale()]);
    const rows = [aDiscountAlias(), aDiscountAlias({ id: "d2", external_id: "2", name: "Impureza", moisture: false })];
    serveCodes(rows);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/discount-aliases/{id}", async ({ request, params, response }) => {
        bodies.push(await request.json());
        if (params.id !== "d2") {
          return response(422).json(errorBody("discount_mark_conflict", "Um desconto não pode ser umidade e impureza ao mesmo tempo."));
        }
        rows[1].impurity = true;
        return response(200).json({ data: rows[1] });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const error = vi.spyOn(notify, "error");
    renderPage(<DiscountAliasesPage />);

    const impurity = await screen.findByRole("switch", { name: "É impureza: Impureza (código 2)" });
    await userEvent.click(impurity);
    await waitFor(() => expect(success).toHaveBeenCalledWith("Desconto marcado como impureza."));
    expect(impurity).toBeChecked();
    const both = screen.getByRole("switch", { name: "É impureza: Umidade (código 1)" });
    await userEvent.click(both);
    await waitFor(() => expect(error).toHaveBeenCalledWith("Um desconto não pode ser umidade e impureza ao mesmo tempo."));
    expect(both).not.toBeChecked();
    expect(screen.getByRole("switch", { name: "É umidade: Umidade (código 1)" })).toBeChecked();
    expect(bodies).toEqual([{ impurity: true }, { impurity: true }]);
  });

  it("filters by impurity", async () => {
    serveScales([aScale()]);
    const served = serveDiscountAliases([aDiscountAlias()]);
    renderPage(<DiscountAliasesPage />, { searchParams: "?impureza=true" });
    await screen.findByRole("table");
    expect(lastQuery(served).get("impurity")).toBe("true");
  });

  it("filters by moisture", async () => {
    serveScales([aScale()]);
    const served = serveDiscountAliases([aDiscountAlias()]);
    renderPage(<DiscountAliasesPage />, { searchParams: "?umidade=false" });
    await screen.findByRole("table");
    expect(lastQuery(served).get("moisture")).toBe("false");
  });

  it("returns the switch and shows the message when the API refuses", async () => {
    serveScales([aScale()]);
    serveCodes([aDiscountAlias({ moisture: false })]);
    server.use(
      http.patch("/discount-aliases/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não pode marcar descontos.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<DiscountAliasesPage />);

    const toggle = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    await userEvent.click(toggle);
    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não pode marcar descontos."));
    expect(toggle).not.toBeChecked();
  });

  it("flips the switch at once, keeps focus on it and announces the success", async () => {
    serveScales([aScale()]);
    const row = aDiscountAlias({ moisture: false });
    serveCodes([row]);
    server.use(
      http.patch("/discount-aliases/{id}", async ({ response }) => {
        await delay(300);
        row.moisture = true;
        return response(200).json({ data: row });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<DiscountAliasesPage />);

    const toggle = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    toggle.focus();
    await userEvent.keyboard(" ");

    await waitFor(() => expect(toggle).toBeChecked());
    expect(toggle).toBeEnabled();
    expect(toggle).toHaveFocus();
    expect(success).not.toHaveBeenCalled();
    await waitFor(() => expect(success).toHaveBeenCalledWith("Desconto marcado como umidade."));
  });

  it("announces when the mark is removed", async () => {
    serveScales([aScale()]);
    const row = aDiscountAlias({ moisture: true });
    serveCodes([row]);
    server.use(
      http.patch("/discount-aliases/{id}", ({ response }) => {
        row.moisture = false;
        return response(200).json({ data: row });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<DiscountAliasesPage />);

    await userEvent.click(await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Desconto desmarcado."));
  });

  it("ignores a second toggle while the first is pending", async () => {
    serveScales([aScale()]);
    const row = aDiscountAlias({ moisture: false });
    serveCodes([row]);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/discount-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        await delay(300);
        row.moisture = true;
        return response(200).json({ data: row });
      }),
    );
    renderPage(<DiscountAliasesPage />);

    const toggle = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    await userEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(toggle);
    await waitFor(() => expect(toggle).toBeChecked());
    await delay(400);
    expect(bodies).toEqual([{ moisture: true }]);
    expect(toggle).not.toHaveAttribute("aria-disabled");
  });

  it("lets another row toggle while one is pending", async () => {
    serveScales([aScale()]);
    const rows = [aDiscountAlias({ moisture: false }), aDiscountAlias({ id: "d2", external_id: "2", name: "Impureza", moisture: false })];
    serveCodes(rows);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/discount-aliases/{id}", async ({ request, params, response }) => {
        bodies.push({ id: params.id, ...((await request.json()) as object) });
        await delay(300);
        const row = rows.find((item) => item.id === params.id) ?? rows[0];
        row.moisture = true;
        return response(200).json({ data: row });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<DiscountAliasesPage />);

    const first = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    const second = screen.getByRole("switch", { name: "É umidade: Impureza (código 2)" });
    first.focus();
    await userEvent.keyboard(" ");
    expect(first).toHaveFocus();
    expect(second).not.toHaveAttribute("aria-disabled");
    await userEvent.click(second);
    await waitFor(() => expect(second).toBeChecked());
    await waitFor(() => expect(success).toHaveBeenCalledTimes(2));
    expect(bodies).toEqual([
      { id: rows[0].id, moisture: true },
      { id: "d2", moisture: true },
    ]);
  });

  it("rolls back only the failed row when two rows toggle at once", async () => {
    serveScales([aScale()]);
    const rows = [aDiscountAlias({ moisture: false }), aDiscountAlias({ id: "d2", external_id: "2", name: "Impureza", moisture: false })];
    serveCodes(rows);
    const patches = holdPatches();
    server.use(
      http.patch("/discount-aliases/{id}", async ({ params, response }) => {
        await patches.wait(String(params.id));
        if (params.id === "d2") {
          return response(403).json(errorBody("forbidden", "Você não pode marcar descontos."));
        }
        rows[0].moisture = true;
        return response(200).json({ data: rows[0] });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const error = vi.spyOn(notify, "error");
    renderPage(<DiscountAliasesPage />);

    const first = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    const second = screen.getByRole("switch", { name: "É umidade: Impureza (código 2)" });
    await userEvent.click(first);
    await userEvent.click(second);
    expect(first).toBeChecked();
    expect(second).toBeChecked();
    await patches.release("d2");
    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não pode marcar descontos."));
    expect(second).not.toBeChecked();
    expect(second).not.toHaveAttribute("aria-disabled");
    expect(first).toBeChecked();
    expect(first).toHaveAttribute("aria-disabled", "true");
    await patches.release(rows[0].id);
    await waitFor(() => expect(success).toHaveBeenCalledWith("Desconto marcado como umidade."));
    expect(first).toBeChecked();
    expect(second).not.toBeChecked();
    await waitFor(() => expect(first).not.toHaveAttribute("aria-disabled"));
  });

  it("refetches the moisture-filtered list after a toggle", async () => {
    serveScales([aScale()]);
    const row = aDiscountAlias({ moisture: true });
    serveCodes([row]);
    server.use(
      http.patch("/discount-aliases/{id}", ({ response }) => {
        row.moisture = false;
        return response(200).json({ data: row });
      }),
    );
    renderPage(<DiscountAliasesPage />, { searchParams: "?umidade=true" });

    await userEvent.click(await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" }));
    await waitFor(() => expect(screen.queryByRole("switch", { name: "É umidade: Umidade (código 1)" })).not.toBeInTheDocument());
  });

  it("keeps a second row's toggle and refreshes the filtered list when both settle", async () => {
    serveScales([aScale()]);
    const rows = [aDiscountAlias({ moisture: false }), aDiscountAlias({ id: "d2", external_id: "2", name: "Impureza", moisture: false })];
    serveCodes(rows);
    const patches = holdPatches();
    server.use(
      http.patch("/discount-aliases/{id}", async ({ params, response }) => {
        const row = rows.find((item) => item.id === params.id) ?? rows[0];
        await patches.wait(row.id);
        row.moisture = true;
        return response(200).json({ data: row });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<DiscountAliasesPage />, { searchParams: "?umidade=false" });

    const first = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    const second = screen.getByRole("switch", { name: "É umidade: Impureza (código 2)" });
    await userEvent.click(first);
    await userEvent.click(second);
    await patches.release(rows[0].id);
    await waitFor(() => expect(success).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(first).not.toHaveAttribute("aria-disabled"));
    expect(second).toBeChecked();
    expect(second).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("switch", { name: "É umidade: Umidade (código 1)" })).toBeChecked();
    await patches.release("d2");
    await waitFor(() => expect(success).toHaveBeenCalledTimes(2));
    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
  });

  it("rolls back a failed row in the middle of a series and refreshes the filtered list only after the last one", async () => {
    serveScales([aScale()]);
    const rows = [
      aDiscountAlias({ moisture: false }),
      aDiscountAlias({ id: "d2", external_id: "2", name: "Impureza", moisture: false }),
      aDiscountAlias({ id: "d3", external_id: "3", name: "Quebra técnica", moisture: false }),
    ];
    let reads = 0;
    const patches = holdPatches();
    server.use(
      http.get("/discount-aliases", ({ request, response }) => {
        const moisture = new URL(request.url).searchParams.get("moisture");
        if (moisture === "false") reads += 1;
        const shown = rows.filter((row) => moisture === null || String(row.moisture) === moisture);
        return response(200).json({ data: shown, meta: { page: 1, per_page: 20, total: shown.length } });
      }),
      http.patch("/discount-aliases/{id}", async ({ params, response }) => {
        const row = rows.find((item) => item.id === params.id) ?? rows[0];
        await patches.wait(row.id);
        if (row.id === "d2") return response(409).json(errorBody("conflict", "Não foi possível marcar."));
        row.moisture = true;
        return response(200).json({ data: row });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const error = vi.spyOn(notify, "error");
    renderPage(<DiscountAliasesPage />, { searchParams: "?umidade=false" });

    const first = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    const second = screen.getByRole("switch", { name: "É umidade: Impureza (código 2)" });
    const third = screen.getByRole("switch", { name: "É umidade: Quebra técnica (código 3)" });
    const readsBefore = reads;
    await userEvent.click(first);
    await userEvent.click(second);
    await userEvent.click(third);
    expect(first).toBeChecked();
    expect(second).toBeChecked();
    expect(third).toBeChecked();
    await patches.release("d2");
    await waitFor(() => expect(error).toHaveBeenCalledWith("Não foi possível marcar."));
    expect(second).not.toBeChecked();
    expect(second).not.toHaveAttribute("aria-disabled");
    await patches.release("d3");
    await waitFor(() => expect(success).toHaveBeenCalledTimes(1));
    expect(third).toBeChecked();
    expect(third).not.toHaveAttribute("aria-disabled");
    expect(first).toBeChecked();
    expect(first).toHaveAttribute("aria-disabled", "true");
    expect(reads).toBe(readsBefore);
    await patches.release(rows[0].id);
    await waitFor(() => expect(success).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByRole("switch", { name: "É umidade: Umidade (código 1)" })).not.toBeInTheDocument());
    expect(screen.getByRole("switch", { name: "É umidade: Impureza (código 2)" })).not.toBeChecked();
    expect(screen.queryByRole("switch", { name: "É umidade: Quebra técnica (código 3)" })).not.toBeInTheDocument();
    expect(reads).toBe(readsBefore + 1);
  });

  it("rolls the switch back after the optimistic flip when the API refuses", async () => {
    serveScales([aScale()]);
    serveCodes([aDiscountAlias({ moisture: false })]);
    server.use(
      http.patch("/discount-aliases/{id}", async ({ response }) => {
        await delay(300);
        return response(403).json(errorBody("forbidden", "Você não pode marcar descontos."));
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<DiscountAliasesPage />);

    const toggle = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    await userEvent.click(toggle);
    await waitFor(() => expect(toggle).toBeChecked());
    await waitFor(() => expect(toggle).not.toBeChecked());
    expect(success).not.toHaveBeenCalled();
  });

  it("shows the connection message when the network fails", async () => {
    serveScales([aScale()]);
    serveCodes([aDiscountAlias({ moisture: false })]);
    const { http: raw, HttpResponse } = await import("msw");
    const { API_URL } = await import("@/test/msw/http");
    server.use(raw.patch(`${API_URL}/discount-aliases/:id`, () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderPage(<DiscountAliasesPage />);

    const toggle = await screen.findByRole("switch", { name: "É umidade: Umidade (código 1)" });
    await userEvent.click(toggle);
    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(toggle).not.toBeChecked();
  });

  it("filters by ?umidade=true", async () => {
    serveScales([aScale()]);
    const served = serveDiscountAliases([aDiscountAlias({ moisture: true })]);
    renderPage(<DiscountAliasesPage />, { searchParams: "?umidade=true" });
    await screen.findByRole("table");
    expect(lastQuery(served).get("moisture")).toBe("true");
  });

  it("names an unnamed code as Código N in the switch", async () => {
    serveScales([aScale()]);
    serveCodes([aDiscountAlias({ name: null, external_id: "7" })]);
    renderPage(<DiscountAliasesPage />);
    expect(await screen.findByRole("switch", { name: "É umidade: Código 7 (código 7)" })).toBeInTheDocument();
  });

  it("shows no notice when there are no codes", async () => {
    serveScales([aScale()]);
    serveCodes([]);
    renderPage(<DiscountAliasesPage />);
    expect(await screen.findByText("Nenhum desconto ainda")).toBeInTheDocument();
    expect(screen.queryByText("Nenhum desconto está marcado como umidade.")).not.toBeInTheDocument();
  });

  it("shows no notice when the list fails", async () => {
    serveScales([aScale()]);
    server.use(
      http.get("/discount-aliases", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))),
    );
    renderPage(<DiscountAliasesPage />);
    expect(await screen.findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(screen.queryByText("Nenhum desconto está marcado como umidade.")).not.toBeInTheDocument();
  });

  it("puts the notice between the description and the section navigation", async () => {
    serveScales([aScale()]);
    serveCodes([aDiscountAlias({ moisture: false })]);
    renderPage(<DiscountAliasesPage />);
    const notice = await screen.findByText("Nenhum desconto está marcado como umidade.");
    const nav = screen.getByRole("navigation", { name: "Códigos da balança" });
    expect(notice.compareDocumentPosition(nav) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("shows only Sim or Não, and asks for an owner, without discount_alias:update", async () => {
    serveScales([aScale()]);
    serveCodes([aDiscountAlias({ moisture: false })]);
    renderPage(<DiscountAliasesPage />, { membership: restrictedTo("discount_alias:read") });

    const table = await screen.findByRole("table");
    expect(within(table).getAllByText("Não")).toHaveLength(2);
    expect(screen.queryByRole("switch")).not.toBeInTheDocument();
    expect(await screen.findByRole("status")).toHaveTextContent("Peça a um dono da companhia");
  });

  it("puts the switch on the last line of a phone row", async () => {
    setViewportWidth(360);
    serveScales([aScale()]);
    serveCodes([aDiscountAlias({ moisture: true })]);
    renderPage(<DiscountAliasesPage />);
    const list = await screen.findByRole("list", { name: "Códigos de descontos da balança" });
    expect(within(list).getByText("É umidade")).toBeInTheDocument();
    expect(within(list).getByRole("switch", { name: "É umidade: Umidade (código 1)" })).toBeChecked();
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
