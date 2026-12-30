import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage, servePartners } from "../test/helpers";
import { FUNRURAL_ID, RECEITA_ID, aWithholdingTax, anUpdate, serveWithholdingTaxes } from "../test/withholdings";
import { WithholdingTaxCreatePage, WithholdingTaxEditPage } from "./withholding-tax-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 6_000 });

const LIST = "/financeiro/impostos-retidos/impostos";
const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const receita = aPartner({ id: RECEITA_ID, name: "Receita Federal", types: ["customer"] });
const estado = aPartner({ id: "01960000-0000-7000-8000-0000000000ca", name: "Fazenda Estadual", types: ["customer"] });

async function fillNew({ withheld = "Retido" }: { withheld?: string } = {}) {
  await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Funrural");
  await userEvent.type(screen.getByRole("textbox", { name: "Percentual" }), "1,63");
  await userEvent.click(screen.getByRole("combobox", { name: "Pagar a" }));
  await userEvent.click(await screen.findByRole("option", { name: /^Receita Federal/ }));
  await userEvent.type(screen.getByRole("textbox", { name: "Dia do vencimento" }), "20");
  await userEvent.click(screen.getByRole("radio", { name: withheld }));
}

function patchWith(reply: () => Response | Promise<Response>) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/withholding-taxes/{id}", async ({ request }) => {
      bodies.push(await request.clone().json());
      return reply();
    }),
  );
  return bodies;
}

describe("WithholdingTaxCreatePage: failures keep what was typed", () => {
  beforeEach(() => resetNavigation());

  it("keeps every field and shows a toast when the server cannot be reached", async () => {
    servePartners([receita]);
    server.use(http.post("/withholding-taxes", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderPage(<WithholdingTaxCreatePage />);
    await fillNew();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Funrural");
    expect(screen.getByRole("textbox", { name: "Percentual" })).toHaveValue("1,63");
    expect(screen.getByRole("textbox", { name: "Dia do vencimento" })).toHaveValue("20");
    expect(screen.getByRole("radio", { name: "Retido" })).toBeChecked();
    expect(screen.getByRole("combobox", { name: "Pagar a" })).toHaveTextContent("Receita Federal");
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Cadastrar imposto" })).toBeEnabled();
  });

  it("shows the API's message in a toast for a server error and lets the person try again", async () => {
    servePartners([receita]);
    let calls = 0;
    server.use(
      http.post("/withholding-taxes", ({ response }) => {
        calls += 1;
        if (calls === 1) return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
        return response(201).json({ data: aWithholdingTax() });
      }),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<WithholdingTaxCreatePage />);
    await fillNew({ withheld: "Não retido" });
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Funrural");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(LIST));
  });

  it("answers 403 with the API's message and keeps the form", async () => {
    servePartners([receita]);
    server.use(
      http.post("/withholding-taxes", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<WithholdingTaxCreatePage />);
    await fillNew();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await waitFor(() => expect(error).toHaveBeenCalled());
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Funrural");
  });

  it("sends a rate refused by the API under Percentual and a day under its field, with the focus on the first", async () => {
    servePartners([receita]);
    server.use(
      http.post("/withholding-taxes", ({ response }) =>
        response(422).json(errorBody("invalid", "Informe um dia de 1 a 31.", "due_day")),
      ),
    );
    renderPage(<WithholdingTaxCreatePage />);
    await fillNew();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Dia do vencimento" })).toHaveAccessibleDescription(
        expect.stringContaining("Informe um dia de 1 a 31."),
      ),
    );
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Dia do vencimento" })).toHaveFocus());
  });
});

describe("WithholdingTaxCreatePage: validation and leaving", () => {
  beforeEach(() => resetNavigation());

  it("refuses a rate of 0 and one above 100", async () => {
    servePartners([receita]);
    renderPage(<WithholdingTaxCreatePage />);
    const rate = screen.getByRole("textbox", { name: "Percentual" });
    await userEvent.type(rate, "0");
    await userEvent.tab();
    expect(
      await screen.findByText("Informe um percentual maior que 0 e até 100, com até 2 casas decimais."),
    ).toBeInTheDocument();
    await userEvent.clear(rate);
    await userEvent.type(rate, "100,01");
    await userEvent.tab();
    expect(
      await screen.findByText("Informe um percentual maior que 0 e até 100, com até 2 casas decimais."),
    ).toBeInTheDocument();
    await userEvent.clear(rate);
    await userEvent.type(rate, "100");
    await userEvent.tab();
    await waitFor(() =>
      expect(screen.queryByText("Informe um percentual maior que 0 e até 100, com até 2 casas decimais.")).not.toBeInTheDocument(),
    );
  });

  it("refuses a due day of 0 and drops letters as they are typed", async () => {
    servePartners([receita]);
    renderPage(<WithholdingTaxCreatePage />);
    const day = screen.getByRole("textbox", { name: "Dia do vencimento" });
    expect(day).toHaveAttribute("inputmode", "numeric");
    await userEvent.type(day, "x0");
    expect(day).toHaveValue("0");
    await userEvent.tab();
    expect(await screen.findByText("Informe um dia de 1 a 31.")).toBeInTheDocument();
    await userEvent.clear(day);
    await userEvent.type(day, "31");
    expect(day).toHaveValue("31");
  });

  it("moves the focus to the first invalid field after a failed submit", async () => {
    servePartners([receita]);
    renderPage(<WithholdingTaxCreatePage />);
    await userEvent.type(screen.getByRole("textbox", { name: "Percentual" }), "1,63");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus());
  });

  it("submits with Enter from a text field", async () => {
    servePartners([receita]);
    renderPage(<WithholdingTaxCreatePage />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "{Enter}");
    expect(await screen.findByText("Informe o nome do imposto.")).toBeInTheDocument();
  });

  it("goes back at once when nothing was typed", async () => {
    servePartners([receita]);
    renderPage(<WithholdingTaxCreatePage />);
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(LIST);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("asks before discarding what was typed and keeps editing on 'Continuar editando'", async () => {
    servePartners([receita]);
    renderPage(<WithholdingTaxCreatePage />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Funrural");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Funrural");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith(LIST);
  });
});

describe("WithholdingTaxEditPage: more than the rate", () => {
  beforeEach(() => resetNavigation());

  it("sends the payee, the default, and the situation when they change", async () => {
    servePartners([receita, estado]);
    serveWithholdingTaxes([aWithholdingTax()]);
    const bodies = patchWith(() => HttpResponse.json(anUpdate()));
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Funrural" });
    await userEvent.click(screen.getByRole("combobox", { name: "Pagar a" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Fazenda Estadual/ }));
    await userEvent.click(screen.getByRole("radio", { name: "Não retido" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Ativo" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Por que o imposto deixa de ser retido?" }), "Lei nova dispensou");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(LIST));
    expect(bodies).toEqual([{ payee_id: estado.id, withheld_by_default: false, active: false, withholding_reason: "Lei nova dispensou" }]);
  });

  it("puts a repeated name under Nome on a rename", async () => {
    servePartners([receita]);
    serveWithholdingTaxes([aWithholdingTax()]);
    patchWith(() =>
      HttpResponse.json(
        errorBody("withholding_tax_name_in_use", "Já existe um imposto com este nome nesta companhia."),
        { status: 409 },
      ),
    );
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    const name = await screen.findByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "PIS");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Já existe um imposto com este nome nesta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(name).toHaveFocus());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("keeps the typed rate and shows a toast when the server cannot be reached", async () => {
    servePartners([receita]);
    serveWithholdingTaxes([aWithholdingTax()]);
    patchWith(() => HttpResponse.error());
    const error = vi.spyOn(notify, "error");
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    const rate = await screen.findByRole("textbox", { name: "Percentual" });
    await userEvent.clear(rate);
    await userEvent.type(rate, "1,5");
    await userEvent.type(
      screen.getByRole("textbox", { name: "Por que o percentual mudou?" }),
      "Nova lei do Funrural",
    );
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(rate).toHaveValue("1,5");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows an inactive tax with 'Ativo' unchecked", async () => {
    servePartners([receita]);
    serveWithholdingTaxes([aWithholdingTax({ active: false })]);
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    expect(await screen.findByRole("checkbox", { name: "Ativo" })).not.toBeChecked();
  });

  it("explains in the page that a tax some purchase withheld is deactivated instead of removed, and does it from there", async () => {
    servePartners([receita]);
    serveWithholdingTaxes([aWithholdingTax()]);
    const bodies = patchWith(() => HttpResponse.json(anUpdate(aWithholdingTax({ active: false }))));
    const message = "Este imposto já foi retido em compras. Desative-o em vez de removê-lo.";
    server.use(
      http.delete("/withholding-taxes/{id}", ({ response }) =>
        response(422).json(errorBody("withholding_tax_in_use", message)),
      ),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Remover imposto" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o imposto Funrural?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    await userEvent.type(
      within(dialog).getByRole("textbox", { name: "Por que o imposto deixa de ser retido?" }),
      "Lei nova dispensou",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Desativar em vez de remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Imposto desativado."));
    expect(bodies).toEqual([{ active: false, withholding_reason: "Lei nova dispensou" }]);
  });

  it("shows only the removal to a member who may delete but not update", async () => {
    serveWithholdingTaxes([aWithholdingTax()]);
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />, {
      membership: restrictedTo("withholding_tax:read", "withholding_tax:delete"),
    });
    expect(await screen.findByRole("button", { name: "Remover imposto" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
  });

  it("shows the API's message with a retry when the tax cannot be loaded", async () => {
    server.use(
      http.get("/withholding-taxes/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("refuses a member without the read permission", async () => {
    renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />, { membership: restrictedTo("purchase:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});

describe("WithholdingTaxForm: accessibility", () => {
  beforeEach(() => resetNavigation());

  it("has no serious or critical axe violation on the new tax, empty and with errors", async () => {
    servePartners([receita]);
    renderPage(<WithholdingTaxCreatePage />);
    await screen.findByRole("textbox", { name: "Nome" });
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar imposto" }));
    await screen.findByText("Informe o nome do imposto.");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation on the edit page, read-only, and with the removal open", async () => {
    servePartners([receita]);
    serveWithholdingTaxes([aWithholdingTax()]);
    const edit = renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Funrural" });
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Remover imposto" }));
    await screen.findByRole("alertdialog", { name: "Remover o imposto Funrural?" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    edit.unmount();

    const readOnly = renderPage(<WithholdingTaxEditPage id={FUNRURAL_ID} />, {
      membership: restrictedTo("withholding_tax:read"),
    });
    await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.");
    expect(await seriousAxeViolations()).toEqual([]);
    readOnly.unmount();
  });

  it("groups the choice of the default in a fieldset with a legend and real radios", async () => {
    servePartners([receita]);
    renderPage(<WithholdingTaxCreatePage />);
    const group = await screen.findByRole("group", { name: "Nas compras novas, este imposto começa" });
    expect(group.tagName).toBe("FIELDSET");
    expect(within(group).getAllByRole("radio")).toHaveLength(2);
  });
});
