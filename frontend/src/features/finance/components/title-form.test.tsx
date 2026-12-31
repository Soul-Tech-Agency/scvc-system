import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aMachine, serveMachines } from "@/features/farming/test/helpers";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  EXPENSE_ID,
  PARTNER_ID,
  PLANTING_ID,
  REQUEST_EXPENSE,
  TITLE_ID,
  aCategory,
  aPlanting,
  aSettlement,
  aTitle,
  anInstallment,
} from "../test/factories";
import {
  farmCompany,
  renderPage,
  serveCategories,
  serveHarvests,
  servePartners,
  servePlantings,
  serveTitle,
} from "../test/helpers";
import { TitleCreatePage, TitleEditPage } from "./title-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const cpfl = aPartner({ id: PARTNER_ID, name: "CPFL", types: ["customer"] });

function setup() {
  servePartners([cpfl]);
  serveCategories([aCategory(), aCategory({ id: "r1", name: "Outras receitas", kind: "income" })]);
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

describe("TitleCreatePage", () => {
  beforeEach(() => resetNavigation());

  it("asks for what is missing", async () => {
    setup();
    renderPage(<TitleCreatePage kind="payable" />);
    expect(screen.getByRole("heading", { level: 1, name: "Nova conta a pagar" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    expect(await screen.findByText("Informe a descrição.")).toBeInTheDocument();
    expect(screen.queryByText("Escolha o parceiro.")).not.toBeInTheDocument();
    expect(screen.getByText("Escolha a categoria.")).toBeInTheDocument();
    expect(screen.getByText("Informe o valor total.")).toBeInTheDocument();
    expect(screen.getByText("Informe o valor da parcela 1.")).toBeInTheDocument();
  });

  it("registers a conta with its parcela and goes to its page", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<TitleCreatePage kind="payable" />, { searchParams: `?parceiro=${PARTNER_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL"));

    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Energia de setembro");
    await choose("Categoria", "Energia");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "184000");
    expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("1.840,00");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/financeiro/contas-a-pagar/${TITLE_ID}`));
    expect(success).toHaveBeenCalledWith("Conta a pagar registrada.");
    expect(bodies).toEqual([
      {
        kind: "payable",
        partner_id: PARTNER_ID,
        description: "Energia de setembro",
        category_id: EXPENSE_ID,
        installments: [{ due_on: todayInBrasilia(), amount: 184_000 }],
      },
    ]);
  });

  const repeated = {
    error: {
      ...errorBody("possible_duplicate_title", "Já existe uma conta igual a esta.").error,
      duplicates: [
        { id: "t-1", description: "Energia já lançada", amount: 184_000, due_on: "2026-10-10" },
        { id: null, description: null, amount: 184_000, due_on: "2026-10-10" },
      ],
    },
  };

  async function submitRepeated() {
    setup();
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.post("/titles", async ({ request, response }) => {
        const body = await request.json();
        bodies.push(body);
        return body.confirm_duplicate ? response(201).json({ data: aTitle() }) : response(409).json(repeated);
      }),
    );
    renderPage(<TitleCreatePage kind="payable" />, { searchParams: `?parceiro=${PARTNER_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL"));
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Energia de setembro");
    await choose("Categoria", "Energia");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "184000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    return { bodies, dialog: await screen.findByRole("alertdialog", { name: "Esta conta parece repetida" }) };
  }

  it("shows the bills that look the same and saves only when confirmed", async () => {
    const { bodies, dialog } = await submitRepeated();
    expect(within(dialog).getByText(/^Energia já lançada: R\$\s1\.840,00, vencimento em 10\/10\/2026$/)).toBeInTheDocument();
    expect(within(dialog).getByText(/^Uma conta que você não pode ver: /)).toBeInTheDocument();
    expect(bodies).toHaveLength(1);
    expect(bodies[0]).not.toHaveProperty("confirm_duplicate");

    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar assim mesmo" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/financeiro/contas-a-pagar/${TITLE_ID}`));
    expect(bodies).toEqual([bodies[0], { ...bodies[0], confirm_duplicate: true }]);
  });

  it("goes back to the form with what was typed, saving nothing", async () => {
    const { bodies, dialog } = await submitRepeated();
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));

    await waitFor(() => expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Energia de setembro");
    expect(bodies).toHaveLength(1);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("registers another, keeping the category and moving the focus to the description", async () => {
    const bodies = setup();
    renderPage(<TitleCreatePage kind="payable" />, { searchParams: `?parceiro=${PARTNER_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL"));
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Energia de setembro");
    await choose("Categoria", "Energia");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "184000");
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e cadastrar outra" })[0]);

    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("");
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveValue("");
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Energia");
    expect(screen.getByText("Conta a pagar registrada. Formulário limpo.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a category of the wrong kind under the field and asks for the right kind", async () => {
    setup();
    server.use(
      http.post("/titles", ({ response }) =>
        response(422).json(
          errorBody(
            "category_kind_mismatch",
            "Use uma categoria de despesa para saídas e contas a pagar, e uma de receita para entradas e contas a receber.",
          ),
        ),
      ),
    );
    renderPage(<TitleCreatePage kind="receivable" />, { searchParams: `?parceiro=${PARTNER_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Receber de" })).toHaveTextContent("CPFL"));
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Venda no balcão");
    await choose("Categoria", "Outras receitas");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "5000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a receber" }));
    expect(await screen.findByText("Escolha uma categoria de receita.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAttribute("aria-invalid", "true");
  });

  it("keeps the receivable button disabled without permission to read the partners", () => {
    setup();
    renderPage(<TitleCreatePage kind="receivable" />, { membership: restrictedTo("title:create", "category:read") });
    expect(screen.getAllByText("Você não tem permissão para ver os parceiros.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Registrar conta a receber" })).toBeDisabled();
  });

  it("marks the payee optional (not required) on a payable and required on a receivable", async () => {
    setup();
    const { unmount } = renderPage(<TitleCreatePage kind="payable" />);
    expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).not.toHaveAttribute("aria-required", "true");
    unmount();
    renderPage(<TitleCreatePage kind="receivable" />);
    expect(screen.getByRole("combobox", { name: "Receber de" })).toHaveAttribute("aria-required", "true");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a receber" }));
    expect(await screen.findByText("Escolha o parceiro.")).toBeInTheDocument();
  });

  it("does not block a payable without permission to read the partners", () => {
    setup();
    renderPage(<TitleCreatePage kind="payable" />, { membership: restrictedTo("title:create", "category:read") });
    expect(screen.getByRole("button", { name: "Registrar conta a pagar" })).toBeEnabled();
  });

  it("registers a payable without a payee, sending no partner_id", async () => {
    const bodies = setup();
    renderPage(<TitleCreatePage kind="payable" />);
    expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("Sem favorecido");
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Energia 10/2026");
    await choose("Categoria", "Energia");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "85000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("partner_id");
  });
});

describe("TitleEditPage", () => {
  beforeEach(() => resetNavigation());

  it("sends nothing when nothing changed and still says the changes were saved", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    serveTitle(() => aTitle());
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByRole("heading", { level: 1, name: "Energia de setembro" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL"));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Energia"));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([]);
    expect(router.push).toHaveBeenCalledWith(`/financeiro/contas-a-pagar/${TITLE_ID}`);
  });

  it("stays where the member went when the save ends after the form was left", async () => {
    setup();
    serveTitle(() => aTitle());
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => (answer = resolve));
    const sent = vi.fn();
    server.use(
      http.patch("/titles/{id}", async ({ response }) => {
        sent();
        await waiting;
        return response(200).json({ data: { ...aTitle(), warnings: [] } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    success.mockClear();
    const { unmount } = renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), " paga");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent).toHaveBeenCalled());
    unmount();
    answer();
    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("sends only what changed, with the conta's version", async () => {
    const bodies = setup();
    serveTitle(() => aTitle());
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    const description = await screen.findByRole("textbox", { name: "Descrição" });
    await userEvent.clear(description);
    await userEvent.type(description, "Energia de outubro");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ description: "Energia de outubro", version: 3 }]));
  });

  it("clears the payee of a manual payable with 'Limpar favorecido' and sends partner_id null", async () => {
    const bodies = setup();
    serveTitle(() => aTitle());
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL"));
    await userEvent.click(screen.getByRole("button", { name: "Limpar favorecido" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ partner_id: null, version: 3 }]));
  });

  it("locks the parcelas of a conta with a baixa", async () => {
    setup();
    serveTitle(() =>
      aTitle({ has_settlements: true, status: "partial", settlements: [aSettlement({ amount: 1_000 })] }),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    expect(
      await screen.findByText(
        "Esta conta já tem baixa, então as parcelas não podem mudar. Para mudá-las, estorne as baixas na página da conta.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Valor total" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Valor da parcela 1" })).not.toBeInTheDocument();
    expect(screen.getByRole("table", { name: "Parcelas" })).toBeInTheDocument();
  });

  it("sends who can't reverse a baixa to who can", async () => {
    setup();
    serveTitle(() => aTitle({ has_settlements: true, status: "partial", settlements: [aSettlement({ amount: 1_000 })] }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "title:update", "category:read"),
    });
    expect(
      await screen.findByText(/Para mudá-las, peça a quem pode estornar as baixas na página da conta\.$/),
    ).toBeInTheDocument();
  });

  it("says of which purchase request the conta is the expense, and never sends the request", async () => {
    const bodies = setup();
    serveTitle(() => aTitle(REQUEST_EXPENSE));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    expect(
      await screen.findByText(
        "Esta conta é a despesa do pedido 012/2026. Se você mudar o valor total, o pedido passa a mostrar o novo valor.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o pedido" })).toHaveAttribute(
      "href",
      `/comercial/compras/pedidos/${REQUEST_EXPENSE.purchase_request_id}`,
    );
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), " paga");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ description: "Energia de setembro paga", version: 3 }]));
  });

  it("doesn't speak of a new total when the conta has a baixa, nor links the request to who can't open it", async () => {
    setup();
    serveTitle(() =>
      aTitle({
        ...REQUEST_EXPENSE,
        has_settlements: true,
        status: "partial",
        settlements: [aSettlement({ amount: 1_000 })],
      }),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "title:update", "category:read"),
    });
    expect(await screen.findByText("Esta conta é a despesa do pedido 012/2026.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver o pedido" })).not.toBeInTheDocument();
  });

  it("keeps the total of a generated conta and lets the parcelas be moved", async () => {
    const bodies = setup();
    serveTitle(() =>
      aTitle({
        origin: "input_purchase",
        origin_id: "i1",
        installments: [anInstallment({ amount: 184_000 })],
      }),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    expect(
      await screen.findByText(
        "Esta conta vem de uma compra de insumos. O valor total é o da operação e não muda. Você pode mudar a descrição, a categoria e a divisão em parcelas.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Valor total" })).not.toBeInTheDocument();
    const count = screen.getByRole("textbox", { name: "Dividir em" });
    await userEvent.clear(count);
    await userEvent.type(count, "2");
    await userEvent.click(screen.getByRole("button", { name: "Dividir" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      version: 3,
      installments: [
        { amount: 92_000, due_on: todayInBrasilia() },
        { amount: 92_000 },
      ],
    });
  });

  it.each([
    ["links to the operation", ["input_purchase:read"], true],
    ["says it without the link to who cannot open the operation", [], false],
  ])("a generated conta %s", async (_name, extra, linked) => {
    setup();
    serveTitle(() => aTitle({ origin: "input_purchase", origin_id: "i1" }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "title:update", "category:read", ...extra),
    });
    expect(await screen.findByText(/^Esta conta vem de uma compra de insumos\./)).toBeInTheDocument();
    const link = screen.queryByRole("link", { name: "Ver a compra de insumos" });
    if (linked) expect(link).toHaveAttribute("href", "/financeiro/compras-de-insumos/i1");
    else expect(link).not.toBeInTheDocument();
  });

  it("asks to reload when the conta changed meanwhile", async () => {
    setup();
    serveTitle(() => aTitle());
    server.use(
      http.patch("/titles/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado por outra pessoa.")),
      ),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    const description = await screen.findByRole("textbox", { name: "Descrição" });
    await userEvent.type(description, " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O registro foi alterado por outra pessoa. Ao atualizar, o que você digitou se perde.");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Energia de setembro"));
  });

  it("shows the conta read-only without title:update", async () => {
    serveTitle(() => aTitle());
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Voltar" })).toBeInTheDocument();
  });
});

describe("the field Talhão of a manual conta a pagar", () => {
  beforeEach(() => resetNavigation());

  const talhao = "Talhão (opcional)";

  function farmSetup() {
    const bodies = setup();
    serveHarvests([aHarvest()]);
    const plantings = servePlantings([aPlanting()]);
    return { bodies, plantings };
  }

  async function fillTitle() {
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a (opcional)" })).toHaveTextContent("CPFL"));
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Pulverização aérea");
    await choose("Categoria", "Energia");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "184000");
  }

  it("is not shown to a grain merchant, on a conta a receber, or without field:read", async () => {
    farmSetup();
    const { unmount } = renderPage(<TitleCreatePage kind="payable" />);
    await screen.findByRole("textbox", { name: "Descrição" });
    expect(screen.queryByRole("combobox", { name: talhao })).not.toBeInTheDocument();
    unmount();

    const receivable = renderPage(<TitleCreatePage kind="receivable" />, { company: farmCompany });
    await screen.findByRole("textbox", { name: "Descrição" });
    expect(screen.queryByRole("combobox", { name: talhao })).not.toBeInTheDocument();
    receivable.unmount();

    renderPage(<TitleCreatePage kind="payable" />, {
      company: farmCompany,
      membership: restrictedTo("title:create", "partner:read", "category:read", "harvest:read"),
    });
    await screen.findByRole("textbox", { name: "Descrição" });
    expect(screen.queryByRole("combobox", { name: talhao })).not.toBeInTheDocument();
  });

  it("is not shown on a generated conta", async () => {
    farmSetup();
    serveTitle(() => aTitle({ origin: "freight" }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />, { company: farmCompany });
    await screen.findByRole("textbox", { name: "Descrição" });
    expect(screen.queryByRole("combobox", { name: talhao })).not.toBeInTheDocument();
  });

  it("sends the chosen plantio on a farm", async () => {
    const { bodies } = farmSetup();
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany, searchParams: `?parceiro=${PARTNER_ID}` });
    await fillTitle();
    expect(screen.getByText(/Escolha o talhão se esta despesa é só dele/)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await choose(talhao, "Talhão A");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ planting_id: PLANTING_ID });
  });

  it("warns, without blocking, of purchases of the same supplier or category once a talhão is chosen", async () => {
    const { bodies } = farmSetup();
    const asked: URLSearchParams[] = [];
    server.use(
      http.get("/input-purchases/alike", ({ request, response }) => {
        asked.push(new URL(request.url).searchParams);
        return response(200).json({
          data: {
            total: 12,
            purchases: [
              { id: TITLE_ID, purchased_on: "2026-03-10", supplier_name: "Agro Exemplo", category_name: "Energia", total: 50_000 },
            ],
          },
        });
      }),
    );
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany, searchParams: `?parceiro=${PARTNER_ID}` });
    await fillTitle();
    expect(asked).toHaveLength(0);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await choose(talhao, "Talhão A");

    expect(await screen.findByText("Esta despesa pode contar duas vezes no custo do talhão")).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Compras de insumos parecidas" });
    expect(list).toHaveTextContent("10/03/2026 · Agro Exemplo · Energia · R$ 500,00");
    expect(list).toHaveTextContent("e mais 11");
    expect(asked[0].get("supplier_id")).toBe(PARTNER_ID);
    expect(asked[0].get("category_id")).not.toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
  });

  it("starts on the safra in progress and clears the talhão with its button", async () => {
    farmSetup();
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany, searchParams: `?parceiro=${PARTNER_ID}` });
    await fillTitle();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await choose(talhao, "Talhão A");
    await userEvent.click(screen.getByRole("button", { name: "Limpar talhão" }));
    expect(screen.getByRole("combobox", { name: talhao })).toHaveTextContent("Escolha o talhão");
  });

  it("says why the talhão is off while no safra is chosen", async () => {
    farmSetup();
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    expect(screen.queryByText("Escolha a safra primeiro.")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Limpar safra" }));
    const field = screen.getByRole("combobox", { name: talhao });
    expect(field).toBeDisabled();
    expect(field).toHaveAccessibleDescription("Escolha a safra primeiro.");
  });

  it("offers 'Adicionar plantio' when the safra has no talhão and fills the field with the new plantio", async () => {
    setup();
    serveHarvests([aHarvest()]);
    servePlantings([]);
    server.use(
      http.get("/fields", ({ response }) =>
        response(200).json({
          data: [
            {
              id: "00000000-0000-4000-8000-0000000000f1",
              name: "Talhão A",
              property_id: null,
              property_name: null,
              area_m2: 2_420_000,
              created_at: "2025-09-01T12:00:00Z",
              deleted_at: null,
            },
          ],
          meta: { page: 1, per_page: 100, total: 1 },
        }),
      ),
      http.post("/plantings", ({ response }) => response(201).json({ data: aPlanting() })),
    );
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany, searchParams: `?parceiro=${PARTNER_ID}` });
    await fillTitle();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));

    await userEvent.click(screen.getByRole("combobox", { name: talhao }));
    expect(await screen.findByText("Nenhum talhão nesta safra.")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar plantio" }));
    const dialog = await screen.findByRole("dialog", { name: "Adicionar plantio" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Talhão" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Talhão A/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar plantio" }));

    await waitFor(() => expect(screen.getByRole("combobox", { name: talhao })).toHaveTextContent("Talhão A"));
  });

  it("does not offer 'Adicionar plantio' without field:create", async () => {
    setup();
    serveHarvests([aHarvest()]);
    servePlantings([]);
    renderPage(<TitleCreatePage kind="payable" />, {
      company: farmCompany,
      membership: restrictedTo("title:create", "partner:read", "category:read", "harvest:read", "field:read"),
    });
    await screen.findByRole("textbox", { name: "Descrição" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await userEvent.click(screen.getByRole("combobox", { name: talhao }));
    expect(await screen.findByText("Nenhum talhão nesta safra.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Adicionar plantio" })).not.toBeInTheDocument();
  });

  it("blocks the talhão with the safras text without harvest:read", async () => {
    farmSetup();
    renderPage(<TitleCreatePage kind="payable" />, {
      company: farmCompany,
      membership: restrictedTo("title:create", "partner:read", "category:read", "field:read"),
    });
    await screen.findByRole("textbox", { name: "Descrição" });
    expect(await screen.findAllByText("Você não tem permissão para ver as safras.")).toHaveLength(2);
    expect(screen.queryByRole("combobox", { name: talhao })).not.toBeInTheDocument();
  });

  it("does not offer 'Adicionar plantio' while no safra is selected", async () => {
    setup();
    serveHarvests([aHarvest()]);
    servePlantings([]);
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany, searchParams: `?parceiro=${PARTNER_ID}` });
    await fillTitle();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await userEvent.click(screen.getByRole("button", { name: "Limpar safra" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).not.toHaveTextContent("Soja 2025/26"));

    await userEvent.click(screen.getByRole("combobox", { name: talhao }));
    expect(screen.queryByRole("button", { name: "Adicionar plantio" })).not.toBeInTheDocument();
  });

  it("loads the plantio on edit and clears it with null", async () => {
    const { bodies } = farmSetup();
    serveTitle(() => aTitle({ planting_id: PLANTING_ID, planting_name: "Talhão A · Soja 2025/26" }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />, { company: farmCompany });
    await waitFor(() => expect(screen.getByRole("combobox", { name: talhao })).toHaveTextContent("Talhão A"));
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26");
    await userEvent.click(screen.getByRole("button", { name: "Limpar safra" }));
    expect(screen.getByText("Talhão limpo: a safra mudou.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ planting_id: null, version: 3 }]));
  });

  it("puts a 422 on planting_id under the field", async () => {
    farmSetup();
    server.use(
      http.post("/titles", ({ response }) =>
        response(422).json(
          errorBody("invalid", "Só contas a pagar e saídas lançadas à mão podem ser de um talhão.", "planting_id"),
        ),
      ),
    );
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany, searchParams: `?parceiro=${PARTNER_ID}` });
    await fillTitle();
    await choose("Safra", "Soja 2025/26");
    await choose(talhao, "Talhão A");
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    expect(
      await screen.findByText("Só contas a pagar e saídas lançadas à mão podem ser de um talhão."),
    ).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: talhao })).toHaveAttribute("aria-invalid", "true");
  });

  it("shows a 404 in the alert and refreshes the talhões", async () => {
    const { plantings } = farmSetup();
    server.use(
      http.post("/titles", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany, searchParams: `?parceiro=${PARTNER_ID}` });
    await fillTitle();
    await choose("Safra", "Soja 2025/26");
    await choose(talhao, "Talhão A");
    const before = plantings.queries.length;
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Registro não encontrado.");
    await waitFor(() => expect(plantings.queries.length).toBeGreaterThan(before));
  });
});

describe("the field Máquina of a manual conta a pagar", () => {
  beforeEach(() => resetNavigation());

  const maquina = "Máquina (opcional)";
  const tractor = aMachine();
  const truck = { id: "01960000-0000-7000-8000-000000000b32", name: "Caminhão velho" };

  async function fillRepair() {
    await userEvent.type(await screen.findByRole("textbox", { name: "Descrição" }), "Conserto do trator");
    await choose("Categoria", "Energia");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "184000");
    await choose(maquina, "Trator azul");
  }

  it("offers the active machines of a farm and sends the chosen one", async () => {
    const bodies = setup();
    const machines = serveMachines([tractor]);
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany });
    expect(await screen.findByRole("combobox", { name: maquina })).toHaveTextContent("Não informar");
    expect(screen.getByText(/^Escolha a máquina se esta despesa é dela/)).toBeInTheDocument();
    expect(machines.queries.map((query) => query.get("active"))).toEqual(["true"]);
    await fillRepair();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ machine_id: tractor.id });
  });

  it("puts the refusal of a machine turned off meanwhile under the field", async () => {
    setup();
    serveMachines([tractor]);
    server.use(
      http.post("/titles", ({ response }) =>
        response(422).json(errorBody("invalid", "Esta máquina está desativada. Escolha outra.", "machine_id")),
      ),
    );
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany });
    await fillRepair();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    expect(await screen.findByText("Esta máquina está desativada. Escolha outra.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: maquina })).toHaveAttribute("aria-invalid", "true");
  });

  it.each([
    ["changed", "Trator azul", tractor.id],
    ["cleared", "Não informar", null],
  ])("goes on offering the machine of the conta after it was turned off, also when it is %s", async (_, option, machine_id) => {
    const bodies = setup();
    serveMachines([tractor]);
    serveTitle(() => aTitle({ machine_id: truck.id, machine_name: truck.name }));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />, { company: farmCompany });
    expect(await screen.findByRole("combobox", { name: maquina })).toHaveTextContent("Caminhão velho");
    await choose(maquina, option);
    expect(screen.getByRole("combobox", { name: maquina })).toHaveTextContent(option);
    await userEvent.click(screen.getByRole("combobox", { name: maquina }));
    expect(await screen.findByRole("option", { name: "Caminhão velho" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ machine_id, version: 3 }]));
  });

  it("is not shown to a grain merchant, on a conta a receber, on a generated one, or without field:read", async () => {
    setup();
    const machines = serveMachines([tractor]);
    serveTitle(() => aTitle({ origin: "freight" }));
    const pages = [
      () => renderPage(<TitleCreatePage kind="payable" />),
      () => renderPage(<TitleCreatePage kind="receivable" />, { company: farmCompany }),
      () => renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />, { company: farmCompany }),
      () =>
        renderPage(<TitleCreatePage kind="payable" />, {
          company: farmCompany,
          membership: restrictedTo("title:create", "partner:read", "category:read", "harvest:read"),
        }),
    ];
    for (const show of pages) {
      const { unmount } = show();
      await screen.findByRole("textbox", { name: "Descrição" });
      expect(screen.queryByRole("combobox", { name: maquina })).not.toBeInTheDocument();
      unmount();
    }
    expect(machines.queries).toEqual([]);
  });

  it("is not shown while the farm has no machine", async () => {
    setup();
    const machines = serveMachines([]);
    renderPage(<TitleCreatePage kind="payable" />, { company: farmCompany });
    await screen.findByRole("textbox", { name: "Descrição" });
    await waitFor(() => expect(machines.queries).toHaveLength(1));
    expect(screen.queryByRole("combobox", { name: maquina })).not.toBeInTheDocument();
  });
});
