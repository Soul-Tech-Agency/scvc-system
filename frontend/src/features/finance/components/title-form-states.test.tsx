import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { INCOME_ID, PARTNER_ID, TITLE_ID, aCategory, aSettlement, aTitle } from "../test/factories";
import { renderPage, serveCategories, servePartners, serveTitle } from "../test/helpers";
import { TitleCreatePage, TitleEditPage } from "./title-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const INTERNAL = "Erro interno. Tente novamente.";
const cpfl = aPartner({ id: PARTNER_ID, name: "CPFL", types: ["customer"] });

function setup() {
  servePartners([cpfl]);
  serveCategories([aCategory(), aCategory({ id: INCOME_ID, name: "Venda de grão", kind: "income" })]);
  const bodies: unknown[] = [];
  server.use(
    http.post("/titles", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: aTitle() });
    }),
    http.patch("/titles/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: { ...aTitle(), warnings: [] } });
    }),
  );
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fillPayable() {
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL"));
  await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Energia de setembro");
  await choose("Categoria", "Energia");
  await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "184000");
}

function renderPayable() {
  return renderPage(<TitleCreatePage kind="payable" />, { searchParams: `?parceiro=${PARTNER_ID}` });
}

describe("TitleCreatePage: API failures", () => {
  beforeEach(() => resetNavigation());

  it("shows a lost answer in an Alert at the top and keeps what was typed", async () => {
    setup();
    server.use(http.post("/titles", () => HttpResponse.error()));
    renderPayable();
    await fillPayable();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(LOST);
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Energia de setembro");
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveValue("1.840,00");
    expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("1.840,00");
    expect(screen.getByRole("button", { name: "Registrar conta a pagar" })).toBeEnabled();
  });

  it("shows a 500 as a lost answer and keeps the form", async () => {
    setup();
    server.use(http.post("/titles", ({ response }) => response(500).json(errorBody("internal", INTERNAL))));
    renderPayable();
    await fillPayable();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(LOST);
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Energia de setembro");
  });

  it("shows a removed partner or category in an Alert at the top and fetches the pickers again", async () => {
    setup();
    let categoryReads = 0;
    server.use(
      http.post("/titles", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
      http.get("/categories", ({ response }) => {
        categoryReads += 1;
        return response(200).json({ data: [aCategory()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
    );
    renderPayable();
    await fillPayable();
    const before = categoryReads;
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Registro não encontrado.");
    await waitFor(() => expect(alert).toHaveFocus());
    await waitFor(() => expect(categoryReads).toBeGreaterThan(before));
  });

  it("shows a 403 in an Alert at the top", async () => {
    setup();
    server.use(
      http.post("/titles", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPayable();
    await fillPayable();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Você não tem permissão para esta ação.");
  });

  it("shows the 409 conflict with an Atualizar that says the typing is lost", async () => {
    setup();
    server.use(
      http.post("/titles", ({ response }) =>
        response.untyped(Response.json(errorBody("conflict", "A categoria foi removida."), { status: 409 })),
      ),
    );
    renderPayable();
    await fillPayable();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A categoria foi removida.");
    expect(alert).toHaveTextContent("Ao atualizar, o que você digitou se perde.");
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("places the 422 of the description under the description", async () => {
    setup();
    server.use(
      http.post("/titles", ({ response }) =>
        response(422).json(errorBody("invalid", "A descrição tem caracteres inválidos.", "description")),
      ),
    );
    renderPayable();
    await fillPayable();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveAccessibleDescription(
        /A descrição tem caracteres inválidos\./,
      ),
    );
  });

  it("places the 422 of the partner under the partner and of the category under the category", async () => {
    setup();
    let reply = 0;
    server.use(
      http.post("/titles", ({ response }) => {
        reply += 1;
        return reply === 1
          ? response(422).json(errorBody("invalid", "O parceiro não é desta companhia.", "partner_id"))
          : response(422).json(errorBody("invalid", "A categoria é inválida.", "category_id"));
      }),
    );
    renderPayable();
    await fillPayable();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveAccessibleDescription(
        "O parceiro não é desta companhia.",
      ),
    );

    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAccessibleDescription(
        "A categoria é inválida.",
      ),
    );
  });

  it("puts a 422 on a field the form does not have in an Alert at the top", async () => {
    setup();
    server.use(
      http.post("/titles", ({ response }) =>
        response(422).json(errorBody("invalid", "O campo extra não é aceito.", "extra")),
      ),
    );
    renderPayable();
    await fillPayable();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("O campo extra não é aceito.");
  });
});

describe("TitleCreatePage: the values", () => {
  beforeEach(() => resetNavigation());

  it("asks for a total above zero", async () => {
    setup();
    renderPayable();
    await fillPayable();
    const total = screen.getByRole("textbox", { name: "Valor total" });
    await userEvent.clear(total);
    await userEvent.type(total, "0");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    expect(await screen.findByText("Informe um valor maior que zero.")).toBeInTheDocument();
  });

  it("refuses a total too large to keep exact", async () => {
    setup();
    renderPayable();
    await fillPayable();
    const total = screen.getByRole("textbox", { name: "Valor total" });
    await userEvent.clear(total);
    await userEvent.click(total);
    await userEvent.paste("99999999999999999");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    expect(await screen.findByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeInTheDocument();
  });

  it("limits the description to the API's 200 characters and shows the example", () => {
    setup();
    renderPayable();

    const description = screen.getByRole("textbox", { name: "Descrição" });
    expect(description).toHaveAttribute("maxlength", "200");
    expect(description).toHaveAccessibleDescription("Exemplo: Conta de energia de outubro.");
  });

  it("offers only the receitas on a conta a receber and uses its words", async () => {
    setup();
    renderPage(<TitleCreatePage kind="receivable" />);

    expect(screen.getByRole("heading", { level: 1, name: "Nova conta a receber" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Receber de" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar conta a receber" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
    const options = await screen.findAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual(
      expect.arrayContaining([expect.stringContaining("Venda de grão")]),
    );
    expect(screen.queryByRole("option", { name: /Energia/ })).not.toBeInTheDocument();
  });

  it("registers a conta a receber and says so", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<TitleCreatePage kind="receivable" />, { searchParams: `?parceiro=${PARTNER_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Receber de" })).toHaveTextContent("CPFL"));
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Venda no balcão");
    await choose("Categoria", "Venda de grão");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "50000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a receber" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta a receber registrada."));
    expect(bodies).toMatchObject([{ kind: "receivable", partner_id: PARTNER_ID, category_id: INCOME_ID }]);
    expect(router.push).toHaveBeenCalledWith(`/financeiro/contas-a-receber/${TITLE_ID}`);
  });

  it("asks before throwing away what was typed", async () => {
    setup();
    renderPayable();
    await fillPayable();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith("/financeiro/contas-a-pagar");
  });

  it("keeps the button disabled without permission to read the categories", () => {
    setup();
    renderPage(<TitleCreatePage kind="payable" />, { membership: restrictedTo("title:create", "partner:read") });

    expect(screen.getAllByText("Você não tem permissão para ver as categorias.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Registrar conta a pagar" })).toBeDisabled();
  });
});

describe("TitleCreatePage: the generator of parcelas", () => {
  beforeEach(() => resetNavigation());

  it("divides on Enter in the generator fields instead of registering the conta", async () => {
    const bodies = setup();
    renderPayable();
    await fillPayable();
    const count = screen.getByRole("textbox", { name: "Dividir em" });
    await userEvent.clear(count);
    await userEvent.type(count, "3{Enter}");

    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 3" })).toBeInTheDocument());
    expect(bodies).toEqual([]);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("does not register the conta when Enter is pressed in the interval field", async () => {
    const bodies = setup();
    renderPayable();
    await fillPayable();
    await userEvent.type(screen.getByRole("textbox", { name: "A cada" }), "{Enter}");

    expect(bodies).toEqual([]);
  });
});

describe("TitleEditPage: the states", () => {
  beforeEach(() => resetNavigation());

  it("shows the partner as text, the breadcrumb with Editar, and cancels back to the conta", async () => {
    setup();
    serveTitle(() => aTitle({ origin: "purchase", origin_id: "o1", origin_status: "priced" }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Energia de setembro" })).toBeInTheDocument();
    expect(screen.getByText("Pagar a")).toBeInTheDocument();
    expect(screen.getByText("CPFL")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Pagar a (opcional)" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar e cadastrar outra" })).not.toBeInTheDocument();
    expect(screen.getAllByText("Editar").length).toBeGreaterThan(0);

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(`/financeiro/contas-a-pagar/${TITLE_ID}`);
  });

  it("shows the partner removed in an edit form", async () => {
    setup();
    serveTitle(() => aTitle({ origin: "purchase", origin_id: "o1", origin_status: "priced", partner_name: null }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByText("Parceiro removido")).toBeInTheDocument();
  });

  it("keeps a generated conta's payee as text, never 'Sem favorecido'", async () => {
    setup();
    serveTitle(() => aTitle({ origin: "purchase", origin_id: "o1", origin_status: "priced" }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText("CPFL")).toBeInTheDocument();
    expect(screen.queryByText("Sem favorecido")).not.toBeInTheDocument();
  });

  it("offers the payee field with its placeholder on a payee-less manual payable", async () => {
    setup();
    serveTitle(() => aTitle({ partner_id: null, partner_name: null }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    const field = await screen.findByRole("combobox", { name: "Pagar a (opcional)" });
    expect(field).toHaveTextContent("Sem favorecido");
  });

  it("locks a payee that already has settlements, as text", async () => {
    setup();
    serveTitle(() => aTitle({ has_settlements: true }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText("CPFL")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Pagar a (opcional)" })).not.toBeInTheDocument();
  });

  it("puts the API's refusal for a total fixed in an Alert with the link to the conta", async () => {
    setup();
    serveTitle(() => aTitle({ origin: "purchase", origin_id: "o1", origin_status: "priced" }));
    server.use(
      http.patch("/titles/{id}", ({ response }) =>
        response(422).json(errorBody("title_total_fixed", "O total desta conta é o da operação e não muda.")),
      ),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O total desta conta é o da operação e não muda.");
    expect(within(alert).getByRole("link", { name: "Ver a conta" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
  });

  it("announces the cleared payee politely", async () => {
    setup();
    serveTitle(() => aTitle());
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL"));
    await userEvent.click(screen.getByRole("button", { name: "Limpar favorecido" }));
    expect(screen.getAllByRole("status").some((node) => node.textContent === "Favorecido removido.")).toBe(true);
  });

  it("puts the refusal of a cleared payee in the Alert and restores the stored payee", async () => {
    setup();
    serveTitle(() => aTitle());
    server.use(
      http.patch("/titles/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixa e o favorecido não pode ser removido.")),
      ),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL"));
    await userEvent.click(screen.getByRole("button", { name: "Limpar favorecido" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("A conta já tem baixa e o favorecido não pode ser removido.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL");
  });

  it("puts the API's refusal for a baixa in an Alert with the link to the conta", async () => {
    setup();
    serveTitle(() => aTitle());
    server.use(
      http.patch("/titles/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixa e as parcelas não mudam.")),
      ),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A conta já tem baixa e as parcelas não mudam.");
    expect(within(alert).getByRole("link", { name: "Ver a conta" })).toBeInTheDocument();
  });

  it("puts a category of the wrong kind under Categoria with the line to fix it", async () => {
    setup();
    serveTitle(() => aTitle());
    server.use(
      http.patch("/titles/{id}", ({ response }) =>
        response(422).json(errorBody("category_kind_mismatch", "A categoria não é do tipo certo.")),
      ),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAccessibleDescription(
        /Escolha uma categoria de despesa\./,
      ),
    );
  });

  it("shows a network failure on saving in a toast and keeps the new description", async () => {
    setup();
    serveTitle(() => aTitle());
    server.use(http.patch("/titles/{id}", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);

    const description = await screen.findByRole("textbox", { name: "Descrição" });
    await userEvent.type(description, " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(description).toHaveValue("Energia de setembro 2");
  });

  it("shows the not-found state and the forbidden state", async () => {
    server.use(
      http.get("/titles/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="receivable" />);

    expect(await screen.findByRole("link", { name: "Voltar para contas a receber" })).toBeInTheDocument();
  });

  it("shows the forbidden state when the API answers 403 on loading", async () => {
    server.use(
      http.get("/titles/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("locks the total and the parcelas of a conta with a baixa but lets the description change", async () => {
    const bodies = setup();
    serveTitle(() => aTitle({ has_settlements: true, settlements: [aSettlement()] }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), " 2");
    expect(screen.queryByRole("textbox", { name: "Valor total" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Adicionar parcela" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ description: "Energia de setembro 2", version: 3 }]));
  });
});
