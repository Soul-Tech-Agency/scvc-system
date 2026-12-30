import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody, pageOf } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aTaxRule, nonTaxpayer, ruralProducer, taxpayer } from "../test/factories";
import { renderPage } from "../test/helpers";
import { TaxRuleCreatePage, TaxRuleEditPage, scopeConflictText, suggestedName } from "./tax-rule-form";
import { TaxRulesPage, countText, missingText } from "./tax-rules-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const ruralIn = aTaxRule();
const taxpayerIn = aTaxRule({
  id: "r2",
  name: "Venda a empresa contribuinte dentro do estado",
  profile_id: taxpayer.id,
  profile_name: taxpayer.name,
});
const taxpayerOut = aTaxRule({
  id: "r3",
  name: "Venda a empresa contribuinte fora do estado",
  profile_id: taxpayer.id,
  profile_name: taxpayer.name,
  destination: "out_of_state",
  cfop: "6101",
});
const cornNonTaxpayer = aTaxRule({
  id: "r4",
  name: "Venda de milho a não contribuinte",
  profile_id: nonTaxpayer.id,
  profile_name: nonTaxpayer.name,
  ncm: "10059010",
});

function serveRules(rules = [ruralIn, taxpayerIn, taxpayerOut, cornNonTaxpayer]) {
  let current = rules;
  server.use(
    http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([taxpayer, nonTaxpayer, ruralProducer]))),
    http.get("/tax-rules", ({ response }) => response(200).json(pageOf(current))),
  );
  return { set: (next: typeof rules) => (current = next) };
}

beforeEach(() => resetNavigation());

describe("tax rule texts", () => {
  it("counts the combinations", () => {
    expect(countText(4, 6)).toBe("4 de 6 combinações têm regra");
    expect(countText(6, 6)).toBe("Todas as combinações têm regra");
    expect(missingText(1)).toBe("Falta a regra para 1 combinação. Uma venda para ela não recebe nota fiscal.");
    expect(missingText(2)).toBe("Faltam regras para 2 combinações. Uma venda para elas não recebe nota fiscal.");
  });

  it("suggests the name from the scope", () => {
    const scope = { operation: "sale", profile_id: "x", destination: "in_state", ncm: "" };
    expect(suggestedName(scope, "Produtor rural")).toBe("Venda a produtor rural dentro do estado");
    expect(suggestedName({ ...scope, ncm: "10059010", destination: "out_of_state" }, "Não contribuinte")).toBe(
      "Venda de 1005.90.10 a não contribuinte fora do estado",
    );
    expect(suggestedName({ ...scope, destination: null }, "Produtor rural")).toBeNull();
  });

  it("names the rule that already holds a scope", () => {
    expect(scopeConflictText(cornNonTaxpayer)).toBe(
      "Já existe uma regra para Não contribuinte, dentro do estado e o NCM 1005.90.10: Venda de milho a não contribuinte.",
    );
  });
});

describe("TaxRulesPage", () => {
  it("shows ForbiddenState without tax_rule:read", () => {
    renderPage(<TaxRulesPage />, { membership: restrictedTo("invoice:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows the grid with what is missing", async () => {
    serveRules();
    renderPage(<TaxRulesPage />);

    const grid = await screen.findByRole("table", { name: "Regras fiscais da venda, por tipo de cliente e destino" });
    expect(screen.getByText("3 de 6 combinações têm regra")).toBeInTheDocument();
    expect(screen.getByText("Faltam regras para 3 combinações. Uma venda para elas não recebe nota fiscal.")).toBeInTheDocument();
    const taxpayerRow = within(grid).getByRole("row", { name: /Empresa contribuinte do ICMS/ });
    expect(within(taxpayerRow).getByRole("rowheader")).toHaveTextContent("Do sistema");
    expect(within(taxpayerRow).getByRole("link", { name: "Venda a empresa contribuinte fora do estado" })).toHaveAttribute(
      "href",
      "/fiscal/regras/r3",
    );
    expect(taxpayerRow).toHaveTextContent("CFOP 6101");
    const nonTaxpayerRow = within(grid).getByRole("row", { name: /Não contribuinte/ });
    expect(nonTaxpayerRow).toHaveTextContent("Sem regra");
    expect(within(nonTaxpayerRow).getAllByRole("button", { name: "1 por NCM" })).toHaveLength(1);
    expect(
      within(nonTaxpayerRow).getByRole("link", { name: "Cadastrar regra para Não contribuinte, fora do estado" }),
    ).toHaveAttribute("href", `/fiscal/regras/nova?operacao=sale&perfil=${nonTaxpayer.id}&destino=out_of_state`);

    const ncmTable = screen.getByRole("table", { name: "Regras por NCM" });
    expect(ncmTable).toHaveTextContent("Venda de milho a não contribuinte");
    expect(ncmTable).toHaveTextContent("1005.90.10");
    expect(screen.getByRole("link", { name: "Perfis de cliente: gerenciar" })).toHaveAttribute("href", "/fiscal/perfis");
  });

  it("says when every combination has a rule", async () => {
    const all = [taxpayer, nonTaxpayer, ruralProducer].flatMap((profile) =>
      (["in_state", "out_of_state"] as const).map((destination) =>
        aTaxRule({ id: `${profile.id}-${destination}`, name: `${profile.name} ${destination}`, profile_id: profile.id, destination }),
      ),
    );
    serveRules(all);
    renderPage(<TaxRulesPage />);

    expect(await screen.findByText("Todas as combinações têm regra")).toBeInTheDocument();
    expect(screen.queryByText(/Faltam regras/)).toBeNull();
  });

  it("shows the empty text when there is no rule", async () => {
    serveRules([]);
    renderPage(<TaxRulesPage />);

    expect(await screen.findByText("Nenhuma regra fiscal ainda")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: /Cadastrar regra para/ })).toHaveLength(6);
    expect(
      screen.getByText("Nenhuma regra por NCM. Use quando o seu contador disser que uma cultura tem tributação diferente."),
    ).toBeInTheDocument();
  });

  it("filters the NCM table from a cell and moves focus to it", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveRules();
    renderPage(<TaxRulesPage />, { onUrlUpdate });

    await userEvent.click(await screen.findByRole("button", { name: "1 por NCM" }));

    expect(await screen.findByRole("button", { name: "Só: Não contribuinte, Dentro do estado (remover filtro)" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Regras por NCM" })).toHaveFocus());
    const url = new URLSearchParams(onUrlUpdate.mock.lastCall?.[0].queryString);
    expect(url.get("perfil")).toBe(nonTaxpayer.id);
    expect(url.get("destino")).toBe("in_state");
  });

  it("removes a rule and shows the empty cell", async () => {
    const success = vi.spyOn(notify, "success");
    const { set } = serveRules();
    server.use(
      http.delete("/tax-rules/{id}", ({ response }) => {
        set([taxpayerIn, taxpayerOut, cornNonTaxpayer]);
        return response(200).json({ data: ruralIn });
      }),
    );
    renderPage(<TaxRulesPage />);

    await userEvent.click(await screen.findByRole("button", { name: `Ações da regra ${ruralIn.name}` }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: `Remover a regra ${ruralIn.name}?` });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Regra removida."));
    expect(await screen.findByText("2 de 6 combinações têm regra")).toBeInTheDocument();
  });

  it("lists the rules without the grid when the profiles cannot be read", async () => {
    serveRules();
    renderPage(<TaxRulesPage />, { membership: restrictedTo("tax_rule:read") });

    expect(
      await screen.findByText(
        "Você não tem permissão para ver os perfis de cliente, então a grade não pode mostrar o que falta.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: /por tipo de cliente/ })).toBeNull();
    expect(screen.getByRole("table", { name: "Regras fiscais" })).toHaveTextContent(ruralIn.name);
    expect(screen.queryByRole("link", { name: "Nova regra" })).toBeNull();
  });

  it("shows one block per profile on a phone", async () => {
    setViewportWidth(360);
    serveRules();
    renderPage(<TaxRulesPage />);

    const block = await screen.findByRole("region", { name: "Produtor rural" });
    expect(within(block).getByText("Dentro do estado")).toBeInTheDocument();
    expect(within(block).getByRole("link", { name: "Cadastrar regra para Produtor rural, fora do estado" })).toBeInTheDocument();
  });

  it("shows the API's message when the list fails", async () => {
    server.use(
      http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([taxpayer]))),
      http.get("/tax-rules", ({ response }) => response(422).json(errorBody("invalid", "Operação inválida."))),
    );
    renderPage(<TaxRulesPage />);

    expect(await screen.findByText("Operação inválida.")).toBeInTheDocument();
  });
});

async function pick(name: string, option: RegExp) {
  await userEvent.click(screen.getByRole("combobox", { name }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

const CODE_ONLY = /a nota sai só com o código 51 do ICMS/;

describe("the taxes of a rule", () => {
  it("registers a rule with the taxes the accountant typed", async () => {
    const success = vi.spyOn(notify, "success");
    let body: unknown = null;
    serveRules([]);
    server.use(
      http.post("/tax-rules", async ({ request, response }) => {
        body = await request.json();
        return response(201).json({ data: ruralIn });
      }),
    );
    renderPage(<TaxRuleCreatePage operation="sale" profile={ruralProducer.id} destination="in_state" />);

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Nome da regra" })).toHaveValue("Venda a produtor rural dentro do estado"),
    );
    await userEvent.type(screen.getByRole("textbox", { name: "Natureza da operação" }), "Venda de produção");
    await userEvent.type(screen.getByRole("textbox", { name: "CFOP" }), "5101");
    await pick("CST do ICMS", /^51 · /);
    expect(screen.getByText(CODE_ONLY)).toBeInTheDocument();
    await pick("Origem da mercadoria", /^0 · /);
    await pick("Modalidade da base de cálculo do ICMS (opcional)", /^3 · /);
    expect(screen.queryByText(CODE_ONLY)).toBeNull();
    await userEvent.type(screen.getByRole("textbox", { name: "Alíquota do ICMS" }), "12");
    await userEvent.type(screen.getByRole("textbox", { name: "Diferimento do ICMS" }), "100");
    await pick("CST do PIS", /^01 · /);
    await userEvent.type(screen.getByRole("textbox", { name: "Alíquota do PIS" }), "1.65");
    expect(screen.getByRole("textbox", { name: "Alíquota do PIS" })).toHaveValue("1,65");
    await pick("CST da COFINS", /^06 · /);
    expect(screen.queryByRole("textbox", { name: "Alíquota da COFINS" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar regra" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Regra cadastrada."));
    expect(body).toEqual({
      operation: "sale",
      profile_id: ruralProducer.id,
      destination: "in_state",
      ncm: null,
      name: "Venda a produtor rural dentro do estado",
      nature: "Venda de produção",
      cfop: "5101",
      additional_info: null,
      taxes: {
      icms: { cst: "51", origin: "0", base_mode: "3", rate: "12", deferral: "100" },
      pis: { cst: "01", rate: "1.65" },
      cofins: { cst: "06" },
    },
    });
    expect(router.push).toHaveBeenCalledWith("/fiscal/regras");
  });

  it("warns that a saved rule with ICMS 90 and no base goes out with the code only", async () => {
    const rule = aTaxRule({ taxes: { icms: { cst: "90", origin: "0" } } as never });
    serveRules([rule]);
    server.use(http.get("/tax-rules/{id}", ({ response }) => response(200).json({ data: rule })));
    renderPage(<TaxRuleEditPage id={rule.id} />, { membership: restrictedTo("tax_rule:read") });

    expect(await screen.findByText(/^Sem a base e a alíquota, a nota sai só com o código 90 do ICMS/)).toBeInTheDocument();
  });

  it("says in the grid and on the rule which taxes are missing", async () => {
    const rule = aTaxRule({
      current_version: {
        id: "v1",
        rule_id: ruralIn.id,
        valid_from: null,
        nature: ruralIn.nature ?? "Venda de produção rural",
        cfop: ruralIn.cfop ?? "5101",
        additional_info: null,
        taxes: {},
        pending_taxes: ["taxes.icms.cst", "taxes.pis.cst"],
        created_at: "2026-10-02T12:00:00Z",
      },
    });
    serveRules([rule]);
    const { unmount } = renderPage(<TaxRulesPage />);
    expect(await screen.findByText("Faltam os tributos. Abra a regra para preencher.")).toBeInTheDocument();
    unmount();

    server.use(http.get("/tax-rules/{id}", ({ response }) => response(200).json({ data: rule })));
    renderPage(<TaxRuleEditPage id={rule.id} />);
    expect(
      await screen.findByText(
        "As notas desta regra não são emitidas enquanto faltar: CST do ICMS, CST do PIS. Preencha em Tributos.",
      ),
    ).toBeInTheDocument();
  });
});

describe("TaxRuleCreatePage", () => {
  it("fills the scope from a cell, suggests the name, and suggests no tax", async () => {
    serveRules();
    renderPage(<TaxRuleCreatePage operation="sale" profile={ruralProducer.id} destination="out_of_state" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Nova regra fiscal" })).toBeInTheDocument();
    expect(screen.getByText("Preencha com os dados do seu contador. O sistema não sugere códigos nem alíquotas.")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Nome da regra" })).toHaveValue("Venda a produtor rural fora do estado"),
    );
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Natureza da operação" })).toHaveFocus());
    for (const name of ["CST do ICMS", "Origem da mercadoria", "CST do PIS", "CST da COFINS"]) {
      expect(screen.getByRole("combobox", { name })).toHaveTextContent("Escolha");
    }
    expect(screen.getByRole("button", { name: "Cadastrar regra" })).toBeEnabled();

    await userEvent.click(screen.getByRole("button", { name: "Trocar" }));
    expect(screen.getByRole("combobox", { name: "Tipo de cliente" })).toHaveTextContent("Produtor rural");
    expect(screen.getByRole("radio", { name: "Fora do estado" })).toBeChecked();
  });

  it("keeps the name once the person types it", async () => {
    serveRules();
    renderPage(<TaxRuleCreatePage />);

    const name = await screen.findByRole("textbox", { name: "Nome da regra" });
    await userEvent.type(name, "Minha regra");
    await userEvent.click(screen.getByRole("radio", { name: "Dentro do estado" }));
    expect(name).toHaveValue("Minha regra");
  });

  it("shows ForbiddenState without tax_rule:create", () => {
    renderPage(<TaxRuleCreatePage />, { membership: restrictedTo("tax_rule:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("TaxRuleEditPage", () => {
  function serveRule(rule = ruralIn) {
    const bodies: unknown[] = [];
    serveRules();
    server.use(
      http.get("/tax-rules/{id}", ({ response }) => response(200).json({ data: rule })),
      http.patch("/tax-rules/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: rule });
      }),
    );
    return bodies;
  }

  it("saves only what changed", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    expect(await screen.findByRole("heading", { level: 1, name: ruralIn.name })).toBeInTheDocument();
    expect(screen.getByText("Mudar esta regra vale para as próximas notas. As notas já emitidas não mudam.")).toBeInTheDocument();
    const cfop = screen.getByRole("textbox", { name: "CFOP" });
    await userEvent.clear(cfop);
    await userEvent.type(cfop, "51a02");
    expect(cfop).toHaveValue("5102");
    await userEvent.type(screen.getByRole("textbox", { name: "Texto legal da nota (opcional)" }), "Diferimento do ICMS.");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ cfop: "5102", additional_info: "Diferimento do ICMS." }]);
    expect(router.push).toHaveBeenCalledWith("/fiscal/regras");
  });

  it("shows the rule on one page with the sections of the registration, without steps or a draft", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    await screen.findByRole("heading", { level: 1, name: ruralIn.name });
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual([
      "A que se aplica",
      "O que sai na nota",
      "Tributos",
    ]);
    const output = screen.getByRole("region", { name: "O que sai na nota" });
    expect(within(output).getByRole("textbox", { name: "Nome da regra" })).toHaveValue(ruralIn.name);
    expect(within(output).getByRole("textbox", { name: "CFOP" })).toHaveValue(ruralIn.cfop);
    const taxes = screen.getByRole("region", { name: "Tributos" });
    expect(taxes).toHaveTextContent("Preencha com os dados do seu contador.");
    expect(within(taxes).getByRole("combobox", { name: "CST do ICMS" })).toHaveTextContent("Escolha");
    expect(screen.queryByText(/Etapa \d de \d/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Continuar" })).toBeNull();

    await userEvent.type(within(output).getByRole("textbox", { name: "Natureza da operação" }), " X");
    window.dispatchEvent(new Event("pagehide"));
    expect(window.sessionStorage.length).toBe(0);
  });

  it("validates the CFOP and the nature", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    const cfop = await screen.findByRole("textbox", { name: "CFOP" });
    await userEvent.clear(cfop);
    await userEvent.type(cfop, "51");
    await userEvent.clear(screen.getByRole("textbox", { name: "Natureza da operação" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Informe o CFOP com 4 números.")).toBeInTheDocument();
    expect(screen.getByText("Informe a natureza da operação.")).toBeInTheDocument();
  });

  it("names the rule that holds the scope on tax_rule_scope_in_use", async () => {
    serveRule();
    server.use(
      http.patch("/tax-rules/{id}", ({ response }) =>
        response(409).json(
          errorBody(
            "tax_rule_scope_in_use",
            "Já existe uma regra fiscal para esta operação, perfil, destino e NCM. Altere a que existe.",
          ),
        ),
      ),
    );
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    await userEvent.click(await screen.findByRole("combobox", { name: "Tipo de cliente" }));
    await userEvent.click(await screen.findByRole("option", { name: /Não contribuinte/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "NCM (opcional)" }), "10059010");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "Já existe uma regra para Não contribuinte, dentro do estado e o NCM 1005.90.10: Venda de milho a não contribuinte.",
    );
    expect(within(alert).getByRole("link", { name: "Abrir a regra" })).toHaveAttribute("href", "/fiscal/regras/r4");
  });

  it("puts a taken name under the name", async () => {
    serveRule();
    server.use(
      http.patch("/tax-rules/{id}", ({ response }) =>
        response(409).json(errorBody("tax_rule_name_in_use", "Já existe uma regra fiscal com este nome nesta companhia.")),
      ),
    );
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome da regra" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Já existe uma regra fiscal com este nome nesta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome da regra" })).toHaveFocus());
  });

  it("is read-only without tax_rule:update", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />, { membership: restrictedTo("tax_rule:read", "tax_profile:read") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("Venda de produção do estabelecimento")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).toBeNull();
  });

  it("removes the rule from its page", async () => {
    const success = vi.spyOn(notify, "success");
    serveRule();
    server.use(http.delete("/tax-rules/{id}", ({ response }) => response(200).json({ data: ruralIn })));
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    await userEvent.click(await screen.findByRole("button", { name: "Remover regra" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Regra removida."));
    expect(router.push).toHaveBeenCalledWith("/fiscal/regras");
  });

  it("shows the not-found state", async () => {
    serveRules();
    server.use(
      http.get("/tax-rules/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<TaxRuleEditPage id="x" />);

    expect(await screen.findByRole("link", { name: "Voltar para regras fiscais" })).toHaveAttribute("href", "/fiscal/regras");
  });
});
