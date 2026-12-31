import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody, aPartnerListItem } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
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
import { DiscountAliasesPage } from "./discount-aliases-page";
import { ParticipantAliasesPage } from "./participant-aliases-page";
import { ProductAliasesPage } from "./product-aliases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const magno = aParticipantAlias();
const joao = aParticipantAlias({
  id: "a8",
  external_id: "8",
  name: "João da Silva",
  partner_id: "p1",
  partner_name: "João da Silva",
});
const own = aParticipantAlias({ id: "a9", external_id: "9", name: "Casa", own_stock: true });
const gone = aParticipantAlias({ id: "a10", external_id: "10", name: "Antigo", partner_id: "px", partner_name: null });
const driver = aParticipantAlias({
  id: "a41",
  partner_type: "driver",
  external_id: "41",
  name: "Pedro",
  partner_id: "p7",
  partner_name: "Pedro Transportes",
});
const two = [aScale(), aScale({ id: "s2", name: "Balança da filial" })];

function urlUpdates() {
  return vi.fn<OnUrlUpdateFunction>();
}

function lastUrl(spy: ReturnType<typeof urlUpdates>): URLSearchParams {
  const call = spy.mock.calls.at(-1);
  if (!call) throw new Error("The URL was not updated");
  return call[0].searchParams;
}

describe("ParticipantAliasesPage states", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/balanca/codigos/participantes");
    serveScales(two);
    vi.restoreAllMocks();
  });

  it("describes the page and counts one code in the singular", async () => {
    serveParticipantAliases([magno], 1);
    renderPage(<ParticipantAliasesPage />);

    expect(await screen.findByText("1 código sem vínculo")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cada pessoa ou empresa cadastrada na balança tem um código. Vincule cada código ao parceiro do sistema. A mesma pessoa com dois códigos (Magno e Magno Antonio) tem dois vínculos para o mesmo parceiro.",
      ),
    ).toBeInTheDocument();
  });

  it("links the tabs of the group to the three lists", async () => {
    serveParticipantAliases([magno]);
    renderPage(<ParticipantAliasesPage />);

    const nav = await screen.findByRole("navigation", { name: "Códigos da balança" });
    expect(within(nav).getByRole("link", { name: "Participantes" })).toHaveAttribute("href", "/balanca/codigos/participantes");
    expect(within(nav).getByRole("link", { name: "Produtos" })).toHaveAttribute("href", "/balanca/codigos/produtos");
    expect(within(nav).getByRole("link", { name: "Descontos" })).toHaveAttribute("href", "/balanca/codigos/descontos");
  });

  it("offers the roles in the order of the spec and sends the one chosen", async () => {
    const served = serveParticipantAliases([magno]);
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("combobox", { name: "Papel: Todos" }));
    expect(
      within(await screen.findByRole("listbox")).getAllByRole("option").map((option) => option.textContent),
    ).toEqual(["Todos", "Produtor", "Cliente", "Transportadora", "Cerealista", "Motorista"]);
    await userEvent.click(screen.getByRole("option", { name: "Cerealista" }));
    await waitFor(() => expect(lastQuery(served).get("partner_type")).toBe("grain_merchant"));
  });

  it("offers the three link views, showing the default in the closed control", async () => {
    serveParticipantAliases([magno]);
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("combobox", { name: "Vínculo: Sem vínculo" }));
    expect(
      within(await screen.findByRole("listbox")).getAllByRole("option").map((option) => option.textContent),
    ).toEqual(["Sem vínculo", "Só vinculados", "Todos"]);
  });

  it("sets the view to 'Só vinculados' when a partner is chosen while 'Sem vínculo' is on, and the person can change it back", async () => {
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [aPartnerListItem({ id: "p7", name: "Pedro Transportes" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    const served = serveParticipantAliases([joao]);
    const spy = urlUpdates();
    renderPage(<ParticipantAliasesPage />, { onUrlUpdate: spy });

    await userEvent.click(await screen.findByRole("combobox", { name: "Parceiro: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: /Pedro Transportes/ }));

    await waitFor(() => expect(lastQuery(served).get("partner_id")).toBe("p7"));
    expect(lastQuery(served).get("linked")).toBe("true");
    expect(lastUrl(spy).get("vinculado")).toBe("true");
    expect(screen.getByRole("combobox", { name: "Vínculo: Só vinculados" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Vínculo: Só vinculados" }));
    await userEvent.click(await screen.findByRole("option", { name: "Todos" }));
    await waitFor(() => expect(lastQuery(served).get("linked")).toBeNull());
    expect(lastQuery(served).get("partner_id")).toBe("p7");
  });

  it("puts the default back with 'Limpar filtros' and goes to page 1", async () => {
    const served = serveParticipantAliases([magno], 60);
    renderPage(<ParticipantAliasesPage />, { searchParams: "?vinculado=todos&papel=driver&busca=ma&pagina=2" });

    await screen.findByRole("table");
    expect(lastQuery(served).get("page")).toBe("2");
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));

    await waitFor(() => expect(lastQuery(served).get("linked")).toBe("false"));
    expect(lastQuery(served).get("partner_type")).toBeNull();
    expect(lastQuery(served).get("search")).toBeNull();
    expect(lastQuery(served).get("page")).toBe("1");
    expect(screen.getByRole("combobox", { name: "Vínculo: Sem vínculo" })).toBeInTheDocument();
  });

  it("goes back to page 1 when a filter changes", async () => {
    const served = serveParticipantAliases([magno], 60);
    renderPage(<ParticipantAliasesPage />, { searchParams: "?pagina=3" });

    await screen.findByRole("table");
    await userEvent.click(screen.getByRole("combobox", { name: "Papel: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Produtor" }));
    await waitFor(() => expect(lastQuery(served).get("partner_type")).toBe("producer"));
    expect(lastQuery(served).get("page")).toBe("1");
  });

  it("searches by the name on the scale 300 ms after the last key, with the placeholder and label of the spec", async () => {
    const served = serveParticipantAliases([magno]);
    renderPage(<ParticipantAliasesPage />);

    await screen.findByRole("table");
    const box = screen.getByRole("textbox", { name: "Buscar participantes" });
    expect(box).toHaveAttribute("placeholder", "Buscar pelo nome ou código na balança");
    await userEvent.type(box, "magno antonio");
    await waitFor(() => expect(lastQuery(served).get("search")).toBe("magno antonio"), { timeout: 3_000 });
  });

  it("shows the scale filter only with two or more scales and the right to read them", async () => {
    serveParticipantAliases([magno]);
    const first = renderPage(<ParticipantAliasesPage />);
    expect(await screen.findByRole("combobox", { name: "Balança: Todas" })).toBeInTheDocument();
    first.unmount();

    serveScales([aScale()]);
    serveParticipantAliases([magno]);
    const second = renderPage(<ParticipantAliasesPage />);
    await screen.findByRole("table");
    expect(screen.queryByRole("combobox", { name: /Balança/ })).not.toBeInTheDocument();
    second.unmount();

    serveScales(two);
    serveParticipantAliases([magno]);
    renderPage(<ParticipantAliasesPage />, { membership: restrictedTo("participant_alias:read") });
    await screen.findByRole("table");
    expect(screen.queryByRole("combobox", { name: /Balança/ })).not.toBeInTheDocument();
  });

  it("replaces the partner picker with the sentence of the spec without partner:read", async () => {
    serveParticipantAliases([magno]);
    renderPage(<ParticipantAliasesPage />, { membership: restrictedTo("participant_alias:read") });

    await screen.findByRole("table");
    expect(screen.getByText("Você não tem permissão para ver os parceiros.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Papel: Todos" })).toBeInTheDocument();
  });

  it("states each kind of link: partner, own stock, removed partner, and none", async () => {
    serveParticipantAliases([joao, own, gone, driver, magno]);
    renderPage(<ParticipantAliasesPage />, { searchParams: "?vinculado=todos" });

    const rows = within(await screen.findByRole("table")).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "João da Silva" })).toHaveAttribute("href", "/parceiros/p1");
    expect(within(rows[1]).getByRole("button", { name: "Trocar vínculo do código 8, João da Silva" })).toBeInTheDocument();
    expect(rows[2]).toHaveTextContent("Estoque da companhia");
    expect(within(rows[2]).getByRole("button", { name: /Trocar vínculo/ })).toBeInTheDocument();
    expect(rows[3]).toHaveTextContent("Parceiro removido");
    expect(within(rows[3]).queryByRole("link")).not.toBeInTheDocument();
    expect(rows[4]).toHaveTextContent("Motorista");
    expect(rows[5]).toHaveTextContent("Sem vínculo");
    expect(within(rows[5]).getByRole("button", { name: "Vincular o código 15, Magno" })).toBeInTheDocument();
  });

  it("shows partner names as plain text without partner:read", async () => {
    serveParticipantAliases([joao]);
    renderPage(<ParticipantAliasesPage />, {
      searchParams: "?vinculado=todos",
      membership: restrictedTo("participant_alias:read", "participant_alias:update"),
    });

    const row = within(await screen.findByRole("table")).getAllByRole("row")[1];
    expect(row).toHaveTextContent("João da Silva");
    expect(within(row).queryByRole("link")).not.toBeInTheDocument();
  });

  it("offers, in the row menu, the link or the change, the undo only on a linked code, and the audit", async () => {
    serveParticipantAliases([magno, joao]);
    renderPage(<ParticipantAliasesPage />, { searchParams: "?vinculado=todos" });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Magno (código 15)" }));
    const unlinked = await screen.findByRole("menu");
    expect(within(unlinked).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Vincular",
      "Ver tickets",
      "Ver histórico",
    ]);
    expect(within(unlinked).getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=participant_alias&registro=${magno.id}`,
    );
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações de João da Silva (código 8)" }));
    const linked = await screen.findByRole("menu");
    expect(within(linked).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Trocar vínculo",
      "Desfazer vínculo",
      "Ver tickets",
      "Ver histórico",
    ]);
  });

  it("names the menu of a code the scale sent without a name by its code", async () => {
    serveParticipantAliases([aParticipantAlias({ id: "a99", external_id: "99", name: null })]);
    renderPage(<ParticipantAliasesPage />);

    expect(await screen.findByRole("button", { name: "Ações do código 99" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Vincular o código 99" })).toBeInTheDocument();
  });

  it("opens the dialog of an unnamed code with the code in the title", async () => {
    serveParticipantAliases([aParticipantAlias({ id: "a99", external_id: "99", name: null })]);
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 99" }));
    const dialog = await screen.findByRole("dialog", { name: "Vincular o código 99" });
    expect(within(dialog).getByText("Na balança").closest("div")).toHaveTextContent("Código 99");
  });

  it("explains the unlink of a code that is not a producer with the partner's name, and toasts", async () => {
    serveParticipantAliases([driver]);
    const success = vi.spyOn(notify, "success");
    server.use(
      http.patch("/participant-aliases/{id}", ({ response }) =>
        response(200).json({ data: { ...driver, partner_id: null, partner_name: null } }),
      ),
    );
    renderPage(<ParticipantAliasesPage />, { searchParams: "?vinculado=true" });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Pedro (código 41)" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Desfazer vínculo" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer o vínculo de «Pedro»?" });
    expect(dialog).toHaveTextContent(
      "Os tickets deste código deixam de aparecer quando você filtra por Pedro Transportes.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer vínculo" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Vínculo desfeito."));
  });

  it("sends the focus to the heading after an unlink makes the row leave the list", async () => {
    serveParticipantAliases([joao]);
    server.use(
      http.patch("/participant-aliases/{id}", ({ response }) =>
        response(200).json({ data: { ...joao, partner_id: null, partner_name: null } }),
      ),
    );
    renderPage(<ParticipantAliasesPage />, { searchParams: "?vinculado=true" });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de João da Silva (código 8)" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Desfazer vínculo" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desfazer vínculo" }));

    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Participantes da balança" })).toHaveFocus());
  });

  it("links a producer to the company's own stock and toasts 'Código vinculado.'", async () => {
    serveParticipantAliases([magno]);
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    server.use(
      http.get("/partners", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
      http.patch("/participant-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...magno, own_stock: true } });
      }),
    );
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 15, Magno" }));
    const dialog = await screen.findByRole("dialog", { name: "Vincular «Magno»" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: "Estoque da companhia" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    await waitFor(() => expect(bodies).toEqual([{ own_stock: true }]));
    expect(success).toHaveBeenCalledWith("Código vinculado.");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("toasts 'Vínculo trocado.' when a linked code is changed, and sends the new partner only", async () => {
    serveTickets(() => []);
    serveParticipantAliases([own]);
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [aPartnerListItem({ id: "p7", name: "Pedro Transportes" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
      http.patch("/participant-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...own, own_stock: false, partner_id: "p7", partner_name: "Pedro Transportes" } });
      }),
    );
    renderPage(<ParticipantAliasesPage />, { searchParams: "?vinculado=todos" });

    await userEvent.click(await screen.findByRole("button", { name: /Trocar vínculo do código 9/ }));
    const dialog = await screen.findByRole("dialog", { name: "Trocar o vínculo de «Casa»" });
    expect(dialog).toHaveTextContent(
      "Este código está vinculado ao estoque da companhia. Os tickets que já estão no estoque continuam com o estoque da companhia como dono.",
    );
    expect(within(dialog).getByText("Vinculado a").closest("div")).toHaveTextContent("Estoque da companhia");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Novo parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: /Pedro Transportes/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar vínculo" }));

    await waitFor(() => expect(bodies).toEqual([{ partner_id: "p7" }]));
    expect(success).toHaveBeenCalledWith("Vínculo trocado.");
  });

  it("shows 'Vinculando…' and disables the dialog while the link is saved", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveParticipantAliases([magno]);
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [aPartnerListItem({ id: "p7", name: "Pedro Transportes" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
      http.patch("/participant-aliases/{id}", async ({ response }) => {
        await hold;
        return response(200).json({ data: { ...magno, partner_id: "p7", partner_name: "Pedro Transportes" } });
      }),
    );
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 15, Magno" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: /Pedro Transportes/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    expect(await within(dialog).findByRole("button", { name: "Vinculando…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    release();
  });

  it("shows a network failure inside the link dialog and keeps the choice", async () => {
    serveParticipantAliases([magno]);
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [aPartnerListItem({ id: "p7", name: "Pedro Transportes" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    const { http: raw, HttpResponse } = await import("msw");
    const { API_URL } = await import("@/test/msw/http");
    server.use(raw.patch(`${API_URL}/participant-aliases/:id`, () => HttpResponse.error()));
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 15, Magno" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: /Pedro Transportes/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    expect(
      await within(dialog).findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("combobox", { name: "Parceiro" })).toHaveTextContent("Pedro Transportes");
  });

  it("shows a 403 inside the link dialog with the API's message", async () => {
    serveParticipantAliases([magno]);
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [aPartnerListItem({ id: "p7", name: "Pedro Transportes" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
      http.patch("/participant-aliases/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 15, Magno" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: /Pedro Transportes/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    expect(await within(dialog).findByText("Você não tem permissão para esta ação.")).toBeInTheDocument();
  });

  it("closes the dialog without a question on Cancelar and on Escape", async () => {
    serveParticipantAliases([magno]);
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 15, Magno" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Vincular o código 15, Magno" })).toHaveFocus();

    await userEvent.click(screen.getByRole("button", { name: "Vincular o código 15, Magno" }));
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("starts the dialog's focus on the picker", async () => {
    serveParticipantAliases([magno]);
    renderPage(<ParticipantAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 15, Magno" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Parceiro" })).toHaveFocus());
  });

  it("explains an empty filtered list and clears the filters", async () => {
    const served = serveParticipantAliases([]);
    renderPage(<ParticipantAliasesPage />, { searchParams: "?busca=zzz" });

    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
    expect(
      screen.getByText("Nenhum código corresponde à busca ou aos filtros escolhidos. Confira o que você digitou ou limpe os filtros."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" }).at(-1) as HTMLElement);
    await waitFor(() => expect(lastQuery(served).get("search")).toBeNull());
  });

  it("explains an empty 'Só vinculados' view as filtered, not as 'no code at all'", async () => {
    serveParticipantAliases([]);
    renderPage(<ParticipantAliasesPage />, { searchParams: "?vinculado=true" });

    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
    expect(screen.queryByText("Nenhum participante ainda")).not.toBeInTheDocument();
  });

  it("explains an account with no code at all", async () => {
    serveParticipantAliases([]);
    renderPage(<ParticipantAliasesPage />, { searchParams: "?vinculado=todos" });

    expect(await screen.findByText("Nenhum participante ainda")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Os participantes aparecem aqui quando chega o primeiro ticket que os usa. Só a balança cria os códigos; aqui você vincula cada um a um parceiro.",
      ),
    ).toBeInTheDocument();
  });

  it("shows the API's message with a retry, and the forbidden state on a 403", async () => {
    let attempt = 0;
    server.use(
      http.get("/participant-aliases", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [magno], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    const first = renderPage(<ParticipantAliasesPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table")).toBeInTheDocument();
    first.unmount();

    server.use(
      http.get("/participant-aliases", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ParticipantAliasesPage />);
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("shows the pager only past 20 rows", async () => {
    serveParticipantAliases([magno], 21);
    const first = renderPage(<ParticipantAliasesPage />);
    expect(await screen.findByText("1–20 de 21")).toBeInTheDocument();
    first.unmount();

    serveParticipantAliases([magno], 5);
    renderPage(<ParticipantAliasesPage />);
    await screen.findByRole("table");
    expect(screen.queryByText(/de 5$/)).not.toBeInTheDocument();
  });

  it("announces how many codes were found after a filter changes", async () => {
    serveParticipantAliases([magno], 21);
    renderPage(<ParticipantAliasesPage />, { searchParams: "?papel=driver" });

    await screen.findByRole("table");
    await waitFor(() => expect(screen.getByText("21 códigos encontrados")).toBeInTheDocument());
    expect(screen.getByText("21 códigos encontrados")).toHaveAttribute("aria-live", "polite");
  });

  it("shows the skeleton rows while the first load runs", async () => {
    server.use(
      http.get("/participant-aliases", async ({ response }) => {
        await delay(300);
        return response(200).json({ data: [magno], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<ParticipantAliasesPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Participantes da balança" })).toBeInTheDocument();
    expect(screen.getAllByTestId("loading-row")).toHaveLength(8);
    await screen.findByRole("table");
  });

  describe("on a phone", () => {
    beforeEach(() => setViewportWidth(360));

    it("shows each code as a list item: name and role, code and scale, link, and a full-width button", async () => {
      serveParticipantAliases([magno]);
      renderPage(<ParticipantAliasesPage />);

      const list = await screen.findByRole("list", { name: "Códigos de participantes da balança" });
      const item = within(list).getAllByRole("listitem")[0];
      expect(item).toHaveTextContent("Magno");
      expect(item).toHaveTextContent("Produtor");
      expect(item).toHaveTextContent("código 15 · Balança da matriz");
      expect(item).toHaveTextContent("Sem vínculo");
      expect(within(item).getByRole("button", { name: "Vincular o código 15, Magno" })).toHaveClass("max-md:w-full");
      expect(within(item).getByRole("button", { name: "Ações de Magno (código 15)" })).toBeInTheDocument();
    });

    it("keeps only the search inline and the filters in the sheet", async () => {
      serveParticipantAliases([magno]);
      renderPage(<ParticipantAliasesPage />, { searchParams: "?papel=driver" });

      await screen.findByRole("list", { name: "Códigos de participantes da balança" });
      expect(screen.getByRole("textbox", { name: "Buscar participantes" })).toBeInTheDocument();
      expect(screen.queryByRole("combobox", { name: "Vínculo: Sem vínculo" })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Filtros (1)" })).toBeInTheDocument();
      expect(screen.queryByRole("combobox", { name: "Papel: Motorista" })).not.toBeInTheDocument();
    });
  });
});

describe("ProductAliasesPage states", () => {
  const soja = aProductAlias({ id: "pa1", name: "SOJA", external_id: "1", product_id: "p9", product_name: "Soja" });
  const milho = aProductAlias();
  const removed = aProductAlias({ id: "pa5", name: "ANTIGO", external_id: "5", product_id: "px", product_name: null });

  beforeEach(() => {
    resetNavigation();
    setLocation("/balanca/codigos/produtos");
    serveScales(two);
    vi.restoreAllMocks();
  });

  it("describes the page, counts, and offers the filters of the spec", async () => {
    serveProductAliases([milho], 2);
    renderPage(<ProductAliasesPage />);

    expect(await screen.findByText("2 códigos sem vínculo")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cada produto cadastrado na balança tem um código. Vincule cada código ao produto do estoque. Dois códigos do mesmo produto são dois vínculos para o mesmo produto.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Buscar produtos" })).toHaveAttribute("placeholder", "Buscar pelo nome ou código na balança");
    expect(screen.getByRole("combobox", { name: "Vínculo: Sem vínculo" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Balança: Todas" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Produto: Todos" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Códigos da balança" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Produtos" })).toHaveAttribute("aria-current", "page");
  });

  it("states each kind of link and has no line with the category or the unit", async () => {
    serveProductAliases([soja, removed, milho]);
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=todos" });

    const rows = within(await screen.findByRole("table")).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Soja" })).toHaveAttribute("href", "/estoque/produtos/p9");
    expect(within(rows[1]).getByRole("button", { name: "Trocar vínculo do código 1, SOJA" })).toBeInTheDocument();
    expect(rows[1]).not.toHaveTextContent(/Grão|kg/);
    expect(rows[2]).toHaveTextContent("Produto removido");
    expect(within(rows[2]).queryByRole("link")).not.toBeInTheDocument();
    expect(rows[3]).toHaveTextContent("Sem vínculo");
  });

  it("shows product names as plain text without product:read", async () => {
    serveProductAliases([soja]);
    renderPage(<ProductAliasesPage />, {
      searchParams: "?vinculado=todos",
      membership: restrictedTo("product_alias:read", "product_alias:update"),
    });

    const row = within(await screen.findByRole("table")).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Soja");
    expect(within(row).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.getByText("Você não tem permissão para ver os produtos.")).toBeInTheDocument();
  });

  it("sets 'Vinculados a produto' when a product is chosen and sends the product", async () => {
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json({ data: [aProduct({ id: "p1", name: "Milho" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    const served = serveProductAliases([soja]);
    renderPage(<ProductAliasesPage />);

    await userEvent.click(await screen.findByRole("combobox", { name: "Produto: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: /Milho/ }));

    await waitFor(() => expect(lastQuery(served).get("product_id")).toBe("p1"));
    expect(lastQuery(served).get("linked")).toBe("true");
    expect(lastQuery(served).get("no_stock")).toBe("false");
  });

  it.each([
    ["sem-estoque", "Vínculo: Não vão ao estoque", "true", "Vinculados a produto"],
    ["todos", "Vínculo: Todos", null, "Todos"],
  ])("with ?vinculado=%s, choosing a product %s the view", async (view, comboName, linked, label) => {
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json({ data: [aProduct({ id: "p1", name: "Milho" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    const served = serveProductAliases([soja]);
    renderPage(<ProductAliasesPage />, { searchParams: `?vinculado=${view}` });

    expect(await screen.findByRole("combobox", { name: comboName })).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("combobox", { name: "Produto: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: /Milho/ }));

    await waitFor(() => expect(lastQuery(served).get("product_id")).toBe("p1"));
    expect(screen.getByRole("combobox", { name: `Vínculo: ${label}` })).toBeInTheDocument();
    expect(lastQuery(served).get("linked")).toBe(linked);
    if (linked === "true") expect(lastQuery(served).get("no_stock")).toBe("false");
    else expect(lastQuery(served).get("no_stock")).toBeNull();
  });

  it("offers the row actions of the spec and the audit link", async () => {
    serveProductAliases([soja]);
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=todos" });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de SOJA (código 1)" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Trocar vínculo",
      "Desfazer vínculo",
      "Marcar «não vai ao estoque»Desfaça o vínculo antes.",
      "Ver tickets",
      "Ver histórico",
    ]);
    expect(within(menu).getByRole("menuitem", { name: "Ver tickets" })).toHaveAttribute(
      "href",
      "/balanca/tickets?produto_balanca=pa1&periodo=todos",
    );
    expect(within(menu).getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes?entidade=product_alias&registro=pa1",
    );
  });

  it("undoes a product link with product_id null and toasts", async () => {
    serveProductAliases([soja]);
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    server.use(
      http.patch("/product-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...soja, product_id: null, product_name: null } });
      }),
    );
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=true" });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de SOJA (código 1)" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Desfazer vínculo" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer o vínculo de «SOJA»?" });
    expect(dialog).toHaveTextContent(
      "Os próximos tickets com este código esperam um novo vínculo para entrar no estoque. Os tickets que já estão no estoque não mudam.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer vínculo" }));

    await waitFor(() => expect(bodies).toEqual([{ product_id: null }]));
    expect(success).toHaveBeenCalledWith("Vínculo desfeito.");
  });

  it("puts a product that no longer exists under the picker", async () => {
    serveProductAliases([milho]);
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json({ data: [aProduct({ id: "p1", name: "Milho" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
      http.patch("/product-aliases/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
      http.get("/product-aliases/{id}", ({ response }) => response(200).json({ data: milho })),
    );
    renderPage(<ProductAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 3, MILHO EM GRAO" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /Milho/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    expect(await within(dialog).findByText("Este produto não existe mais. Escolha outro.")).toBeInTheDocument();
  });

  it("asks to choose the product before linking", async () => {
    serveProductAliases([milho]);
    renderPage(<ProductAliasesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Vincular o código 3, MILHO EM GRAO" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    expect(await within(dialog).findByText("Escolha o produto.")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Produto" })).toHaveFocus());
  });

  it("explains the empty default view and the account with no code", async () => {
    serveProductAliases([]);
    const first = renderPage(<ProductAliasesPage />);
    expect(await screen.findByText("Nenhum código sem vínculo")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Todos os produtos que a balança já enviou estão vinculados. Quando chegar um novo, ele aparece aqui.",
      ),
    ).toBeInTheDocument();
    first.unmount();

    serveProductAliases([]);
    renderPage(<ProductAliasesPage />, { searchParams: "?vinculado=todos" });
    expect(
      await screen.findByText(
        "Os produtos aparecem aqui quando chega o primeiro ticket que os usa. Só a balança cria os códigos; aqui você vincula cada um a um produto do estoque.",
      ),
    ).toBeInTheDocument();
  });

  it("explains a filtered empty list", async () => {
    serveProductAliases([]);
    renderPage(<ProductAliasesPage />, { searchParams: "?busca=zzz" });

    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
  });

  it("is forbidden without product_alias:read and on a 403", async () => {
    const first = renderPage(<ProductAliasesPage />, { membership: restrictedTo("participant_alias:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
    first.unmount();

    server.use(
      http.get("/product-aliases", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ProductAliasesPage />);
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("shows the API's message with a retry", async () => {
    let attempt = 0;
    server.use(
      http.get("/product-aliases", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [milho], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<ProductAliasesPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table")).toBeInTheDocument();
  });

  it("shows each code on a phone with the name, the code and scale, the link, and the button", async () => {
    setViewportWidth(360);
    serveProductAliases([milho]);
    renderPage(<ProductAliasesPage />);

    const list = await screen.findByRole("list", { name: "Códigos de produtos da balança" });
    const item = within(list).getAllByRole("listitem")[0];
    expect(item).toHaveTextContent("MILHO EM GRAO");
    expect(item).toHaveTextContent("código 3 · Balança da matriz");
    expect(item).toHaveTextContent("Sem vínculo");
    expect(within(item).getByRole("button", { name: "Vincular o código 3, MILHO EM GRAO" })).toBeInTheDocument();
  });
});

describe("DiscountAliasesPage states", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/balanca/codigos/descontos");
    serveScales(two);
    vi.restoreAllMocks();
  });

  it("describes the page, lists the columns of the spec, and keeps the table read-only", async () => {
    serveDiscountAliases([aDiscountAlias()], 4);
    renderPage(<DiscountAliasesPage />);

    expect(await screen.findByText("4 descontos")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Os tipos de desconto que a balança aplica nos tickets. Eles aparecem aqui sozinhos, quando chegam no primeiro ticket que os usa. Marque o que é a umidade: é por ele que os contratos de serviço calculam a secagem cobrada por ponto de umidade. Mudar a marca vale só para os próximos tickets; os já lançados não mudam. Marque também o que é a impureza; por enquanto, essa marca só identifica o desconto e não muda o estoque.",
      ),
    ).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Códigos de descontos da balança" });
    expect(within(table).getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
      "Desconto",
      "Código",
      "Balança",
      "É umidade",
      "É impureza",
    ]);
    expect(within(table).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Buscar descontos" })).toHaveAttribute(
      "placeholder",
      "Buscar pelo nome ou código na balança",
    );
    expect(screen.getByRole("link", { name: "Descontos" })).toHaveAttribute("aria-current", "page");
  });

  it("counts one discount in the singular", async () => {
    serveDiscountAliases([aDiscountAlias()], 1);
    renderPage(<DiscountAliasesPage />);

    expect(await screen.findByText("1 desconto")).toBeInTheDocument();
  });

  it("searches by name after the pause and filters by scale, clearing both", async () => {
    const served = serveDiscountAliases([aDiscountAlias()]);
    renderPage(<DiscountAliasesPage />);

    await screen.findByRole("table");
    await userEvent.type(screen.getByRole("textbox", { name: "Buscar descontos" }), "umid");
    await waitFor(() => expect(lastQuery(served).get("search")).toBe("umid"), { timeout: 3_000 });
    await userEvent.click(screen.getByRole("combobox", { name: "Balança: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Balança da filial" }));
    await waitFor(() => expect(lastQuery(served).get("scale_id")).toBe("s2"));

    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(lastQuery(served).get("search")).toBeNull());
    expect(lastQuery(served).get("scale_id")).toBeNull();
  });

  it("explains an empty list and a filtered empty list in the words of the spec", async () => {
    serveDiscountAliases([]);
    const first = renderPage(<DiscountAliasesPage />);
    expect(await screen.findByText("Nenhum desconto ainda")).toBeInTheDocument();
    expect(
      screen.getByText("Os descontos (umidade, impureza, quebra…) aparecem aqui quando chega o primeiro ticket que os usa. Depois, marque qual deles é a umidade e qual é a impureza."),
    ).toBeInTheDocument();
    first.unmount();

    serveDiscountAliases([]);
    renderPage(<DiscountAliasesPage />, { searchParams: "?busca=zzz" });
    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nenhum desconto corresponde à busca ou aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
      ),
    ).toBeInTheDocument();
  });

  it("hides the scale filter with one scale", async () => {
    serveScales([aScale()]);
    serveDiscountAliases([aDiscountAlias()]);
    renderPage(<DiscountAliasesPage />);

    await screen.findByRole("table");
    expect(screen.queryByRole("combobox", { name: /Balança/ })).not.toBeInTheDocument();
  });

  it("lists only the tabs the member may open", async () => {
    serveDiscountAliases([aDiscountAlias()]);
    renderPage(<DiscountAliasesPage />, { membership: restrictedTo("discount_alias:read", "product_alias:read") });

    const nav = await screen.findByRole("navigation", { name: "Códigos da balança" });
    expect(within(nav).getAllByRole("link").map((link) => link.textContent)).toEqual(["Produtos", "Descontos"]);
  });

  it("shows the API's message with a retry, and the forbidden state on a 403", async () => {
    let attempt = 0;
    server.use(
      http.get("/discount-aliases", ({ request, response }) => {
        if (new URL(request.url).searchParams.get("per_page") === "1")
          return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
        attempt += 1;
        return attempt === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [aDiscountAlias()], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    const first = renderPage(<DiscountAliasesPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table")).toBeInTheDocument();
    first.unmount();

    server.use(
      http.get("/discount-aliases", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<DiscountAliasesPage />);
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("is forbidden without discount_alias:read", () => {
    renderPage(<DiscountAliasesPage />, { membership: restrictedTo("product_alias:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("shows a discount on a phone as a name with the code and scale below, and no actions", async () => {
    setViewportWidth(360);
    serveDiscountAliases([aDiscountAlias()]);
    renderPage(<DiscountAliasesPage />);

    const list = await screen.findByRole("list", { name: "Códigos de descontos da balança" });
    const item = within(list).getAllByRole("listitem")[0];
    expect(item).toHaveTextContent("Umidade");
    expect(item).toHaveTextContent("código 1 · Balança da matriz");
    expect(within(item).queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows the pager only past 20 rows", async () => {
    serveDiscountAliases([aDiscountAlias()], 30);
    renderPage(<DiscountAliasesPage />);

    expect(await screen.findByText("1–20 de 30")).toBeInTheDocument();
  });
});
