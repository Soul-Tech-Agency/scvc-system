import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { Company } from "@/lib/account/queries";
import { setActiveCompanyId } from "@/lib/active-company";
import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartner, aPartnerListItem, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import { CompanyLinksSection } from "./company-links-section";
import { foundByDocumentText, noPartnerText } from "./link-farm-dialog";

type CompanyLink = components["schemas"]["CompanyLinkData"];

const merchant = aCompany();
const farm = aCompany({
  id: "01960000-0000-7000-8000-0000000000f1",
  name: "Fazenda Boa Vista",
  document: "52998224725",
  kind: "farm",
});
const partner = aPartner({ name: "Fazenda Boa Vista (cadastro)", document: "52998224725" });

function aLink(overrides: Partial<CompanyLink> = {}): CompanyLink {
  return {
    id: "01960000-0000-7000-8000-0000000000d1",
    farm: { id: farm.id, name: farm.name },
    grain_merchant: { id: merchant.id, name: merchant.name },
    partner: { id: partner.id, name: partner.name },
    partner_removed: false,
    created_at: "2026-10-27T13:00:00Z",
    ...overrides,
  };
}

function serve({
  links = [aLink()],
  companies = [merchant, farm],
  partners = [partner],
}: { links?: CompanyLink[]; companies?: Company[]; partners?: ReturnType<typeof aPartner>[] } = {}) {
  const state = {
    links: [...links],
    posted: [] as unknown[],
    deleted: [] as string[],
    companyHeaders: [] as (string | null)[],
  };
  server.use(
    http.get("/company-links", ({ request, response }) => {
      state.companyHeaders.push(request.headers.get("X-Company-Id"));
      return response(200).json(pageOf(state.links));
    }),
    http.get("/companies", ({ response }) => response(200).json(pageOf(companies))),
    http.get("/partners", ({ response }) => response(200).json(pageOf(partners.map(aPartnerListItem)))),
    http.post("/company-links", async ({ request, response }) => {
      const body = await request.json();
      state.posted.push(body);
      state.companyHeaders.push(request.headers.get("X-Company-Id"));
      const created = aLink({ id: "01960000-0000-7000-8000-0000000000d2" });
      state.links = [created];
      return response(201).json({ data: created });
    }),
    http.delete("/company-links/{id}", ({ params, request, response }) => {
      state.deleted.push(String(params.id));
      state.companyHeaders.push(request.headers.get("X-Company-Id"));
      const removed = state.links.find((link) => link.id === params.id);
      state.links = state.links.filter((link) => link.id !== params.id);
      return response(200).json({ data: removed ?? aLink() });
    }),
  );
  return state;
}

function renderSection(company: Company = merchant, { isOwner = true, canReadPartners = true } = {}) {
  return renderWithProviders(
    <CompanyLinksSection company={company} isOwner={isOwner} canReadPartners={canReadPartners} />,
  );
}

describe("CompanyLinksSection", { timeout: 20_000 }, () => {
  it("lists the farms on a cerealista with their record and date", async () => {
    serve({
      links: [
        aLink(),
        aLink({
          id: "01960000-0000-7000-8000-0000000000d3",
          farm: { id: "f2", name: "Sítio Santa Rita" },
          partner: { id: "p2", name: "Sítio Santa Rita" },
          partner_removed: true,
        }),
      ],
    });
    renderSection();
    const table = await screen.findByRole("table", { name: "Fazendas vinculadas" });
    expect(
      screen.getByText(
        "A fazenda vinculada vê o próprio grão nesta cerealista: o saldo, os tickets de entrada e as saídas (dia, produto, peso e número do ticket).",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("Nada de outro produtor, nem comprador ou preço.")).toBeInTheDocument();
    expect(
      screen.getByText("Só vê quem também tem acesso a esta cerealista, e esse acesso mostra os dados de todos os produtores daqui."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Quando a fazenda escolhe um ticket numa colheita, o número, o dia e os pesos ficam lá, para quem vê as colheitas dela."),
    ).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: "Cadastro na cerealista" })).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: partner.name })).toHaveAttribute(
      "href",
      `/parceiros/${partner.id}`,
    );
    expect(within(table).getByText("Cadastro removido")).toBeInTheDocument();
    expect(within(table).getByText("O cadastro da fazenda na cerealista foi removido.")).toBeInTheDocument();
    expect(within(table).getAllByText("27/10/2026")).toHaveLength(2);
    expect(screen.getByRole("button", { name: "Desfazer o vínculo com Sítio Santa Rita" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Vincular fazenda" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document)).toEqual([]);
  });

  it("hides the record column, the create and the remove buttons from a member without them", async () => {
    serve({ links: [aLink({ partner: null })] });
    renderSection(merchant, { isOwner: false, canReadPartners: false });
    const table = await screen.findByRole("table", { name: "Fazendas vinculadas" });
    expect(within(table).queryByRole("columnheader", { name: "Cadastro na cerealista" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Vincular fazenda|Desfazer/ })).toBeNull();
  });

  it("shows only the cerealista's name on a farm", async () => {
    serve({ links: [aLink({ partner: null, partner_removed: true })] });
    renderSection(farm);
    const table = await screen.findByRole("table", { name: "Cerealistas vinculadas" });
    expect(
      screen.getByText("Esta fazenda vê o próprio grão nestas cerealistas: o saldo, os tickets de entrada e as saídas."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/^Só vê quem também tem acesso à cerealista\. O ticket já escolhido .* mesmo sem esse acesso\.$/),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Quem cria o vínculo é o dono da cerealista. Ele precisa ser membro desta fazenda, mesmo sem nenhuma permissão."),
    ).toBeInTheDocument();
    expect(within(table).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Cerealista",
      "Desde",
      "Ações",
    ]);
    expect(within(table).getByText(merchant.name)).toBeInTheDocument();
    expect(within(table).getByText("Cadastro removido")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Vincular fazenda" })).toBeNull();
    expect(screen.getByRole("button", { name: `Desfazer o vínculo com ${merchant.name}` })).toBeInTheDocument();
  });

  it("shows each side's empty state", async () => {
    serve({ links: [] });
    const { unmount } = renderSection(merchant, { isOwner: false });
    expect(await screen.findByText("Nenhuma fazenda vinculada.")).toBeInTheDocument();
    expect(screen.getByText("Só o dono da cerealista vincula fazendas.")).toBeInTheDocument();
    unmount();
    renderSection(farm);
    expect(await screen.findByText("Nenhuma cerealista vinculada.")).toBeInTheDocument();
  });

  it("shows the load error with a retry", async () => {
    server.use(
      http.get("/company-links", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno.")),
      ),
    );
    renderSection();
    expect(await screen.findByText("Não foi possível carregar os vínculos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("links the only farm with the record found by its document", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const state = serve({ links: [] });
    renderSection();
    await screen.findByText("Nenhuma fazenda vinculada.");
    await userEvent.click(screen.getByRole("button", { name: "Vincular fazenda" }));
    const dialog = screen.getByRole("dialog", { name: "Vincular fazenda" });
    expect(await within(dialog).findByText(foundByDocumentText(partner.name))).toBeInTheDocument();
    expect(within(dialog).getByRole("combobox", { name: "Fazenda" })).toHaveTextContent(farm.name);
    expect(dialog).toHaveAccessibleDescription(
      /Nada de outro produtor, .* escolhe um ticket numa colheita, .* para quem vê as colheitas dela\.$/,
    );
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular fazenda" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(state.posted).toEqual([{ farm_company_id: farm.id, partner_id: partner.id }]);
    expect(success).toHaveBeenCalledWith("Fazenda vinculada.");
    await waitFor(() => expect(screen.getByText(farm.name, { selector: "span[tabindex]" })).toHaveFocus());
  });

  it("returns the focus to its button when the link dialog closes with Esc or Cancelar", async () => {
    serve();
    renderSection();
    await screen.findByRole("table", { name: "Fazendas vinculadas" });
    const opener = screen.getByRole("button", { name: "Vincular fazenda" });

    await userEvent.click(opener);
    await screen.findByRole("dialog", { name: "Vincular fazenda" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(opener).toHaveFocus());

    await userEvent.click(opener);
    const dialog = await screen.findByRole("dialog", { name: "Vincular fazenda" });
    await userEvent.click(await within(dialog).findByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("shows the cerealista's name in bold on a farm", async () => {
    serve();
    renderSection(farm);
    const table = await screen.findByRole("table", { name: "Cerealistas vinculadas" });
    expect(within(table).getByText(merchant.name)).toHaveClass("font-medium");
  });

  it("says when no record of the cerealista has the farm's document", async () => {
    serve({ links: [], partners: [aPartner({ document: "11144477735" })] });
    renderSection();
    await screen.findByText("Nenhuma fazenda vinculada.");
    await userEvent.click(screen.getByRole("button", { name: "Vincular fazenda" }));
    const dialog = screen.getByRole("dialog", { name: "Vincular fazenda" });
    expect(await within(dialog).findByText(noPartnerText(farm.document), { exact: false })).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Cadastrar parceiro" })).toHaveAttribute("href", "/parceiros/novo");
  });

  it("puts the API's refusals where the screen says", async () => {
    serve({ links: [] });
    server.use(
      http.post("/company-links", ({ response }) =>
        response(409).json(
          errorBody("company_link_exists", "Esta fazenda já está vinculada a esta cerealista."),
        ),
      ),
    );
    renderSection();
    await screen.findByText("Nenhuma fazenda vinculada.");
    await userEvent.click(screen.getByRole("button", { name: "Vincular fazenda" }));
    const dialog = screen.getByRole("dialog", { name: "Vincular fazenda" });
    await within(dialog).findByText(foundByDocumentText(partner.name));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular fazenda" }));
    expect(await within(dialog).findByRole("combobox", { name: "Fazenda" })).toHaveAccessibleDescription(
      /Esta fazenda já está vinculada a esta cerealista\./,
    );

    server.use(
      http.post("/company-links", ({ response }) =>
        response(403).json(errorBody("forbidden", "Acesso negado.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular fazenda" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Só o dono da cerealista que também é membro da fazenda pode vincular.",
    );
  });

  it("explains in the dialog when the user is a member of no farm", async () => {
    serve({ links: [], companies: [merchant] });
    renderSection();
    await screen.findByText("Nenhuma fazenda vinculada.");
    await userEvent.click(screen.getByRole("button", { name: "Vincular fazenda" }));
    const dialog = screen.getByRole("dialog", { name: "Vincular fazenda" });
    expect(await within(dialog).findByText("Você não é membro de nenhuma fazenda.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("combobox")).toBeNull();
    expect(within(dialog).getAllByRole("button", { name: "Fechar" }).length).toBeGreaterThan(0);
  });

  it("removes a link and moves the focus to the heading", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const state = serve();
    renderSection();
    await userEvent.click(await screen.findByRole("button", { name: `Desfazer o vínculo com ${farm.name}` }));
    const dialog = screen.getByRole("alertdialog", { name: `Desfazer o vínculo com ${farm.name}?` });
    expect(dialog).toHaveTextContent(
      `A ${farm.name} deixa de ver o saldo, os tickets e as saídas dela nesta cerealista. Os tickets já escolhidos em colheitas continuam na fazenda. Nada é apagado aqui, e o vínculo pode ser criado de novo.`,
    );
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer vínculo" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(state.deleted).toEqual([aLink().id]);
    expect(success).toHaveBeenCalledWith("Vínculo desfeito.");
    expect(await screen.findByText("Nenhuma fazenda vinculada.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Fazendas vinculadas" })).toHaveFocus());
  });

  it("sends the page's company on every request after another tab switched the company", async () => {
    vi.spyOn(notify, "success").mockReturnValue("t");
    setActiveCompanyId(farm.id);
    const state = serve({ links: [] });
    renderSection();
    await screen.findByText("Nenhuma fazenda vinculada.");
    await userEvent.click(screen.getByRole("button", { name: "Vincular fazenda" }));
    const dialog = screen.getByRole("dialog", { name: "Vincular fazenda" });
    await within(dialog).findByText(foundByDocumentText(partner.name));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular fazenda" }));
    await userEvent.click(await screen.findByRole("button", { name: `Desfazer o vínculo com ${farm.name}` }));
    await userEvent.click(screen.getByRole("button", { name: "Desfazer vínculo" }));
    await screen.findByText("Nenhuma fazenda vinculada.");
    expect(state.posted).toHaveLength(1);
    expect(state.deleted).toHaveLength(1);
    expect(new Set(state.companyHeaders)).toEqual(new Set([merchant.id]));
  });

  it("closes the confirmation when the other side removed the link first", async () => {
    const error = vi.spyOn(notify, "error").mockReturnValue("t");
    serve();
    server.use(
      http.delete("/company-links/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Não encontrado.")),
      ),
    );
    renderSection();
    await userEvent.click(await screen.findByRole("button", { name: `Desfazer o vínculo com ${farm.name}` }));
    await userEvent.click(screen.getByRole("button", { name: "Desfazer vínculo" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(error).toHaveBeenCalledWith("Este vínculo não existe mais.");
  });
});
