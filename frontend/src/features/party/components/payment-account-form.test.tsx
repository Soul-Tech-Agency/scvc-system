import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { draftKey } from "@/lib/drafts";
import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  COMPANY,
  PARTNER_ID,
  USER,
  aPixAccount,
  renderPartyPage,
  serveAccounts,
  servePartner,
} from "../test/payment-accounts";
import { PaymentAccountNewPage, paymentAccountFormId } from "./payment-account-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const PARTNER_PATH = `/parceiros/${PARTNER_ID}`;
const ACCOUNTS_PATH = `${PARTNER_PATH}/contas-para-pagamento`;
const DRAFT_KEY = draftKey(USER.id, COMPANY.id, paymentAccountFormId(PARTNER_ID));

const textbox = (name: string | RegExp) => screen.getByRole("textbox", { name });
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const radio = (name: string) => screen.getByRole("radio", { name });
const stepHeading = (name: string) => screen.findByRole("heading", { level: 2, name });

function renderNew(membership?: ActiveCompany["membership"]) {
  return renderPartyPage(<PaymentAccountNewPage partnerId={PARTNER_ID} />, { membership });
}

function serveRegister(
  reply: (body: unknown) => Response | undefined = () => undefined,
) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/partners/{id}/payment-accounts", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      return reply(body) ?? response(201).json({ data: aPixAccount() });
    }),
  );
  return bodies;
}

async function paste(name: string, text: string) {
  await userEvent.click(textbox(name));
  await userEvent.paste(text);
}

async function chooseKeyType(name: string) {
  await userEvent.click(screen.getByRole("combobox", { name: "Tipo da chave" }));
  await userEvent.click(await screen.findByRole("option", { name }));
}

async function openNew(accounts = [aPixAccount()]) {
  servePartner();
  serveAccounts(accounts);
  renderNew();
  await stepHeading("Forma de pagamento");
}

async function fillBank() {
  await userEvent.click(radio("Conta bancária (TED)"));
  await paste("Banco (código)", "001");
  await paste("Agência", "0101");
  await paste("Número da conta", "12345-6");
  await userEvent.click(radio("Corrente"));
}

async function continueToHolder() {
  await userEvent.click(button("Continuar"));
  await stepHeading("Titular e observações (opcional)");
}

beforeEach(() => {
  resetNavigation();
});

describe("PaymentAccountNewPage, the first step", { timeout: 30_000 }, () => {
  it("opens on the way to pay, under the partner's title, and asks for it", async () => {
    await openNew();

    expect(
      screen.getByRole("heading", { level: 1, name: "Nova conta para pagamento de João da Silva" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Etapa 1 de 2")).toBeInTheDocument();
    expect(screen.getAllByRole("radio").map((each) => each.getAttribute("aria-checked"))).toHaveLength(5);

    await userEvent.click(button("Continuar"));

    expect(await screen.findByText("Escolha a forma de pagamento.")).toBeInTheDocument();
  });

  it("shows the PIX fields, announces them, and checks the key by its type", async () => {
    await openNew();

    await userEvent.click(radio("PIX"));
    expect(screen.getByText("Campos do PIX mostrados")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Chave PIX" })).not.toBeInTheDocument();
    await userEvent.click(button("Continuar"));
    expect(await screen.findByText("Escolha o tipo da chave.")).toBeInTheDocument();

    await chooseKeyType("CPF ou CNPJ");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription("Digite o CPF ou CNPJ da chave.");
    expect(textbox("Chave PIX")).toHaveAttribute("inputmode", "text");
    await chooseKeyType("Celular");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription("Digite o celular da chave.");
    expect(screen.queryByText("Chave PIX limpa: o tipo mudou.")).not.toBeInTheDocument();

    await chooseKeyType("E-mail");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription("Digite o e-mail da chave.");
    await paste("Chave PIX", "joao@");
    await userEvent.click(button("Continuar"));
    expect(
      await screen.findByText("Confira o e-mail. Exemplo: nome@empresa.com.br."),
    ).toBeInTheDocument();

    await chooseKeyType("Aleatória");
    expect(textbox("Chave PIX")).toHaveValue("");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription("Digite a chave aleatória.");
    expect(screen.getByText("Chave PIX limpa: o tipo mudou.")).toBeInTheDocument();
    await paste("Chave PIX", "123e4567e89b12d3a456426614174000");
    await userEvent.click(button("Continuar"));
    expect(
      await screen.findByText(
        "Confira a chave aleatória. Ela tem letras e números separados por hífens.",
      ),
    ).toBeInTheDocument();

    await userEvent.click(radio("Boleto"));
    expect(screen.getByText("Campos do PIX ocultos")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Chave PIX" })).not.toBeInTheDocument();
  });

  it("asks for every field of a bank account", async () => {
    await openNew();

    await userEvent.click(radio("Conta bancária (TED)"));
    expect(screen.getByText("Campos da conta bancária mostrados")).toBeInTheDocument();
    await userEvent.click(button("Continuar"));

    expect(await screen.findByText("Informe o código do banco.")).toBeInTheDocument();
    expect(screen.getByText("Informe a agência.")).toBeInTheDocument();
    expect(screen.getByText("Informe o número da conta, com o dígito.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o tipo de conta.")).toBeInTheDocument();
    expect(textbox("Agência")).toHaveAttribute("autocomplete", "off");
    expect(textbox("Banco (código)")).toHaveAttribute("inputmode", "numeric");
    expect(textbox("Agência")).toHaveAttribute("inputmode", "text");
    expect(textbox("Número da conta")).toHaveAttribute("inputmode", "text");

    await userEvent.click(radio("PIX"));
    expect(screen.getByText("Campos do PIX mostrados")).toBeInTheDocument();
    await userEvent.click(radio("Conta bancária (TED)"));
    await userEvent.click(radio("Cheque"));
    expect(screen.getByText("Campos da conta bancária ocultos")).toBeInTheDocument();
  });

  it("explains boleto, cheque, and dinheiro, tied to the options", async () => {
    await openNew();

    await userEvent.click(radio("Boleto"));
    const line = "Cada boleto vem junto com a cobrança. Use as observações para dizer como ele chega.";
    expect(screen.getByText(line)).toBeInTheDocument();
    expect(radio("Boleto")).toHaveAccessibleDescription(line);

    await userEvent.click(radio("Cheque"));
    expect(screen.getByText("O titular, se houver, é para quem o cheque é feito.")).toBeInTheDocument();
    await userEvent.click(radio("Dinheiro"));
    expect(screen.getByText("O titular, se houver, é quem recebe o dinheiro.")).toBeInTheDocument();
  });
});

describe("PaymentAccountNewPage, saving", { timeout: 30_000 }, () => {
  it("registers a first PIX key of type CPF without punctuation, as the principal", async () => {
    const success = vi.spyOn(notify, "success");
    servePartner();
    serveAccounts([]);
    const bodies = serveRegister();
    renderNew();
    await stepHeading("Forma de pagamento");

    await userEvent.click(radio("PIX"));
    await chooseKeyType("CPF ou CNPJ");
    await paste("Chave PIX", "529.982.247-25");
    await continueToHolder();

    expect(screen.getByText("Estes dados são opcionais. Continue se não tiver agora.")).toBeInTheDocument();
    const primary = screen.getByRole("checkbox", { name: "Conta principal" });
    expect(primary).toBeChecked();
    expect(primary).toBeDisabled();
    expect(primary).toHaveAccessibleDescription("A primeira conta é a principal.");
    expect(
      screen.getByText(
        "Cadastrar ou mudar uma conta para pagamento gera um aviso aos donos da companhia, no sininho do sistema, sem a chave nem os dados da conta.",
      ),
    ).toBeInTheDocument();
    expect(radio("O próprio João da Silva")).toBeChecked();

    await userEvent.click(button("Cadastrar conta para pagamento"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH));
    expect(bodies).toEqual([{ method: "pix", pix: { key_type: "document", key: "52998224725" } }]);
    expect(success).toHaveBeenCalledWith("Conta para pagamento cadastrada.");
    expect(window.sessionStorage.getItem(DRAFT_KEY)).toBeNull();
  });

  it("registers a bank account held by someone else as the new principal", async () => {
    await openNew();
    const bodies = serveRegister();

    await fillBank();
    await continueToHolder();
    const primary = screen.getByRole("checkbox", { name: "Conta principal" });
    expect(primary).not.toBeChecked();
    expect(primary).toBeEnabled();
    await userEvent.click(primary);
    expect(primary).toHaveAccessibleDescription("Passa a ser a conta usada nos próximos pagamentos.");

    await userEvent.click(radio("Outra pessoa"));
    await userEvent.click(button("Cadastrar conta para pagamento"));
    expect(await screen.findByText("Informe o nome do titular.")).toBeInTheDocument();
    expect(screen.getByText("Informe um CPF ou CNPJ.")).toBeInTheDocument();

    await paste("Nome do titular", "Maria Souza");
    await paste("CPF ou CNPJ do titular", "111.444.777-35");
    await paste("Observações (opcional)", "Conta da esposa");
    await userEvent.click(button("Cadastrar conta para pagamento"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH));
    expect(bodies).toEqual([
      {
        method: "bank_account",
        bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "checking" },
        holder: { name: "Maria Souza", document: "11144477735" },
        notes: "Conta da esposa",
        primary: true,
      },
    ]);
  });

  it("sends only the method for a boleto, and never primary false", async () => {
    await openNew();
    const bodies = serveRegister();

    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    await userEvent.click(button("Cadastrar conta para pagamento"));

    await waitFor(() => expect(bodies).toEqual([{ method: "boleto" }]));
  });

  it("checks the length of the notes", async () => {
    await openNew();

    await userEvent.click(radio("Dinheiro"));
    await continueToHolder();
    await paste("Observações (opcional)", "a".repeat(10_001));
    await userEvent.click(button("Cadastrar conta para pagamento"));

    expect(await screen.findByText("Use no máximo 10.000 caracteres.")).toBeInTheDocument();
  });

  it("registers another one: clears the form and opens on the first step", async () => {
    await openNew();
    const bodies = serveRegister();

    await userEvent.click(radio("Cheque"));
    await continueToHolder();
    const [another] = screen.getAllByRole("button", { name: "Cadastrar e adicionar outra" });
    if (!another) throw new Error("no button");
    await userEvent.click(another);

    await stepHeading("Forma de pagamento");
    expect(bodies).toEqual([{ method: "check" }]);
    expect(router.push).not.toHaveBeenCalled();
    expect(radio("Cheque")).not.toBeChecked();
    await waitFor(() =>
      expect(
        screen.getByText("Conta para pagamento cadastrada. Formulário limpo. Etapa 1 de 2."),
      ).toBeInTheDocument(),
    );
  });

  it("keeps the form and what was typed when reading the accounts again fails", async () => {
    servePartner();
    let reads = 0;
    server.use(
      http.get("/partners/{id}/payment-accounts", ({ response }) => {
        reads += 1;
        if (reads > 1) {
          return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
        }
        return response(200).json({ data: [aPixAccount()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
    );
    serveRegister();
    renderNew();
    await stepHeading("Forma de pagamento");

    await userEvent.click(radio("Cheque"));
    await continueToHolder();
    const [another] = screen.getAllByRole("button", { name: "Cadastrar e adicionar outra" });
    if (!another) throw new Error("no button");
    await userEvent.click(another);
    await stepHeading("Forma de pagamento");

    await fillBank();
    await waitFor(() => expect(reads).toBeGreaterThan(1));

    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    expect(textbox("Agência")).toHaveValue("0101");
    expect(textbox("Número da conta")).toHaveValue("12345-6");
  });
});

describe("PaymentAccountNewPage, errors from the API", { timeout: 30_000 }, () => {
  it("takes a repeated PIX key back to the first step, under the key", async () => {
    await openNew();
    serveRegister(() =>
      Response.json(
        errorBody("payment_account_exists", "Esta conta já está cadastrada para este parceiro."),
        { status: 409 },
      ),
    );

    await userEvent.click(radio("PIX"));
    await chooseKeyType("Celular");
    await paste("Chave PIX", "14999991111");
    await continueToHolder();
    await userEvent.click(button("Cadastrar conta para pagamento"));

    await stepHeading("Forma de pagamento");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription(
      "Esta conta já está cadastrada para este parceiro.",
    );
  });

  it("takes a repeated bank account back to the first step, under the number", async () => {
    await openNew();
    serveRegister(() =>
      Response.json(
        errorBody("payment_account_exists", "Esta conta já está cadastrada para este parceiro."),
        { status: 409 },
      ),
    );

    await fillBank();
    await continueToHolder();
    await userEvent.click(button("Cadastrar conta para pagamento"));

    await stepHeading("Forma de pagamento");
    expect(textbox("Número da conta")).toHaveAccessibleDescription(
      "Esta conta já está cadastrada para este parceiro.",
    );
  });

  it("shows a repeated boleto as an alert at the top of the first step", async () => {
    await openNew();
    serveRegister(() =>
      Response.json(
        errorBody("payment_account_exists", "Esta conta já está cadastrada para este parceiro."),
        { status: 409 },
      ),
    );

    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    await userEvent.click(button("Cadastrar conta para pagamento"));

    await stepHeading("Forma de pagamento");
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Esta conta já está cadastrada para este parceiro.");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(radio("Boleto")).not.toHaveAttribute("aria-invalid");

    await userEvent.click(radio("Cheque"));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  });

  it("puts a 422 on the holder under the holder's name, on the second step", async () => {
    await openNew();
    serveRegister(() =>
      Response.json(
        errorBody("invalid", "Informe o nome e o CPF ou CNPJ do titular.", "holder"),
        { status: 422 },
      ),
    );

    await userEvent.click(radio("Dinheiro"));
    await continueToHolder();
    await userEvent.click(radio("Outra pessoa"));
    await paste("Nome do titular", "Maria Souza");
    await paste("CPF ou CNPJ do titular", "11144477735");
    await userEvent.click(button("Cadastrar conta para pagamento"));

    await waitFor(() =>
      expect(textbox("Nome do titular")).toHaveAccessibleDescription(
        "Informe o nome e o CPF ou CNPJ do titular.",
      ),
    );
  });

  it("takes a 422 on the key back to the first step", async () => {
    await openNew();
    serveRegister(() =>
      Response.json(
        errorBody("invalid", "A chave PIX não é válida para o tipo escolhido.", "pix_key"),
        { status: 422 },
      ),
    );

    await userEvent.click(radio("PIX"));
    await chooseKeyType("E-mail");
    await paste("Chave PIX", "joao@fazenda.com.br");
    await continueToHolder();
    await userEvent.click(button("Cadastrar conta para pagamento"));

    await stepHeading("Forma de pagamento");
    expect(textbox("Chave PIX")).toHaveAccessibleDescription(
      "A chave PIX não é válida para o tipo escolhido.",
    );
  });
});

describe("PaymentAccountNewPage, the draft and the page states", { timeout: 30_000 }, () => {
  it("keeps the draft without the key, the branch, the number, or the holder's document", async () => {
    await openNew();

    await fillBank();
    await waitFor(() => expect(window.sessionStorage.getItem(DRAFT_KEY)).not.toBeNull(), {
      timeout: 2_500,
    });
    await continueToHolder();
    await userEvent.click(radio("Outra pessoa"));
    await paste("Nome do titular", "Maria Souza");
    await paste("CPF ou CNPJ do titular", "11144477735");

    await waitFor(
      () => {
        const draft = JSON.parse(window.sessionStorage.getItem(DRAFT_KEY) ?? "{}");
        expect(draft.values).toMatchObject({ holder_name: "Maria Souza", bank_code: "001" });
        expect(draft.omitted).toEqual(
          expect.arrayContaining(["branch", "number", "holder_document"]),
        );
      },
      { timeout: 2_500 },
    );
    const draft = JSON.parse(window.sessionStorage.getItem(DRAFT_KEY) ?? "{}");
    expect(draft.values).not.toHaveProperty("branch");
    expect(draft.values).not.toHaveProperty("number");
    expect(draft.values).not.toHaveProperty("holder_document");
    expect(draft.values).not.toHaveProperty("pix_key");
  });

  it("restores a draft and names what it did not keep", async () => {
    window.sessionStorage.setItem(
      DRAFT_KEY,
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "forma",
        furthest: "forma",
        values: { method: "pix", pix_key_type: "document", holder_kind: "partner", notes: "" },
        omitted: ["pix_key"],
      }),
    );
    await openNew();

    expect(screen.getByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(
      screen.getByText("Por segurança, não guardamos: Chave PIX. Preencha de novo."),
    ).toBeInTheDocument();
    expect(radio("PIX")).toBeChecked();
    expect(textbox("Chave PIX")).toHaveValue("");
  });

  it("goes back to the list on Cancelar", async () => {
    await openNew();

    await userEvent.click(button("Cancelar"));

    expect(router.push).toHaveBeenCalledWith(ACCOUNTS_PATH);
  });

  it("shows no permission without the permission to register", async () => {
    renderNew(restrictedTo("partner:read", "partner_payment_account:read"));

    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });

  it("shows the not-found state for a removed partner", async () => {
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    serveAccounts([]);
    renderNew();

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para parceiros" })).toHaveAttribute(
      "href",
      "/parceiros",
    );
  });

  it("goes back to the accounts, through the breadcrumb too, for who can read them", async () => {
    await openNew();

    const breadcrumb = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(
      within(breadcrumb)
        .getAllByRole("link")
        .map((link) => [link.textContent, link.getAttribute("href")]),
    ).toEqual([
      ["Parceiros", "/parceiros"],
      ["João da Silva", PARTNER_PATH],
      ["Contas para pagamento", ACCOUNTS_PATH],
      ["Nova conta para pagamento", null],
    ]);
  });

  it("returns to the partner's page for a member who can register but not read the accounts", async () => {
    servePartner();
    const reads = serveAccounts([]);
    const bodies = serveRegister();
    renderNew(restrictedTo("partner:read", "partner_payment_account:create"));
    await stepHeading("Forma de pagamento");

    const breadcrumb = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(
      within(breadcrumb)
        .getAllByRole("link")
        .map((link) => [link.textContent, link.getAttribute("href")]),
    ).toEqual([
      ["Parceiros", "/parceiros"],
      ["João da Silva", PARTNER_PATH],
      ["Nova conta para pagamento", null],
    ]);

    await userEvent.click(radio("Dinheiro"));
    await continueToHolder();
    const primary = screen.getByRole("checkbox", { name: "Conta principal" });
    expect(primary).toBeEnabled();
    expect(primary).not.toBeChecked();
    expect(primary).toHaveAccessibleDescription(
      "Se esta for a primeira conta de João da Silva, ela vira a principal sozinha.",
    );
    await userEvent.click(button("Cadastrar conta para pagamento"));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PARTNER_PATH));
    expect(bodies).toEqual([{ method: "cash" }]);
    expect(reads).toEqual([]);
  });

  it("sends primary true when that member checks the box, and cancels to the partner's page", async () => {
    servePartner();
    const bodies = serveRegister();
    renderNew(restrictedTo("partner:read", "partner_payment_account:create"));
    await stepHeading("Forma de pagamento");

    await userEvent.click(radio("Boleto"));
    await continueToHolder();
    await userEvent.click(screen.getByRole("checkbox", { name: "Conta principal" }));
    await userEvent.click(button("Cadastrar conta para pagamento"));
    await waitFor(() => expect(bodies).toEqual([{ method: "boleto", primary: true }]));
  });

  it("cancels to the partner's page without the accounts' read", async () => {
    servePartner();
    renderNew(restrictedTo("partner:read", "partner_payment_account:create"));
    await stepHeading("Forma de pagamento");

    await userEvent.click(button("Cancelar"));

    expect(router.push).toHaveBeenCalledWith(PARTNER_PATH);
  });
});
