import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { LOST_ANSWER_MESSAGE } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";
import { aPartner, aPartnerDetail, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { serveOpenItems } from "../test/partner-open-items";
import { PartnerEditPage, PartnerNewPage } from "./partner-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const address = {
  zip: "17500000",
  street: "Rua das Flores",
  number: "100",
  complement: null,
  district: "Centro",
  state: "SP",
  city: "Marília",
  city_code: "3529005",
};

const field = (name: string | RegExp) => screen.getByRole("textbox", { name });
const registerButton = () => screen.getByRole("button", { name: "Cadastrar parceiro" });

function renderNew(membership?: ActiveCompany["membership"]) {
  return renderInCompany(<PartnerNewPage />, membership ? { membership } : {});
}

function renderEdit(partner = aPartner({ id: "p1" }), membership?: ActiveCompany["membership"]) {
  server.use(http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(partner) })));
  return renderInCompany(<PartnerEditPage id="p1" />, membership ? { membership } : {});
}

function serveRegister() {
  const bodies: unknown[] = [];
  server.use(
    http.post("/partners", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: aPartner() });
    }),
  );
  return bodies;
}

function servePatch() {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/partners/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: aPartner({ id: "p1" }) });
    }),
  );
  return bodies;
}

async function paste(name: string | RegExp, text: string) {
  await userEvent.click(field(name));
  await userEvent.paste(text);
}

async function addPhone() {
  await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
  await screen.findAllByRole("button", { name: /^Remover telefone/ });
}

async function fillRequired(document = "52998224725") {
  await paste("Nome", "João da Silva");
  await paste("CPF ou CNPJ (opcional)", document);
  await addPhone();
  await paste("Telefone", "14999992222");
  await userEvent.click(screen.getByRole("checkbox", { name: "Produtor" }));
}

async function fillAddress(overrides: Partial<Record<string, string>> = {}) {
  const values = {
    CEP: "17500000",
    Rua: "Rua das Flores",
    "Número": "100",
    Bairro: "Centro",
    "Município": "Marília",
    "Código IBGE do município": "3529005",
    ...overrides,
  };
  await paste("CEP", values.CEP ?? "");
  await paste("Rua", values.Rua ?? "");
  await paste("Número", values["Número"] ?? "");
  await paste("Bairro", values.Bairro ?? "");
  await userEvent.click(screen.getByRole("combobox", { name: "UF" }));
  await userEvent.click(screen.getByRole("option", { name: "SP · São Paulo" }));
  await userEvent.click(screen.getByRole("button", { name: "Digitar o município e o código" }));
  await paste("Município", values["Município"] ?? "");
  await paste("Código IBGE do município", values["Código IBGE do município"] ?? "");
}

describe("PartnerNewPage, the document and the phone", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("masks a CPF while typing and a CNPJ once it grows", async () => {
    renderNew();

    await userEvent.type(field("CPF ou CNPJ (opcional)"), "52998224725");
    expect(field("CPF ou CNPJ (opcional)")).toHaveValue("529.982.247-25");
    await userEvent.clear(field("CPF ou CNPJ (opcional)"));
    await userEvent.type(field("CPF ou CNPJ (opcional)"), "11222333000181");
    expect(field("CPF ou CNPJ (opcional)")).toHaveValue("11.222.333/0001-81");
  });

  it("accepts an alphanumeric CNPJ in uppercase and sends it without punctuation", async () => {
    const bodies = serveRegister();
    renderNew();

    await paste("Nome", "Transportes Alfa");
    await userEvent.type(field("CPF ou CNPJ (opcional)"), "12abc34501de35");
    expect(field("CPF ou CNPJ (opcional)")).toHaveValue("12.ABC.345/01DE-35");
    await addPhone();
    await paste("Telefone", "1433332222");
    await userEvent.click(screen.getByRole("checkbox", { name: "Transportadora" }));
    await userEvent.click(registerButton());

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ document: "12ABC34501DE35", phones: [{ phone: "+551433332222", label: null, is_main: true }] });
  });

  it("masks a landline with ten digits", async () => {
    renderNew();
    await addPhone();

    await userEvent.type(field("Telefone"), "1433332222");

    expect(field("Telefone")).toHaveValue("(14) 3333-2222");
  });

  it.each([
    ["52998224726", "CPF inválido. Confira os números."],
    ["11222333000182", "CNPJ inválido. Confira os caracteres."],
    ["1234567", "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14."],
  ])("says why the document %s is refused", async (document, message) => {
    renderNew();

    await paste("CPF ou CNPJ (opcional)", document);
    await userEvent.click(registerButton());

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(field("CPF ou CNPJ (opcional)")).toHaveAttribute("aria-invalid", "true");
  });

  it("asks for the phone with DDD, and to check a phone that cannot exist", async () => {
    renderNew();
    await addPhone();

    await paste("Telefone", "999");
    await userEvent.click(registerButton());
    expect(await screen.findByText("Informe o telefone com DDD.")).toBeInTheDocument();

    await userEvent.clear(field("Telefone"));
    await userEvent.type(field("Telefone"), "0499999999");
    await userEvent.click(registerButton());
    expect(
      await screen.findByText("Confira o telefone. Exemplo: (14) 99999-9999."),
    ).toBeInTheDocument();
  });

  it("refuses a name above 200 characters", async () => {
    renderNew();

    await userEvent.click(field("Nome"));
    await userEvent.paste("A".repeat(201));
    await userEvent.click(registerButton());

    expect(await screen.findByText("O nome deve ter no máximo 200 caracteres.")).toBeInTheDocument();
  });
});

describe("PartnerNewPage, the inscrição estadual", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("keeps up to 14 digits only", async () => {
    renderNew();

    await userEvent.type(field(/Inscrição estadual/), "1234567890123456789");

    expect(field(/Inscrição estadual/)).toHaveValue("12345678901234");
  });

  it("turns isento typed in any case into ISENTO and sends it", async () => {
    const bodies = serveRegister();
    renderNew();

    await fillRequired();
    await userEvent.type(field(/Inscrição estadual/), "isento");
    expect(field(/Inscrição estadual/)).toHaveValue("ISENTO");
    await userEvent.click(registerButton());

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ state_registration: "ISENTO" });
  });

  it("says to use only numbers or ISENTO when a word was left half written", async () => {
    const bodies = serveRegister();
    renderNew();

    await fillRequired();
    await userEvent.type(field(/Inscrição estadual/), "ISE");
    await userEvent.click(registerButton());

    expect(await screen.findByText("Use só números ou escreva ISENTO.")).toBeInTheDocument();
    expect(field(/Inscrição estadual/)).toHaveAttribute("aria-invalid", "true");
    expect(bodies).toEqual([]);
  });

  it("sends no inscrição when it was left empty", async () => {
    const bodies = serveRegister();
    renderNew();

    await fillRequired();
    await userEvent.click(registerButton());

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("state_registration");
  });
});

describe("PartnerNewPage, the address", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  async function openAddress() {
    await userEvent.click(screen.getByRole("button", { name: "Endereço (opcional)" }));
  }

  it("says the CEP is invalid and the IBGE code is incomplete", async () => {
    renderNew();

    await fillRequired();
    await openAddress();
    await paste("CEP", "1750");
    await userEvent.click(screen.getByRole("button", { name: "Digitar o município e o código" }));
    await paste("Código IBGE do município", "35290");
    await userEvent.click(registerButton());

    expect(await screen.findByText("CEP inválido. Use 8 números.")).toBeInTheDocument();
    expect(screen.getByText("Código IBGE inválido. Use 7 números.")).toBeInTheDocument();
    expect(screen.getByText("Informe a rua.")).toBeInTheDocument();
    expect(screen.getByText("Informe o bairro.")).toBeInTheDocument();
    expect(screen.getByText("Informe o município.")).toBeInTheDocument();
  });

  it("accepts S/N as the number and an empty complement", async () => {
    const bodies = serveRegister();
    renderNew();

    await fillRequired();
    await openAddress();
    await fillAddress({ "Número": "S/N" });
    await userEvent.click(registerButton());

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      address: { ...address, number: "S/N", complement: null },
    });
  });

  it("opens the block and marks the field when the API refuses the CEP", async () => {
    server.use(
      http.post("/partners", ({ response }) =>
        response(422).json(errorBody("invalid", "CEP inválido.", "zip")),
      ),
    );
    renderNew();

    await fillRequired();
    await openAddress();
    await fillAddress();
    await openAddress();
    await userEvent.click(registerButton());

    await waitFor(() => expect(field("CEP")).toHaveAccessibleDescription("CEP inválido."));
    await waitFor(() => expect(field("CEP")).toHaveFocus());
    expect(screen.getByRole("button", { name: "Endereço (opcional)" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
  });

  it("puts a refused IBGE code under its own field", async () => {
    server.use(
      http.post("/partners", ({ response }) =>
        response(422).json(errorBody("invalid", "Código do município inválido.", "city_code")),
      ),
    );
    renderNew();

    await fillRequired();
    await openAddress();
    await fillAddress();
    await userEvent.click(registerButton());

    await waitFor(() =>
      expect(field("Código IBGE do município")).toHaveAccessibleDescription(
        "Código do município inválido.",
      ),
    );
  });
});

describe("PartnerNewPage, saving another and failing", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("keeps the form filled and focuses the document when Salvar e cadastrar outro meets a duplicate", async () => {
    server.use(
      http.post("/partners", ({ response }) =>
        response(409).json(
          errorBody(
            "partner_document_in_use",
            "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
          ),
        ),
      ),
    );
    renderNew();

    await fillRequired();
    const [, desktop] = screen.getAllByRole("button", { name: "Salvar e cadastrar outro" });
    await userEvent.click(desktop);

    await waitFor(() =>
      expect(field("CPF ou CNPJ (opcional)")).toHaveAccessibleDescription(
        "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
      ),
    );
    expect(field("Nome")).toHaveValue("João da Silva");
    expect(field("CPF ou CNPJ (opcional)")).toHaveFocus();
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.queryByText("Parceiro cadastrado. Formulário limpo.")).not.toBeInTheDocument();
  });

  it("goes to the list on the next plain Cadastrar after a failed Salvar e cadastrar outro", async () => {
    let answer = 0;
    server.use(
      http.post("/partners", ({ response }) => {
        answer += 1;
        return answer === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(201).json({ data: aPartner() });
      }),
    );
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    renderNew();

    await fillRequired();
    const [, desktop] = screen.getAllByRole("button", { name: "Salvar e cadastrar outro" });
    await userEvent.click(desktop);
    await waitFor(() => expect(answer).toBe(1));
    await userEvent.click(registerButton());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
  });

  it("clears the exempt choice and closes the address after saving another", async () => {
    server.use(
      http.post("/partners", ({ response }) => response(201).json({ data: aPartner() })),
    );
    renderNew();

    await fillRequired();
    await userEvent.click(screen.getByRole("checkbox", { name: "Isento de inscrição estadual" }));
    await userEvent.click(screen.getByRole("button", { name: "Endereço (opcional)" }));
    const [, desktop] = screen.getAllByRole("button", { name: "Salvar e cadastrar outro" });
    await userEvent.click(desktop);

    await waitFor(() => expect(field("Nome")).toHaveValue(""));
    expect(screen.getByRole("checkbox", { name: "Isento de inscrição estadual" })).not.toBeChecked();
    expect(field(/Inscrição estadual/)).toBeEnabled();
    expect(screen.getByRole("button", { name: "Endereço (opcional)" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
  });

  it("says that a server failure lost the answer and keeps what was typed", async () => {
    server.use(
      http.post("/partners", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderNew();

    await fillRequired();
    await userEvent.click(registerButton());

    expect(await screen.findByText(LOST_ANSWER_MESSAGE)).toBeInTheDocument();
    expect(field("Nome")).toHaveValue("João da Silva");
    expect(field("CPF ou CNPJ (opcional)")).toHaveValue("529.982.247-25");
    expect(screen.getByRole("checkbox", { name: "Produtor" })).toBeChecked();
    expect(registerButton()).toBeEnabled();
  });

  it("shows a network failure and keeps what was typed", async () => {
    server.use(http.post("/partners", () => HttpResponse.error()));
    renderNew();

    await fillRequired();
    await userEvent.click(registerButton());

    expect(await screen.findByText(LOST_ANSWER_MESSAGE)).toBeInTheDocument();
    expect(field("Nome")).toHaveValue("João da Silva");
  });

  it("puts a 422 invalid on the name under the field", async () => {
    server.use(
      http.post("/partners", ({ response }) =>
        response(422).json(errorBody("invalid", "O nome tem caracteres inválidos.", "name")),
      ),
    );
    renderNew();

    await fillRequired();
    await userEvent.click(registerButton());

    await waitFor(() =>
      expect(field("Nome")).toHaveAccessibleDescription("O nome tem caracteres inválidos."),
    );
    expect(field("Nome")).toHaveFocus();
  });

  it("does not register twice while the request runs", async () => {
    let calls = 0;
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/partners", async ({ response }) => {
        calls += 1;
        await gate;
        return response(201).json({ data: aPartner() });
      }),
    );
    renderNew();

    await fillRequired();
    await userEvent.type(field("Nome"), "{Enter}");
    expect(await screen.findByRole("button", { name: "Cadastrando…" })).toBeDisabled();
    await userEvent.keyboard("{Enter}");
    release();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
    expect(calls).toBe(1);
  });

  it("asks before discarding what was typed", async () => {
    renderNew();

    await userEvent.type(field("Nome"), "João");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = screen.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
  });

  it("goes back at once when nothing was typed", async () => {
    renderNew();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(router.push).toHaveBeenCalledWith("/parceiros");
  });

  it("groups the types in a fieldset and reads the error with the group", async () => {
    renderNew();

    await userEvent.click(registerButton());

    const group = await screen.findByRole("group", { name: "Tipo de parceiro" });
    await waitFor(() =>
      expect(group).toHaveAccessibleDescription("Escolha pelo menos um tipo."),
    );
    expect(within(group).getAllByRole("checkbox")).toHaveLength(8);
  });
});

describe("PartnerEditPage, changes", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("sends only the phones when the number changed to a landline", async () => {
    const bodies = servePatch();
    renderEdit();

    await userEvent.clear(await screen.findByRole("textbox", { name: "Telefone" }));
    await userEvent.type(field("Telefone"), "1433332222");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ phones: [{ phone: "+551433332222", label: null, is_main: true }] }]));
  });

  it("sends the changed document and the types when they change", async () => {
    const bodies = servePatch();
    renderEdit();

    await userEvent.clear(await screen.findByRole("textbox", { name: "CPF ou CNPJ (opcional)" }));
    await userEvent.type(field("CPF ou CNPJ (opcional)"), "11144477735");
    await userEvent.click(screen.getByRole("checkbox", { name: "Produtor" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Motorista" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(bodies).toEqual([{ document: "11144477735", types: ["driver"] }]),
    );
  });

  it("puts the duplicate document of an update under the field", async () => {
    server.use(
      http.patch("/partners/{id}", ({ response }) =>
        response(409).json(
          errorBody(
            "partner_document_in_use",
            "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
          ),
        ),
      ),
    );
    renderEdit();

    await userEvent.clear(await screen.findByRole("textbox", { name: "CPF ou CNPJ (opcional)" }));
    await userEvent.type(field("CPF ou CNPJ (opcional)"), "11144477735");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(field("CPF ou CNPJ (opcional)")).toHaveAccessibleDescription(
        "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
      ),
    );
    await waitFor(() => expect(field("CPF ou CNPJ (opcional)")).toHaveFocus());
  });

  it("sends the whole address when only the complement changed", async () => {
    const bodies = servePatch();
    renderEdit(aPartner({ id: "p1", address }));

    await userEvent.type(await screen.findByRole("textbox", { name: /Complemento/ }), "Sala 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(bodies).toEqual([{ address: { ...address, complement: "Sala 2" } }]),
    );
  });

  it("sends ISENTO when the exempt box is ticked on a partner that had a number", async () => {
    const bodies = servePatch();
    renderEdit(aPartner({ id: "p1", state_registration: "123456789" }));

    await userEvent.click(
      await screen.findByRole("checkbox", { name: "Isento de inscrição estadual" }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ state_registration: "ISENTO" }]));
  });

  it("loads a partner that is exempt with the field disabled", async () => {
    renderEdit(aPartner({ id: "p1", state_registration: "ISENTO" }));

    expect(
      await screen.findByRole("checkbox", { name: "Isento de inscrição estadual" }),
    ).toBeChecked();
    expect(field(/Inscrição estadual/)).toBeDisabled();
    expect(field(/Inscrição estadual/)).toHaveValue("ISENTO");
  });

  it("sends nothing when nothing changed", async () => {
    const bodies = servePatch();
    renderEdit();

    await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
    expect(bodies).toEqual([]);
  });

  it("asks before discarding a change", async () => {
    renderEdit();

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " Jr");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(screen.getByRole("alertdialog", { name: "Descartar as alterações?" })).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("keeps the removal in the header only for who can delete", async () => {
    const first = renderEdit(
      aPartner({ id: "p1" }),
      restrictedTo("partner:read", "partner:update"),
    );
    await screen.findByRole("heading", { level: 1, name: "João da Silva" });
    expect(screen.queryByRole("button", { name: "Remover parceiro" })).not.toBeInTheDocument();
    first.unmount();

    renderEdit(
      aPartner({ id: "p1" }),
      restrictedTo("partner:read", "partner:update", "partner:delete"),
    );
    expect(await screen.findByRole("button", { name: "Remover parceiro" })).toBeInTheDocument();
  });

  it("shows a conflict on removal in a toast and keeps the dialog open", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.delete("/partners/{id}", ({ response }) =>
        response(409).json(
          errorBody(
            "conflict",
            "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
          ),
        ),
      ),
    );
    serveOpenItems();
    renderEdit();

    await userEvent.click(await screen.findByRole("button", { name: "Remover parceiro" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover o parceiro João da Silva?" });
    const confirm = within(dialog).getByRole("button", { name: "Remover" });
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.",
      ),
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });
});
