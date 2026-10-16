import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { EXPENSE_ID, PARTNER_ID, TITLE_ID, aCategory, aSettlement, aTitle, anInstallment } from "../test/factories";
import { renderPage, serveCategories, servePartners, serveTitle } from "../test/helpers";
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
      return response(200).json({ data: aTitle() });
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
    expect(screen.getByText("Escolha o parceiro.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a categoria.")).toBeInTheDocument();
    expect(screen.getByText("Informe o valor total.")).toBeInTheDocument();
    expect(screen.getByText("Informe o valor da parcela 1.")).toBeInTheDocument();
  });

  it("registers a conta with its parcela and goes to its page", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<TitleCreatePage kind="payable" />, { searchParams: `?parceiro=${PARTNER_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a" })).toHaveTextContent("CPFL"));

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

  it("registers another, keeping the category and moving the focus to the description", async () => {
    const bodies = setup();
    renderPage(<TitleCreatePage kind="payable" />, { searchParams: `?parceiro=${PARTNER_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pagar a" })).toHaveTextContent("CPFL"));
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

  it("keeps the button disabled without permission to read the partners", () => {
    setup();
    renderPage(<TitleCreatePage kind="payable" />, { membership: restrictedTo("title:create", "category:read") });
    expect(screen.getAllByText("Você não tem permissão para ver os parceiros.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Registrar conta a pagar" })).toBeDisabled();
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
    expect(screen.getByText("CPFL")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Energia"));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([]);
    expect(router.push).toHaveBeenCalledWith(`/financeiro/contas-a-pagar/${TITLE_ID}`);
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
