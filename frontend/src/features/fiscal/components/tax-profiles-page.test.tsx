import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, aPartnerListItem, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aPartnerTaxProfile, cooperative, nonTaxpayer, ruralProducer, taxpayer } from "../test/factories";
import { lastQuery, renderPage, served } from "../test/helpers";
import { PartnerTaxProfilesPage } from "./partner-tax-profiles-page";
import { TaxProfilesPage } from "./tax-profiles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function serveProfiles(rows = [cooperative, taxpayer, nonTaxpayer, ruralProducer]) {
  let current = rows;
  const bodies: unknown[] = [];
  server.use(
    http.get("/tax-profiles", ({ response }) => response(200).json(pageOf(current))),
    http.post("/tax-profiles", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      const created = { ...cooperative, id: "new", name: body.name };
      current = [...current, created];
      return response(201).json({ data: created });
    }),
    http.patch("/tax-profiles/{id}", async ({ request, params, response }) => {
      const body = await request.json();
      bodies.push(body);
      const profile = current.find((item) => item.id === params.id) ?? cooperative;
      return response(200).json({ data: { ...profile, name: body.name ?? profile.name } });
    }),
  );
  return { bodies, set: (next: typeof rows) => (current = next) };
}

beforeEach(() => {
  resetNavigation();
  setLocation("/fiscal/perfis");
});

describe("TaxProfilesPage", () => {
  it("redirects a member who may only read the partners' profiles", async () => {
    renderPage(<TaxProfilesPage />, { membership: restrictedTo("partner_tax_profile:read") });

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/fiscal/perfis/parceiros"));
  });

  it("shows ForbiddenState to a member who may read neither", () => {
    renderPage(<TaxProfilesPage />, { membership: restrictedTo("invoice:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("lists the profiles with how each one is chosen", async () => {
    serveProfiles();
    renderPage(<TaxProfilesPage />);

    const table = await screen.findByRole("table", { name: "Lista de perfis fiscais de cliente" });
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("Cooperativa");
    expect(rows[1]).toHaveTextContent("Só nos parceiros em que você escolher este perfil.");
    expect(within(rows[1]).queryByText("Do sistema")).toBeNull();
    expect(rows[2]).toHaveTextContent("Empresa contribuinte do ICMS");
    expect(rows[2]).toHaveTextContent("Do sistema");
    expect(rows[2]).toHaveTextContent("CNPJ com inscrição estadual numérica.");
    expect(rows[3]).toHaveTextContent("Sem inscrição estadual, ou ISENTO.");
    expect(rows[4]).toHaveTextContent("CPF com inscrição estadual numérica.");
    expect(screen.getByText("4 perfis")).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Perfis de cliente" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as regras fiscais" })).toHaveAttribute("href", "/fiscal/regras");
  });

  it("creates a profile", async () => {
    const success = vi.spyOn(notify, "success");
    const { bodies } = serveProfiles();
    renderPage(<TaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Novo perfil" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo perfil fiscal" });
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    expect(name).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar perfil" }));
    expect(await within(dialog).findByText("Informe o nome do perfil.")).toBeInTheDocument();

    await userEvent.type(name, "Exportadora");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar perfil" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Perfil cadastrado."));
    expect(bodies).toEqual([{ name: "Exportadora" }]);
    expect(await screen.findByText("Exportadora")).toBeInTheDocument();
  });

  it("puts a taken name under the field", async () => {
    serveProfiles();
    server.use(
      http.post("/tax-profiles", ({ response }) =>
        response(409).json(
          errorBody("tax_profile_name_in_use", "Já existe um perfil fiscal com este nome nesta companhia."),
        ),
      ),
    );
    renderPage(<TaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Novo perfil" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Nome" }), "Cooperativa");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar perfil" }));

    expect(
      await within(dialog).findByText("Já existe um perfil fiscal com este nome nesta companhia."),
    ).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Nome" })).toHaveFocus());
  });

  it("renames a system profile and explains it cannot be removed", async () => {
    const success = vi.spyOn(notify, "success");
    const { bodies } = serveProfiles();
    renderPage(<TaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do perfil Produtor rural" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: /Remover/ })).toHaveAttribute("aria-disabled", "true");
    expect(within(menu).getByText("Usado pelo sistema.")).toBeInTheDocument();
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Renomear" }));

    const dialog = await screen.findByRole("dialog", { name: "Renomear o perfil Produtor rural" });
    expect(dialog).toHaveTextContent(
      "Este perfil é escolhido pelo sistema pelos dados do parceiro. Você pode mudar o nome, mas não removê-lo.",
    );
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "Produtor rural pessoa física");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ name: "Produtor rural pessoa física" }]);
  });

  it("shows tax_profile_in_use inside the confirmation with its links", async () => {
    serveProfiles();
    server.use(
      http.delete("/tax-profiles/{id}", ({ response }) =>
        response(422).json(
          errorBody(
            "tax_profile_in_use",
            "Este perfil é usado por uma regra fiscal ou por um parceiro e não pode ser removido.",
          ),
        ),
      ),
    );
    renderPage(<TaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do perfil Cooperativa" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o perfil Cooperativa?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Este perfil é usado por uma regra fiscal ou por um parceiro e não pode ser removido.");
    expect(alert).toHaveTextContent("Mude as regras e os parceiros que o usam e tente de novo.");
    expect(within(alert).getByRole("link", { name: "Ver regras deste perfil" })).toHaveAttribute(
      "href",
      `/fiscal/regras?perfil=${cooperative.id}`,
    );
    expect(within(alert).getByRole("link", { name: "Ver parceiros com este perfil" })).toHaveAttribute(
      "href",
      `/fiscal/perfis/parceiros?perfil=${cooperative.id}`,
    );
  });

  it("removes a profile the company added", async () => {
    const success = vi.spyOn(notify, "success");
    const { set } = serveProfiles();
    server.use(
      http.delete("/tax-profiles/{id}", ({ response }) => {
        set([taxpayer, nonTaxpayer, ruralProducer]);
        return response(200).json({ data: cooperative });
      }),
    );
    renderPage(<TaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do perfil Cooperativa" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Perfil removido."));
    await waitFor(() => expect(screen.getByText("3 perfis")).toBeInTheDocument());
  });

  it("is read-only without the write permissions", async () => {
    serveProfiles();
    renderPage(<TaxProfilesPage />, { membership: restrictedTo("tax_profile:read") });

    await screen.findByRole("table");
    expect(screen.queryByRole("button", { name: "Novo perfil" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Ações do perfil/ })).toBeNull();
    expect(screen.queryByRole("navigation", { name: "Perfis de cliente" })).toBeNull();
  });
});

describe("PartnerTaxProfilesPage", () => {
  const vale = aPartnerTaxProfile();
  const irmaos = aPartnerTaxProfile({
    partner_id: "01960000-0000-7000-8000-0000000000e2",
    partner_name: "Fazenda Três Irmãos",
    partner_document: "52998224725",
    state_registration: "123456789",
    derived_profile_id: ruralProducer.id,
    derived_profile_name: ruralProducer.name,
  });
  const lost = aPartnerTaxProfile({
    partner_id: "01960000-0000-7000-8000-0000000000e3",
    partner_name: null,
    partner_document: null,
    state_registration: null,
    derived_profile_id: null,
    derived_profile_name: null,
  });

  function servePartners(rows = [vale, irmaos]) {
    const record = served();
    server.use(
      http.get("/partner-tax-profiles", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        record.queries.push(query);
        const profileId = query.get("profile_id");
        const data = profileId ? rows.filter((row) => row.profile_id === profileId) : rows;
        return response(200).json(pageOf(data));
      }),
      http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([cooperative, ruralProducer, taxpayer]))),
      http.patch("/partner-tax-profiles/{partner_id}", async ({ request, params, response }) => {
        const body = await request.json();
        record.bodies.push(body);
        const row = rows.find((item) => item.partner_id === params.partner_id) ?? vale;
        return response(200).json({
          data: body.profile_id
            ? { ...row, profile_id: body.profile_id, profile_name: "Empresa contribuinte do ICMS", source: "set" }
            : { ...row, profile_id: row.derived_profile_id, profile_name: row.derived_profile_name, source: "derived" },
        });
      }),
    );
    return record;
  }

  it("lists the partners with a profile chosen, by name", async () => {
    const record = servePartners([vale, irmaos, lost]);
    renderPage(<PartnerTaxProfilesPage />, {
      membership: restrictedTo("partner_tax_profile:read", "partner:read", "tax_profile:read"),
    });

    const table = await screen.findByRole("table", { name: "Parceiros com perfil fiscal definido" });
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("Cooperativa Vale");
    expect(within(rows[1]).getByRole("link", { name: "Cooperativa Vale" })).toHaveAttribute(
      "href",
      `/parceiros/${vale.partner_id}`,
    );
    expect(rows[1]).toHaveTextContent("11.222.333/0001-81");
    expect(rows[1]).toHaveTextContent("987654321");
    expect(rows[1]).toHaveTextContent("Definido");
    expect(rows[1]).toHaveTextContent("Empresa contribuinte do ICMS");
    expect(rows[2]).toHaveTextContent("Fazenda Três Irmãos");
    expect(rows[3]).toHaveTextContent("Parceiro removido");
    expect(rows[3]).toHaveTextContent("Sem inscrição");
    expect(rows[3]).toHaveTextContent("Sem perfil automático");
    expect(screen.getByText("3 parceiros com perfil definido")).toBeInTheDocument();
    expect(lastQuery(record).get("per_page")).toBe("100");
  });

  it("filters by profile and shows the filtered empty state", async () => {
    const record = servePartners();
    renderPage(<PartnerTaxProfilesPage />, { searchParams: `?perfil=${ruralProducer.id}` });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(lastQuery(record).get("profile_id")).toBe(ruralProducer.id);
    expect(screen.getByText("Nenhum parceiro tem este perfil definido.")).toBeInTheDocument();
  });

  it("shows the empty state when nobody has a profile chosen", async () => {
    servePartners([]);
    renderPage(<PartnerTaxProfilesPage />);

    expect(await screen.findByRole("heading", { name: "Nenhum parceiro com perfil definido" })).toBeInTheDocument();
  });

  it("changes a partner's profile from the row", async () => {
    const success = vi.spyOn(notify, "success");
    const record = servePartners();
    renderPage(<PartnerTaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Cooperativa Vale" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Mudar perfil" }));
    const dialog = await screen.findByRole("dialog", { name: "Perfil fiscal de Cooperativa Vale" });
    const select = within(dialog).getByRole("combobox", { name: "Perfil" });
    expect(select).toHaveTextContent("Cooperativa");
    expect(select).toHaveAccessibleDescription(
      "Automático: o sistema escolhe pelo CPF ou CNPJ e pela inscrição estadual do parceiro.",
    );
    await userEvent.click(select);
    expect(await screen.findByRole("option", { name: "Automático (Empresa contribuinte do ICMS)" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("option", { name: "Empresa contribuinte do ICMS, Do sistema" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(record.bodies).toEqual([{ profile_id: taxpayer.id }]);
    expect(screen.getByText("Perfil de Cooperativa Vale: Empresa contribuinte do ICMS.")).toBeInTheDocument();
  });

  it("goes back to the automatic profile after the confirmation", async () => {
    const success = vi.spyOn(notify, "success");
    const record = servePartners();
    renderPage(<PartnerTaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Cooperativa Vale" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Voltar ao perfil automático" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Voltar ao perfil automático?" });
    expect(dialog).toHaveTextContent(
      "O sistema volta a escolher o perfil de Cooperativa Vale pelo documento e pela inscrição estadual. Hoje isso dá Empresa contribuinte do ICMS.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar ao automático" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Perfil automático restaurado."));
    expect(record.bodies).toEqual([{ profile_id: null }]);
    expect(screen.getByText("Perfil de Cooperativa Vale: automático.")).toBeInTheDocument();
  });

  it("opens any partner from the picker and warns when there is no automatic profile", async () => {
    servePartners();
    const joao = aPartner({ id: "pj", name: "João da Silva" });
    server.use(
      http.get("/partners", ({ response }) => response(200).json(pageOf([joao].map(aPartnerListItem)))),
      http.get("/partner-tax-profiles/{partner_id}", ({ response }) =>
        response(200).json({
          data: aPartnerTaxProfile({
            partner_id: "pj",
            partner_name: "João da Silva",
            state_registration: "PENDENTE",
            profile_id: null,
            profile_name: null,
            source: "derived",
            derived_profile_id: null,
            derived_profile_name: null,
          }),
        }),
      ),
    );
    renderPage(<PartnerTaxProfilesPage />);

    await userEvent.click(await screen.findByRole("combobox", { name: "Ver ou mudar o perfil de um parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));

    const dialog = await screen.findByRole("dialog", { name: "Perfil fiscal de João da Silva" });
    expect(await within(dialog).findByRole("combobox", { name: "Perfil" })).toHaveTextContent("Automático (sem perfil)");
    expect(dialog).toHaveTextContent(
      "A inscrição estadual deste parceiro não é um número nem ISENTO, então o sistema não consegue escolher o perfil dele.",
    );
    expect(within(dialog).getByRole("link", { name: "Abrir parceiro" })).toHaveAttribute("href", "/parceiros/pj");
  });

  it("keeps Salvar disabled without permission to read the profiles", async () => {
    servePartners();
    renderPage(<PartnerTaxProfilesPage />, {
      membership: restrictedTo("partner_tax_profile:read", "partner_tax_profile:update"),
    });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Cooperativa Vale" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Mudar perfil" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Você não tem permissão para ver os perfis de cliente.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Salvar" })).toBeDisabled();
    expect(screen.getByText("Você não tem permissão para ver os parceiros.")).toBeInTheDocument();
  });
});
