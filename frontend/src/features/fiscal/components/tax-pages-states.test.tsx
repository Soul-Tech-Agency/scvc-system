import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody, pageOf, aPartnerListItem } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  aPartnerTaxProfile,
  aProductTax,
  aTaxRule,
  cooperative,
  nonTaxpayer,
  ruralProducer,
  taxpayer,
} from "../test/factories";
import { renderPage } from "../test/helpers";
import { PartnerTaxProfilesPage } from "./partner-tax-profiles-page";
import { ProductTaxesPage } from "./product-taxes-page";
import { TaxProfilesPage } from "./tax-profiles-page";
import { TaxRuleCreatePage, TaxRuleEditPage } from "./tax-rule-form";
import { TaxRulesPage } from "./tax-rules-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  resetNavigation();
  setLocation("/fiscal/regras");
});

const ruralIn = aTaxRule();
const cornOnly = aTaxRule({
  id: "r4",
  name: "Venda de milho a produtor rural",
  destination: "out_of_state",
  ncm: "10059010",
});

function serveGrid(rules = [ruralIn], profiles = [taxpayer, nonTaxpayer, ruralProducer]) {
  server.use(
    http.get("/tax-profiles", ({ response }) => response(200).json(pageOf(profiles))),
    http.get("/tax-rules", ({ response }) => response(200).json(pageOf(rules))),
  );
}

describe("TaxRulesPage states", () => {
  it("says one combination is missing in the singular", async () => {
    serveGrid(
      [taxpayer, nonTaxpayer].flatMap((profile) =>
        (["in_state", "out_of_state"] as const).map((destination) =>
          aTaxRule({ id: `${profile.id}-${destination}`, name: `${profile.name} ${destination}`, profile_id: profile.id, destination }),
        ),
      ).concat([aTaxRule({ id: "x", name: "Rural dentro", profile_id: ruralProducer.id, destination: "in_state" })]),
    );
    renderPage(<TaxRulesPage />);

    expect(await screen.findByText("5 de 6 combinações têm regra")).toBeInTheDocument();
    expect(screen.getByText("Falta a regra para 1 combinação. Uma venda para ela não recebe nota fiscal.")).toBeInTheDocument();
  });

  it("shows only the words of an empty cell to a member who cannot create rules", async () => {
    serveGrid();
    renderPage(<TaxRulesPage />, { membership: restrictedTo("tax_rule:read", "tax_profile:read") });

    const grid = await screen.findByRole("table", { name: "Regras fiscais da venda, por tipo de cliente e destino" });
    expect(within(grid).getAllByText("Sem regra").length).toBe(5);
    expect(screen.queryByRole("link", { name: /Cadastrar regra/ })).toBeNull();
    expect(screen.queryByRole("link", { name: "Nova regra" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Regras por NCM" })).toBeNull();
  });

  it("offers the NCM section to a member who can create rules even with no NCM rule", async () => {
    serveGrid();
    renderPage(<TaxRulesPage />);

    expect(await screen.findByRole("heading", { name: "Regras por NCM" })).toBeInTheDocument();
    expect(
      screen.getByText("Valem só para o produto com aquele NCM, no lugar da regra geral da mesma combinação."),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Nova regra" }).length).toBeGreaterThanOrEqual(2);
  });

  it("keeps a combination that only has an NCM rule as an empty cell", async () => {
    serveGrid([ruralIn, cornOnly]);
    renderPage(<TaxRulesPage />);

    const grid = await screen.findByRole("table", { name: "Regras fiscais da venda, por tipo de cliente e destino" });
    const row = within(grid).getByRole("row", { name: /Produtor rural/ });
    expect(row).toHaveTextContent("Sem regra");
    expect(within(row).getByRole("button", { name: "1 por NCM" })).toBeInTheDocument();
    expect(within(row).getByRole("link", { name: "Cadastrar regra para Produtor rural, fora do estado" })).toBeInTheDocument();
    expect(screen.getByText("1 de 6 combinações têm regra")).toBeInTheDocument();
  });

  it("opens the rule to read it when the member cannot edit and names the menu item Ver", async () => {
    serveGrid();
    renderPage(<TaxRulesPage />, { membership: restrictedTo("tax_rule:read", "tax_profile:read", "change_record:read") });

    await userEvent.click(await screen.findByRole("button", { name: `Ações da regra ${ruralIn.name}` }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver" })).toHaveAttribute("href", `/fiscal/regras/${ruralIn.id}`);
    expect(within(menu).getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=tax_rule&registro=${ruralIn.id}`,
    );
    expect(within(menu).queryByRole("menuitem", { name: "Remover" })).toBeNull();
    expect(within(menu).queryByRole("menuitem", { name: "Editar" })).toBeNull();
  });

  it("keeps the confirmation open with a toast and reads the rules again when the rule is already gone", async () => {
    const error = vi.spyOn(notify, "error");
    let reads = 0;
    server.use(
      http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([taxpayer, nonTaxpayer, ruralProducer]))),
      http.get("/tax-rules", ({ response }) => {
        reads += 1;
        return response(200).json(pageOf([ruralIn]));
      }),
      http.delete("/tax-rules/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<TaxRulesPage />);

    await userEvent.click(await screen.findByRole("button", { name: `Ações da regra ${ruralIn.name}` }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: `Remover a regra ${ruralIn.name}?` });
    expect(dialog).toHaveTextContent(
      "As próximas notas não usam mais esta regra, e as vendas para este tipo de cliente ficam sem regra até você cadastrar outra. As notas já emitidas não mudam.",
    );
    const before = reads;
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(reads).toBeGreaterThan(before));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(error.mock.calls.length + within(dialog).queryAllByRole("alert").length).toBeGreaterThan(0);
  });

  it("shows the API's message with Tentar de novo when a list fails", async () => {
    server.use(
      http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([taxpayer]))),
      http.get("/tax-rules", ({ response }) =>
        response(500).json(errorBody("internal", "Não foi possível ler as regras.")),
      ),
    );
    renderPage(<TaxRulesPage />);

    expect(await screen.findByText("Não foi possível ler as regras.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows ForbiddenState when the API refuses the rules with 403", async () => {
    server.use(
      http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([taxpayer]))),
      http.get("/tax-rules", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<TaxRulesPage />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows a skeleton of the grid under the real title while it loads", () => {
    server.use(
      http.get("/tax-profiles", async () => new Promise(() => undefined)),
      http.get("/tax-rules", async () => new Promise(() => undefined)),
    );
    renderPage(<TaxRulesPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Regras fiscais" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveAttribute("aria-busy", "true");
  });

  it("lists the NCM rules as items on a phone", async () => {
    setViewportWidth(360);
    serveGrid([ruralIn, cornOnly]);
    renderPage(<TaxRulesPage />);

    const list = await screen.findByRole("list", { name: "Regras por NCM" });
    expect(within(list).getByRole("link", { name: cornOnly.name })).toHaveAttribute("href", `/fiscal/regras/${cornOnly.id}`);
    expect(list).toHaveTextContent("1005.90.10 · CFOP 5101");
  });
});

describe("TaxRule form states", () => {
  function serveRule(rule = ruralIn, overrides: { patch?: () => Response | Promise<Response>; rules?: typeof ruralIn[] } = {}) {
    const bodies: unknown[] = [];
    serveGrid(overrides.rules ?? [ruralIn, cornOnly]);
    server.use(
      http.get("/tax-rules/{id}", ({ response }) => response(200).json({ data: rule })),
      http.patch("/tax-rules/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return overrides.patch ? overrides.patch() : response(200).json({ data: rule });
      }),
    );
    return bodies;
  }

  it("blocks saving a new rule and sends nothing, even with Enter in a field", async () => {
    let posted = false;
    serveGrid();
    server.use(
      http.post("/tax-rules", ({ response }) => {
        posted = true;
        return response(201).json({ data: ruralIn });
      }),
    );
    renderPage(<TaxRuleCreatePage />);

    const nature = await screen.findByRole("textbox", { name: "Natureza da operação" });
    await userEvent.type(nature, "Venda de produção{Enter}");

    expect(screen.getByRole("button", { name: "Cadastrar regra" })).toBeDisabled();
    expect(
      screen.getByText(
        "Os campos dos tributos ainda estão sendo definidos com o contador. Até lá, não é possível cadastrar uma regra.",
      ),
    ).toBeInTheDocument();
    expect(posted).toBe(false);
  });

  it("lists the tax groups of the section and its helper, without any field", async () => {
    serveGrid();
    renderPage(<TaxRuleCreatePage />);

    const section = (await screen.findByRole("heading", { name: "Tributos" })).closest("section") as HTMLElement;
    expect(section).toHaveTextContent("Preencha com os dados do seu contador.");
    for (const group of ["ICMS (com diferimento)", "PIS", "COFINS", "IBS e CBS"]) {
      expect(within(section).getByText(group)).toBeInTheDocument();
    }
    expect(within(section).queryByRole("textbox")).toBeNull();
    expect(screen.getByRole("textbox", { name: "Natureza da operação" })).toHaveAttribute("maxlength", "60");
    expect(screen.getByRole("textbox", { name: "Nome da regra" })).toHaveAttribute("maxlength", "200");
    expect(screen.getByRole("textbox", { name: "CFOP" })).toHaveAttribute("inputmode", "numeric");
  });

  it("puts the NCM into the suggested name until the person types in it", async () => {
    serveGrid();
    renderPage(<TaxRuleCreatePage operation="sale" profile={ruralProducer.id} destination="in_state" />);

    const name = await screen.findByRole("textbox", { name: "Nome da regra" });
    await waitFor(() => expect(name).toHaveValue("Venda a produtor rural dentro do estado"));
    await userEvent.type(screen.getByRole("textbox", { name: "NCM (opcional)" }), "10059010");
    await waitFor(() => expect(name).toHaveValue("Venda de 1005.90.10 a produtor rural dentro do estado"));
  });

  it("asks for the scope and the NCM with 8 numbers", async () => {
    serveGrid();
    renderPage(<TaxRuleCreatePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "NCM (opcional)" }), "1005");
    await userEvent.tab();

    expect(await screen.findByText("NCM inválido. Use 8 números.")).toBeInTheDocument();
  });

  it("disables saving with a notice when the member cannot read the profiles", async () => {
    server.use(
      http.get("/tax-rules/{id}", ({ response }) => response(200).json({ data: ruralIn })),
      http.get("/tax-rules", ({ response }) => response(200).json(pageOf([ruralIn]))),
    );
    renderPage(<TaxRuleEditPage id={ruralIn.id} />, { membership: restrictedTo("tax_rule:read", "tax_rule:update") });

    expect((await screen.findAllByText("Você não tem permissão para ver os perfis de cliente.")).length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
  });

  it("shows the API's message with Atualizar when the scope is taken by a rule that is not in the list", async () => {
    serveRule(ruralIn, {
      rules: [ruralIn],
      patch: () =>
        Response.json(
          errorBody(
            "tax_rule_scope_in_use",
            "Já existe uma regra fiscal para esta operação, perfil, destino e NCM. Altere a que existe.",
          ),
          { status: 409 },
        ),
    });
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    await userEvent.type(await screen.findByRole("textbox", { name: "CFOP" }), "1");
    await userEvent.clear(screen.getByRole("textbox", { name: "CFOP" }));
    await userEvent.type(screen.getByRole("textbox", { name: "CFOP" }), "5102");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "Já existe uma regra fiscal para esta operação, perfil, destino e NCM. Altere a que existe.",
    );
    expect(within(alert).queryByRole("link", { name: "Abrir a regra" })).toBeNull();
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("shows a generic conflict as an alert with Atualizar that reads the rule again", async () => {
    serveRule(ruralIn, {
      patch: () => Response.json(errorBody("conflict", "A regra mudou ao mesmo tempo."), { status: 409 }),
    });
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    const cfop = await screen.findByRole("textbox", { name: "CFOP" });
    await userEvent.clear(cfop);
    await userEvent.type(cfop, "5102");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A regra mudou ao mesmo tempo.");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "CFOP" })).toHaveValue("5101"));
  });

  it("puts a removed profile under Tipo de cliente", async () => {
    serveRule(ruralIn, {
      patch: () => Response.json(errorBody("not_found", "O perfil fiscal não foi encontrado."), { status: 404 }),
    });
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    const cfop = await screen.findByRole("textbox", { name: "CFOP" });
    await userEvent.clear(cfop);
    await userEvent.type(cfop, "5102");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("O perfil fiscal não foi encontrado.")).toBeInTheDocument();
  });

  it("sends null to make the rule one for every product and to clear the legal text", async () => {
    const bodies = serveRule(aTaxRule({ ncm: "10059010", additional_info: "Diferimento." }));
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    await userEvent.clear(await screen.findByRole("textbox", { name: "NCM (opcional)" }));
    await userEvent.clear(screen.getByRole("textbox", { name: "Texto legal da nota (opcional)" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ ncm: null, additional_info: null }]));
  });

  it("asks before throwing away a change and goes back to the grid", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Natureza da operação" }), " X");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/fiscal/regras"));
  });

  it("hides Remover regra from a member without tax_rule:delete", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />, {
      membership: restrictedTo("tax_rule:read", "tax_rule:update", "tax_profile:read"),
    });

    await screen.findByRole("heading", { level: 1, name: ruralIn.name });
    expect(screen.queryByRole("button", { name: "Remover regra" })).toBeNull();
  });

  it("shows the API's message with Tentar de novo when the rule does not load", async () => {
    serveGrid();
    server.use(
      http.get("/tax-rules/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Não foi possível ler a regra.")),
      ),
    );
    renderPage(<TaxRuleEditPage id="x" />);

    expect(await screen.findByText("Não foi possível ler a regra.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("says Salvando… while the change goes", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveRule(ruralIn, {
      patch: async () => {
        await hold;
        return Response.json({ data: ruralIn });
      },
    });
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    const cfop = await screen.findByRole("textbox", { name: "CFOP" });
    await userEvent.clear(cfop);
    await userEvent.type(cfop, "5102");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByRole("button", { name: "Salvando…" })).toBeDisabled();
    expect(cfop).toBeDisabled();
    release();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/fiscal/regras"));
  });
});

describe("TaxProfilesPage states", () => {
  beforeEach(() => setLocation("/fiscal/perfis"));

  function serveProfiles(rows = [cooperative, taxpayer, nonTaxpayer, ruralProducer]) {
    server.use(http.get("/tax-profiles", ({ response }) => response(200).json(pageOf(rows))));
  }

  it("counts one profile in the singular", async () => {
    serveProfiles([cooperative]);
    renderPage(<TaxProfilesPage />);

    expect(await screen.findByText("1 perfil")).toBeInTheDocument();
  });

  it("shows the API's message with Tentar de novo when the list fails", async () => {
    server.use(
      http.get("/tax-profiles", ({ response }) =>
        response(500).json(errorBody("internal", "Não foi possível ler os perfis.")),
      ),
    );
    renderPage(<TaxProfilesPage />);

    expect(await screen.findByText("Não foi possível ler os perfis.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows ForbiddenState when the API refuses the list with 403", async () => {
    server.use(
      http.get("/tax-profiles", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<TaxProfilesPage />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("closes the dialog with Escape and Cancelar, with no question", async () => {
    serveProfiles();
    renderPage(<TaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Novo perfil" }));
    let dialog = await screen.findByRole("dialog", { name: "Novo perfil fiscal" });
    expect(dialog).toHaveTextContent("Um tipo de cliente com tributação própria, como uma cooperativa.");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Nome" }), "Exportadora");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await userEvent.click(screen.getByRole("button", { name: "Novo perfil" }));
    dialog = await screen.findByRole("dialog", { name: "Novo perfil fiscal" });
    expect(within(dialog).getByRole("textbox", { name: "Nome" })).toHaveValue("");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("toasts the generic conflict of two registrations at the same time and keeps the dialog", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfiles();
    server.use(
      http.post("/tax-profiles", ({ response }) =>
        response(409).json(errorBody("conflict", "Outro perfil foi cadastrado ao mesmo tempo. Tente de novo.")),
      ),
    );
    renderPage(<TaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Novo perfil" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Nome" }), "Exportadora");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar perfil" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Outro perfil foi cadastrado ao mesmo tempo. Tente de novo."));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("puts a taken name under the field when renaming", async () => {
    serveProfiles();
    server.use(
      http.patch("/tax-profiles/{id}", ({ response }) =>
        response(409).json(
          errorBody("tax_profile_name_in_use", "Já existe um perfil fiscal com este nome nesta companhia."),
        ),
      ),
    );
    renderPage(<TaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do perfil Cooperativa" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Renomear" }));
    const dialog = await screen.findByRole("dialog", { name: "Renomear o perfil Cooperativa" });
    expect(within(dialog).queryByText(/Este perfil é escolhido pelo sistema/)).toBeNull();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Nome" }), " 2");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    expect(
      await within(dialog).findByText("Já existe um perfil fiscal com este nome nesta companhia."),
    ).toBeInTheDocument();
  });

  it("shows system_tax_profile alone, without the links of the other refusal", async () => {
    serveProfiles();
    server.use(
      http.delete("/tax-profiles/{id}", ({ response }) =>
        response(422).json(
          errorBody("system_tax_profile", "Um perfil do sistema pode ser renomeado, mas não removido."),
        ),
      ),
    );
    renderPage(<TaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do perfil Cooperativa" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Um perfil do sistema pode ser renomeado, mas não removido.");
    expect(within(alert).queryByRole("link")).toBeNull();
    expect(alert).not.toHaveTextContent("Mude as regras e os parceiros que o usam");
  });

  it("offers the links of the in-use refusal only to a member who may open them", async () => {
    serveProfiles();
    server.use(
      http.delete("/tax-profiles/{id}", ({ response }) =>
        response(422).json(errorBody("tax_profile_in_use", "Este perfil é usado e não pode ser removido.")),
      ),
    );
    renderPage(<TaxProfilesPage />, { membership: restrictedTo("tax_profile:read", "tax_profile:delete") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações do perfil Cooperativa" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Mude as regras e os parceiros que o usam e tente de novo.");
    expect(within(alert).queryByRole("link")).toBeNull();
  });

  it("shows the history item to a member with change_record:read", async () => {
    serveProfiles();
    renderPage(<TaxProfilesPage />, { membership: restrictedTo("tax_profile:read", "change_record:read") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações do perfil Cooperativa" }));
    expect(await screen.findByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=tax_profile&registro=${cooperative.id}`,
    );
  });
});

describe("PartnerTaxProfilesPage states", () => {
  beforeEach(() => setLocation("/fiscal/perfis/parceiros"));

  const vale = aPartnerTaxProfile();
  const exempt = aPartnerTaxProfile({
    partner_id: "01960000-0000-7000-8000-0000000000e4",
    partner_name: "Armazém Isento",
    state_registration: "ISENTO",
    derived_profile_id: nonTaxpayer.id,
    derived_profile_name: nonTaxpayer.name,
  });

  function servePartners(patch?: () => Response | Promise<Response>, rows = [vale, exempt]) {
    server.use(
      http.get("/partner-tax-profiles", ({ response }) => response(200).json(pageOf(rows))),
      http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([cooperative, ruralProducer, taxpayer]))),
      http.patch("/partner-tax-profiles/{partner_id}", async ({ response }) =>
        patch ? patch() : response(200).json({ data: vale }),
      ),
    );
  }

  async function openChange() {
    await userEvent.click(await screen.findByRole("button", { name: "Ações de Cooperativa Vale" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Mudar perfil" }));
    return screen.findByRole("dialog", { name: "Perfil fiscal de Cooperativa Vale" });
  }

  async function saveTaxpayer(dialog: HTMLElement) {
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Perfil" }));
    await userEvent.click(await screen.findByRole("option", { name: "Empresa contribuinte do ICMS, Do sistema" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  }

  it("shows Isento for an exempt registration", async () => {
    servePartners();
    renderPage(<PartnerTaxProfilesPage />);

    const table = await screen.findByRole("table", { name: "Parceiros com perfil fiscal definido" });
    const row = within(table).getAllByRole("row").find((item) => item.textContent?.includes("Armazém Isento"));
    expect(row).toHaveTextContent("Isento");
    expect(row).toHaveTextContent("Não contribuinte");
  });

  it("shows a removed partner in the restore text with the registration warning", async () => {
    servePartners(undefined, [
      aPartnerTaxProfile({
        partner_name: null,
        partner_document: null,
        state_registration: null,
        derived_profile_id: null,
        derived_profile_name: null,
      }),
    ]);
    renderPage(<PartnerTaxProfilesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Parceiro removido" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Voltar ao perfil automático" }));
    expect(await screen.findByRole("alertdialog")).toHaveTextContent(
      "Hoje ele ficaria sem perfil, e as notas dele pediriam a correção da inscrição estadual.",
    );
    expect(screen.queryByRole("link", { name: "Parceiro removido" })).toBeNull();
  });

  it("shows a removed partner as an alert inside the dialog with the API's message", async () => {
    servePartners(() => Response.json(errorBody("not_found", "O parceiro não foi encontrado."), { status: 404 }));
    renderPage(<PartnerTaxProfilesPage />);

    const dialog = await openChange();
    await saveTaxpayer(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("O parceiro não foi encontrado.");
    expect(within(alert).queryByRole("button")).toBeNull();
  });

  it("shows a conflict with Atualizar that reads the profiles again", async () => {
    let reads = 0;
    servePartners(() => Response.json(errorBody("conflict", "O perfil foi removido ao mesmo tempo."), { status: 409 }));
    server.use(
      http.get("/tax-profiles", ({ response }) => {
        reads += 1;
        return response(200).json(pageOf([cooperative, ruralProducer, taxpayer]));
      }),
    );
    renderPage(<PartnerTaxProfilesPage />);

    const dialog = await openChange();
    await saveTaxpayer(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("O perfil foi removido ao mesmo tempo.");
    const before = reads;
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(reads).toBeGreaterThan(before));
  });

  it("toasts the gateway failure and keeps the dialog open", async () => {
    const error = vi.spyOn(notify, "error");
    servePartners(() => Response.json(errorBody("gateway_error", "Não foi possível ler os parceiros."), { status: 502 }));
    renderPage(<PartnerTaxProfilesPage />);

    const dialog = await openChange();
    await saveTaxpayer(dialog);

    await waitFor(() => expect(error).toHaveBeenCalledWith("Não foi possível ler os parceiros."));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("says Salvando… and disables the select while it saves", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    servePartners(async () => {
      await hold;
      return Response.json({ data: vale });
    });
    renderPage(<PartnerTaxProfilesPage />);

    const dialog = await openChange();
    await saveTaxpayer(dialog);

    expect(await within(dialog).findByRole("button", { name: "Salvando…" })).toBeDisabled();
    expect(within(dialog).getByRole("combobox", { name: "Perfil" })).toBeDisabled();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("gives the focus back to the actions button when the dialog closes", async () => {
    servePartners();
    renderPage(<PartnerTaxProfilesPage />);

    const trigger = await screen.findByRole("button", { name: "Ações de Cooperativa Vale" });
    await userEvent.click(trigger);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Mudar perfil" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("combobox", { name: "Perfil" })).toHaveFocus();
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("opens a partner picked from the list that is automatic, with the choice on Automático", async () => {
    servePartners();
    server.use(
      http.get("/partners", ({ response }) => response(200).json(pageOf([aPartnerListItem({ id: "pj", name: "João da Silva" })]))),
      http.get("/partner-tax-profiles/{partner_id}", ({ response }) =>
        response(200).json({
          data: aPartnerTaxProfile({
            partner_id: "pj",
            partner_name: "João da Silva",
            profile_id: ruralProducer.id,
            profile_name: ruralProducer.name,
            source: "derived",
            derived_profile_id: ruralProducer.id,
            derived_profile_name: ruralProducer.name,
          }),
        }),
      ),
    );
    renderPage(<PartnerTaxProfilesPage />);

    await userEvent.click(await screen.findByRole("combobox", { name: "Ver ou mudar o perfil de um parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));

    const dialog = await screen.findByRole("dialog", { name: "Perfil fiscal de João da Silva" });
    expect(await within(dialog).findByRole("combobox", { name: "Perfil" })).toHaveTextContent(
      "Automático (Produtor rural)",
    );
    expect(within(dialog).queryByText(/não consegue escolher o perfil dele/)).toBeNull();
  });

  it("shows the API's message with Tentar de novo when the list fails", async () => {
    server.use(
      http.get("/partner-tax-profiles", ({ response }) =>
        response(502).json(errorBody("gateway_error", "Não foi possível ler os parceiros.")),
      ),
      http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([cooperative]))),
    );
    renderPage(<PartnerTaxProfilesPage />);

    expect(await screen.findByText("Não foi possível ler os parceiros.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows ForbiddenState without partner_tax_profile:read", () => {
    renderPage(<PartnerTaxProfilesPage />, { membership: restrictedTo("tax_profile:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("ProductTaxesPage states", () => {
  beforeEach(() => setLocation("/fiscal/produtos"));

  const soja = aProduct({ id: "p-soja", name: "Soja", category: "grain", subcategory: "soybean" });
  const milho = aProduct({ id: "p-milho", name: "Milho", category: "grain", subcategory: "corn" });
  const feijao = aProduct({ id: "p-feijao", name: "Feijão", category: "grain", subcategory: "bean" });
  const sojaTax = aProductTax({ product_id: "p-soja", product_name: "Soja" });

  function serve(patch?: () => Response | Promise<Response>, products = [soja, milho, feijao], taxes = [sojaTax]) {
    server.use(
      http.get("/products", ({ response }) => response(200).json(pageOf(products))),
      http.get("/product-taxes", ({ response }) => response(200).json(pageOf(taxes))),
      http.patch("/product-taxes/{product_id}", async ({ response }) =>
        patch ? patch() : response(200).json({ data: sojaTax }),
      ),
    );
  }

  async function openInform(name: string) {
    await userEvent.click(await screen.findByRole("button", { name: `Ações de ${name}` }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Informar NCM" }));
    return screen.findByRole("dialog", { name: `Dados fiscais de ${name}` });
  }

  it("searches without accents or capitals", async () => {
    serve();
    renderPage(<ProductTaxesPage />, { searchParams: "?busca=FEIJAO" });

    const table = await screen.findByRole("table", { name: "Dados fiscais dos produtos" });
    expect(within(table).getAllByRole("row")).toHaveLength(2);
    expect(table).toHaveTextContent("Feijão");
  });

  it("counts one product in the singular and drops the missing count when all have an NCM", async () => {
    serve(undefined, [soja], [sojaTax]);
    renderPage(<ProductTaxesPage />);

    expect(await screen.findByText("1 produto")).toBeInTheDocument();
    expect(screen.queryByText(/sem NCM/)).toBeNull();
  });

  it("writes the unit in capitals up to 6 characters and asks for it", async () => {
    serve();
    renderPage(<ProductTaxesPage />);

    const dialog = await openInform("Milho");
    const unit = within(dialog).getByRole("textbox", { name: "Unidade na nota" });
    expect(unit).toHaveAttribute("maxlength", "6");
    await userEvent.clear(unit);
    await userEvent.type(unit, "saca");
    expect(unit).toHaveValue("SACA");
    await userEvent.clear(unit);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "NCM" }), "10059010");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    expect(await within(dialog).findByText("Informe a unidade da nota.")).toBeInTheDocument();
  });

  it("explains the NCM and the unit and ties the helpers to the fields", async () => {
    serve();
    renderPage(<ProductTaxesPage />);

    const dialog = await openInform("Milho");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "NCM" }), "10059010");
    expect(within(dialog).getByRole("textbox", { name: "NCM" })).toHaveAccessibleDescription(
      "Os 8 números que o seu contador informa para este produto.",
    );
    expect(within(dialog).getByRole("textbox", { name: "Unidade na nota" })).toHaveAccessibleDescription(
      "A nota leva a quantidade em quilos. Mude só se o seu contador pedir.",
    );
  });

  it("shows a removed product as an alert inside the dialog and reads the list again", async () => {
    serve(() => Response.json(errorBody("not_found", "O produto não foi encontrado."), { status: 404 }));
    renderPage(<ProductTaxesPage />);

    const dialog = await openInform("Milho");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "NCM" }), "10059010");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("O produto não foi encontrado.");
  });

  it("toasts the gateway failure of a save and keeps what was typed", async () => {
    const error = vi.spyOn(notify, "error");
    serve(() => Response.json(errorBody("gateway_error", "Não foi possível ler o estoque."), { status: 502 }));
    renderPage(<ProductTaxesPage />);

    const dialog = await openInform("Milho");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "NCM" }), "10059010");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Não foi possível ler o estoque."));
    expect(within(dialog).getByRole("textbox", { name: "NCM" })).toHaveValue("1005.90.10");
  });

  it("keeps what was typed after a network failure", async () => {
    const error = vi.spyOn(notify, "error");
    serve(() => Response.error());
    renderPage(<ProductTaxesPage />);

    const dialog = await openInform("Milho");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "NCM" }), "10059010");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(within(dialog).getByRole("textbox", { name: "NCM" })).toHaveValue("1005.90.10");
  });

  it("says Salvando… and disables the fields while it saves", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    serve(async () => {
      await hold;
      return Response.json({ data: sojaTax });
    });
    renderPage(<ProductTaxesPage />);

    const dialog = await openInform("Milho");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "NCM" }), "10059010");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    expect(await within(dialog).findByRole("button", { name: "Salvando…" })).toBeDisabled();
    expect(within(dialog).getByRole("textbox", { name: "NCM" })).toBeDisabled();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("closes the dialog with Escape and gives the focus back to the actions button", async () => {
    serve();
    renderPage(<ProductTaxesPage />);

    const trigger = await screen.findByRole("button", { name: "Ações de Milho" });
    await userEvent.click(trigger);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Informar NCM" }));
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("offers no editing to a member who only reads, and no product link without product:read", async () => {
    serve();
    renderPage(<ProductTaxesPage />, { membership: restrictedTo("product_tax:read") });

    const table = await screen.findByRole("table", { name: "Dados fiscais dos produtos" });
    expect(table).toHaveTextContent("Soja");
    expect(within(table).queryByRole("link")).toBeNull();
    expect(screen.queryByRole("button", { name: /Ações de/ })).toBeNull();
  });

  it("offers the history to a member with change_record:read", async () => {
    serve();
    renderPage(<ProductTaxesPage />, { membership: restrictedTo("product_tax:read", "product:read", "change_record:read") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Soja" }));
    expect(await screen.findByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes?entidade=product_tax&registro=p-soja",
    );
    expect(screen.queryByRole("menuitem", { name: "Editar dados fiscais" })).toBeNull();
    expect(screen.getByRole("menuitem", { name: "Ver produto" })).toHaveAttribute("href", "/estoque/produtos/p-soja");
  });

  it("shows ForbiddenState when the API refuses the fiscal data with 403", async () => {
    server.use(
      http.get("/products", ({ response }) => response(200).json(pageOf([soja]))),
      http.get("/product-taxes", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ProductTaxesPage />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows the catalogue failure as the list's error", async () => {
    server.use(
      http.get("/products", ({ response }) =>
        response(500).json(errorBody("internal", "Não foi possível ler o estoque.")),
      ),
      http.get("/product-taxes", ({ response }) => response(200).json(pageOf([sojaTax]))),
    );
    renderPage(<ProductTaxesPage />);

    expect(await screen.findByText("Não foi possível ler o estoque.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});

describe("the product dialog on opening", () => {
  beforeEach(() => setLocation("/fiscal/produtos"));

  it("does not show a validation error before the person typed anything", async () => {
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json(pageOf([aProduct({ id: "p-milho", name: "Milho", category: "grain", subcategory: "corn" })])),
      ),
      http.get("/product-taxes", ({ response }) => response(200).json(pageOf([aProductTax({ product_id: "p-soja" })]))),
    );
    renderPage(<ProductTaxesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Milho" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Informar NCM" }));
    const dialog = await screen.findByRole("dialog", { name: "Dados fiscais de Milho" });

    expect(within(dialog).getByRole("textbox", { name: "NCM" })).toHaveFocus();
    expect(within(dialog).queryByText("Informe o NCM.")).toBeNull();
    expect(within(dialog).getByRole("textbox", { name: "NCM" })).not.toHaveAttribute("aria-invalid", "true");
  });
});
