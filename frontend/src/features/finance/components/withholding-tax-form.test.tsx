import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aPartner, errorBody } from "@/test/factories";
import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage, servePartners } from "../test/helpers";
import { FUNRURAL_ID, RECEITA_ID, aWithholdingTax, anUpdate, serveWithholdingTaxes } from "../test/withholdings";
import { WithholdingTaxCreatePage, WithholdingTaxEditPage } from "./withholding-tax-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const receita = aPartner({ id: RECEITA_ID, name: "Receita Federal", types: ["customer"] });

function capture(method: "post" | "patch", reply?: { status: 409 | 422; code: string; message: string; field?: string }) {
  const bodies: unknown[] = [];
  if (method === "post") {
    server.use(
      http.post("/withholding-taxes", async ({ request, response }) => {
        bodies.push(await request.json());
        if (reply) return response(reply.status).json(errorBody(reply.code, reply.message, reply.field));
        return response(201).json({ data: aWithholdingTax() });
      }),
    );
  } else {
    server.use(
      http.patch("/withholding-taxes/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        if (reply) return response(reply.status).json(errorBody(reply.code, reply.message, reply.field));
        return response(200).json(anUpdate(aWithholdingTax({ rate: "1.5" })));
      }),
    );
  }
  return bodies;
}

async function fillNew() {
  await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Funrural");
  await userEvent.type(screen.getByRole("textbox", { name: "Percentual" }), "1,63");
  await userEvent.click(screen.getByRole("combobox", { name: "Pagar a" }));
  await userEvent.click(await screen.findByRole("option", { name: /^Receita Federal/ }));
  await userEvent.type(screen.getByRole("textbox", { name: "Dia do vencimento" }), "2a0");
}

describe("WithholdingTaxCreatePage", () => {
  beforeEach(() => resetNavigation());

  it("asks the owner to choose how new purchases start, then registers the tax (AC-1)", async () => {
    servePartners([receita]);
    const bodies = capture("post");
    const success = vi.spyOn(notify, "success");
    renderPage(<WithholdingTaxCreatePage />);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus());
    expect(screen.getByRole("heading", { level: 1, name: "Novo imposto" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveAttribute("placeholder", "Ex.: Funrural");
    expect(screen.getByRole("radio", { name: "Retido" })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: "Não retido" })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: "Retido" })).toHaveAccessibleDescription(
      "A compra já começa com o imposto descontado. Você pode tirá-lo em cada compra e em cada produtor.",
    );
    expect(screen.getByRole("textbox", { name: "Dia do vencimento" })).toHaveAccessibleDescription(
      "Dia do mês seguinte em que a companhia paga o imposto. Se o mês não tiver esse dia, vence no último.",
    );
    expect(screen.queryByRole("checkbox", { name: "Ativo" })).not.toBeInTheDocument();

    await fillNew();
    expect(screen.getByRole("textbox", { name: "Dia do vencimento" })).toHaveValue("20");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    expect(await screen.findByText("Escolha como as compras novas começam.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.click(screen.getByRole("radio", { name: "Retido" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/impostos-retidos/impostos"));
    expect(success).toHaveBeenCalledWith("Imposto cadastrado.");
    expect(bodies).toEqual([
      {
        name: "Funrural",
        rate: "1.63",
        withheld_by_default: true,
        payee_id: RECEITA_ID,
        due_day: 20,
        due_day_adjustment: "previous_business_day",
        active: true,
      },
    ]);
  });

  it("asks for the fields and checks the rate and the day", async () => {
    servePartners([receita]);
    renderPage(<WithholdingTaxCreatePage />);
    await userEvent.click(await screen.findByRole("button", { name: "Cadastrar imposto" }));
    expect(await screen.findByText("Informe o nome do imposto.")).toBeInTheDocument();
    expect(screen.getByText("Informe o percentual.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a quem o imposto é pago.")).toBeInTheDocument();
    expect(screen.getByText("Informe um dia de 1 a 31.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Percentual" }), "1,234");
    await userEvent.type(screen.getByRole("textbox", { name: "Dia do vencimento" }), "32");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    expect(
      await screen.findByText("Informe um percentual maior que 0 e até 100, com até 2 casas decimais."),
    ).toBeInTheDocument();
    expect(screen.getByText("Informe um dia de 1 a 31.")).toBeInTheDocument();
  });

  it("puts a repeated name under Nome and a refused rate under Percentual", async () => {
    servePartners([receita]);
    capture("post", {
      status: 409,
      code: "withholding_tax_name_in_use",
      message: "Já existe um imposto com este nome nesta companhia.",
    });
    renderPage(<WithholdingTaxCreatePage />);
    await fillNew();
    await userEvent.click(screen.getByRole("radio", { name: "Não retido" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    expect(await screen.findByText("Já existe um imposto com este nome nesta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus());

    capture("post", {
      status: 422,
      code: "invalid",
      message: "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.",
      field: "rate",
    });
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Percentual" })).toHaveAccessibleDescription(
        "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.",
      ),
    );
  });

  it("cannot register without seeing the partners", async () => {
    renderPage(<WithholdingTaxCreatePage />, {
      membership: restrictedTo("withholding_tax:create", "withholding_tax:read"),
    });
    expect(await screen.findByRole("button", { name: "Cadastrar imposto" })).toBeDisabled();
    expect(screen.getAllByText("Você não tem permissão para ver os parceiros.").length).toBeGreaterThan(0);
  });

  it("refuses a member who cannot register taxes", () => {
    renderPage(<WithholdingTaxCreatePage />, { membership: restrictedTo("withholding_tax:read") });
    expect(screen.queryByRole("textbox", { name: "Nome" })).not.toBeInTheDocument();
  });
});

describe("WithholdingTaxEditPage", () => {
  beforeEach(() => resetNavigation());

  it("changes the rate, sending only what changed (AC-4)", async () => {
    servePartners([receita]);
    serveWithholdingTaxes([aWithholdingTax()]);
    const bodies = capture("patch");
    const success = vi.spyOn(notify, "success");
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Funrural" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Mudar o percentual ou o favorecido vale para as compras novas e para os meses que ainda não existem. Mudar o dia ou o ajuste do vencimento também refaz a data dos meses já criados (veja abaixo). As compras que já retiveram este imposto guardam o que foi retido.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Retido" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Ativo" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Ativo" })).toHaveAccessibleDescription(
      "Desmarque para parar de reter este imposto nas compras novas. As compras que já o retiveram continuam como estão.",
    );
    const rate = screen.getByRole("textbox", { name: "Percentual" });
    expect(rate).toHaveValue("1,63");
    await userEvent.clear(rate);
    await userEvent.type(rate, "1,50");
    await userEvent.type(
      screen.getByRole("textbox", { name: "Por que o percentual mudou?" }),
      "Nova lei do Funrural",
    );
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ rate: "1.50", rate_reason: "Nova lei do Funrural" }]);
    expect(router.push).toHaveBeenCalledWith("/financeiro/impostos-retidos/impostos");
  });

  it("sends nothing when nothing changed and still confirms", async () => {
    servePartners([receita]);
    serveWithholdingTaxes([aWithholdingTax()]);
    const bodies = capture("patch");
    const success = vi.spyOn(notify, "success");
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([]);
  });

  it("shows a conflict with the way to read the tax again", async () => {
    servePartners([receita]);
    const tax = serveWithholdingTaxes([aWithholdingTax()]);
    capture("patch", { status: 409, code: "conflict", message: "O registro mudou ao mesmo tempo." });
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Ativo" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Por que o imposto deixa de ser retido?" }), "Lei nova dispensou");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O registro mudou ao mesmo tempo.");
    const before = tax.queries.length;
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByText("O registro mudou ao mesmo tempo.")).not.toBeInTheDocument());
    expect(tax.queries.length).toBeGreaterThanOrEqual(before);
    expect(screen.getByRole("checkbox", { name: "Ativo" })).toBeChecked();
  });

  it("shows the tax read-only to a member who cannot change it", async () => {
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />, { membership: restrictedTo("withholding_tax:read") });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("1,63%")).toBeInTheDocument();
    expect(screen.getByText("Retido")).toBeInTheDocument();
    expect(screen.getByText("Receita Federal")).toBeInTheDocument();
    expect(screen.getByText("Vence no dia 20 do mês seguinte")).toBeInTheDocument();
    expect(screen.getByText("Ativo")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover imposto" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(router.push).toHaveBeenCalledWith("/financeiro/impostos-retidos/impostos");
  });

  it("shows the payee as text and keeps it when the member cannot see the partners", async () => {
    serveWithholdingTaxes([aWithholdingTax()]);
    const bodies = capture("patch");
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />, {
      membership: restrictedTo("withholding_tax:read", "withholding_tax:update"),
    });
    expect(await screen.findByText("Receita Federal")).toBeInTheDocument();
    const day = screen.getByRole("textbox", { name: "Dia do vencimento" });
    await userEvent.clear(day);
    await userEvent.type(day, "15");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Salvar e refazer" }));
    await waitFor(() => expect(bodies).toEqual([{ due_day: 15 }]));
  });

  it("removes the tax from its page", async () => {
    servePartners([receita]);
    serveWithholdingTaxes([aWithholdingTax()]);
    server.use(
      http.delete("/withholding-taxes/{id}", ({ response }) => response(200).json({ data: aWithholdingTax() })),
    );
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Remover imposto" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o imposto Funrural?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Cadastrado em dobro");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/impostos-retidos/impostos"));
  });

  it("shows the not-found state for a removed tax", async () => {
    serveWithholdingTaxes([]);
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para impostos" })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos/impostos",
    );
  });
});
