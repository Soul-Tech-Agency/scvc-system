import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aPartner, aPartnerDetail, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { serveOpenItems } from "../test/partner-open-items";
import { PartnerEditPage, PartnerNewPage } from "./partner-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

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

const full = aPartner({
  id: "p1",
  types: ["producer", "customer"],
  state_registration: "123456789",
  address,
});

const field = (name: string | RegExp) => screen.getByRole("textbox", { name });

function renderNew(membership?: ActiveCompany["membership"]) {
  return renderInCompany(<PartnerNewPage />, membership ? { membership } : {});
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

async function paste(name: string, text: string) {
  await userEvent.click(field(name));
  await userEvent.paste(text);
}

async function addPhone() {
  await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
  await screen.findAllByRole("button", { name: /^Remover telefone/ });
}

async function fillRequired() {
  await paste("Nome", "João da Silva");
  await paste("CPF ou CNPJ (opcional)", "52998224725");
  await addPhone();
  await paste("Telefone", "14999992222");
  await userEvent.click(screen.getByRole("checkbox", { name: "Produtor" }));
}

async function fillAddress() {
  await paste("CEP", "17500000");
  await paste("Rua", "Rua das Flores");
  await paste("Número", "100");
  await paste("Bairro", "Centro");
  await userEvent.click(screen.getByRole("combobox", { name: "UF" }));
  await userEvent.click(screen.getByRole("option", { name: "SP · São Paulo" }));
  await userEvent.click(screen.getByRole("button", { name: "Digitar o município e o código" }));
  await paste("Município", "Marília");
  await paste("Código IBGE do município", "3529005");
}

function servePartner(partner = full) {
  let reads = 0;
  server.use(
    http.get("/partners/{id}", ({ response }) => {
      reads += 1;
      return response(200).json({ data: aPartnerDetail(partner) });
    }),
  );
  return () => reads;
}

function renderEdit(membership?: ActiveCompany["membership"]) {
  return renderInCompany(<PartnerEditPage id="p1" />, membership ? { membership } : {});
}

describe("PartnerNewPage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("opens on Nome with the address closed and the clerk's three buttons", () => {
    renderNew();

    expect(screen.getByRole("heading", { level: 1, name: "Novo parceiro" })).toBeInTheDocument();
    expect(field("Nome")).toHaveFocus();
    expect(screen.getByRole("group", { name: "Tipo de parceiro" })).toHaveAccessibleDescription(
      "Escolha pelo menos um.",
    );
    expect(field(/Inscrição estadual/)).toHaveAccessibleDescription(
      "Necessária nas notas emitidas para este parceiro, quando ele tem.",
    );
    expect(screen.getByRole("checkbox", { name: "Isento de inscrição estadual" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Endereço (opcional)" })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    expect(screen.queryByRole("textbox", { name: "CEP" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cadastrar parceiro" })).toHaveAttribute("type", "submit");
    expect(screen.getAllByRole("button", { name: "Salvar e cadastrar outro" })).toHaveLength(2);
  });

  it("says what is missing and focuses the first field", async () => {
    renderNew();

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    expect(await screen.findByText("Informe o nome.")).toBeInTheDocument();
    expect(screen.getByText("Informe se é pessoa física ou jurídica.")).toBeInTheDocument();
    expect(screen.queryByText("Informe o telefone com DDD.")).toBeNull();
    expect(screen.queryByText("Informe pelo menos um telefone.")).toBeNull();
    expect(screen.getByText("Escolha pelo menos um tipo.")).toBeInTheDocument();
    await waitFor(() => expect(field("Nome")).toHaveFocus());
  });

  it("registers a partner with the normalized values and goes back to the list", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const bodies = serveRegister();
    renderNew();

    await fillRequired();
    await userEvent.click(screen.getByRole("checkbox", { name: "Cliente" }));
    await userEvent.type(field(/Inscrição estadual/), "12.345-678a");
    expect(field(/Inscrição estadual/)).toHaveValue("12345678");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
    expect(bodies).toEqual([
      {
        name: "João da Silva",
        document: "52998224725",
        phones: [{ phone: "+5514999992222", label: null, is_main: true }],
        types: ["producer", "customer"],
        state_registration: "12345678",
      },
    ]);
    expect(success).toHaveBeenCalledWith("Parceiro cadastrado.");
  });

  it("marks the partner exempt of the inscrição estadual", async () => {
    const bodies = serveRegister();
    renderNew();

    await fillRequired();
    const exempt = screen.getByRole("checkbox", { name: "Isento de inscrição estadual" });
    await userEvent.click(exempt);
    expect(field(/Inscrição estadual/)).toHaveValue("ISENTO");
    expect(field(/Inscrição estadual/)).toBeDisabled();
    await userEvent.click(exempt);
    expect(field(/Inscrição estadual/)).toHaveValue("");
    expect(field(/Inscrição estadual/)).toBeEnabled();
    await userEvent.click(exempt);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ state_registration: "ISENTO" });
  });

  it("asks for the whole address once a field of it is filled, and clears it", async () => {
    const bodies = serveRegister();
    renderNew();

    await fillRequired();
    await userEvent.click(screen.getByRole("button", { name: "Endereço (opcional)" }));
    await userEvent.type(field("Rua"), "Rua das Flores");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    expect(await screen.findByText("Informe o CEP.")).toBeInTheDocument();
    expect(screen.getByText("Informe o número. Use S/N se não houver.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a UF.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Limpar endereço" }));
    expect(field("Rua")).toHaveValue("");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("address");
  });

  it("sends a full address", async () => {
    const bodies = serveRegister();
    renderNew();

    await fillRequired();
    await userEvent.click(screen.getByRole("button", { name: "Endereço (opcional)" }));
    await fillAddress();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ address });
  });

  it("saves and empties the form for the next partner", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const bodies = serveRegister();
    renderNew();

    await fillRequired();
    const [, desktop] = screen.getAllByRole("button", { name: "Salvar e cadastrar outro" });
    await userEvent.click(desktop);

    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(field("Nome")).toHaveValue(""));
    expect(field("CPF ou CNPJ (opcional)")).toHaveValue("");
    expect(screen.getByRole("checkbox", { name: "Produtor" })).not.toBeChecked();
    expect(success).toHaveBeenCalledWith("Parceiro cadastrado.");
    expect(screen.getByText("Parceiro cadastrado. Formulário limpo.")).toBeInTheDocument();
    await waitFor(() => expect(field("Nome")).toHaveFocus());
    expect(router.push).not.toHaveBeenCalled();

    await fillRequired();
    await userEvent.type(field("Nome"), "{Enter}");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
    expect(bodies).toHaveLength(2);
  });

  it("puts a document in use under CPF ou CNPJ and focuses it", async () => {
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
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    await waitFor(() =>
      expect(field("CPF ou CNPJ (opcional)")).toHaveAccessibleDescription(
        "Já existe um parceiro com este CPF ou CNPJ nesta companhia.",
      ),
    );
    await waitFor(() => expect(field("CPF ou CNPJ (opcional)")).toHaveFocus());
  });

  it("opens the address for an invalid field of it, and alerts one the form does not have", async () => {
    let answer = 0;
    server.use(
      http.post("/partners", ({ response }) => {
        answer += 1;
        return answer === 1
          ? response(422).json(errorBody("invalid", "A rua tem caracteres inválidos.", "street"))
          : response(422).json(errorBody("invalid", "Campo desconhecido.", "other"));
      }),
    );
    renderNew();

    await fillRequired();
    await userEvent.click(screen.getByRole("button", { name: "Endereço (opcional)" }));
    await fillAddress();
    await userEvent.click(screen.getByRole("button", { name: "Endereço (opcional)" }));
    expect(screen.queryByRole("textbox", { name: "Rua" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    await waitFor(() =>
      expect(field("Rua")).toHaveAccessibleDescription("A rua tem caracteres inválidos."),
    );
    await userEvent.type(field("Rua"), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Campo desconhecido.");
  });

  it("shows the forbidden state without partner:create", () => {
    renderNew(restrictedTo("partner:read"));

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("PartnerEditPage", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("shows the partner's pages under the header, and none on a new partner", async () => {
    servePartner();
    const first = renderEdit();

    const nav = await screen.findByRole("navigation", { name: "Páginas do parceiro" });
    expect(within(nav).getAllByRole("link").map((link) => link.textContent)).toEqual([
      "Dados",
      "Contas para pagamento",
      "Impostos retidos",
    ]);
    first.unmount();

    const second = renderEdit(restrictedTo("partner:read"));
    expect(await screen.findByRole("heading", { level: 1, name: "João da Silva" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Páginas do parceiro" })).not.toBeInTheDocument();
    second.unmount();

    renderNew();
    expect(screen.getByRole("heading", { level: 1, name: "Novo parceiro" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Páginas do parceiro" })).not.toBeInTheDocument();
  });

  it("offers Nova conta para pagamento only to who can register accounts but not read them", async () => {
    servePartner();
    const first = renderEdit(restrictedTo("partner:read", "partner_payment_account:create"));

    expect(
      await screen.findByRole("link", { name: "Nova conta para pagamento" }),
    ).toHaveAttribute("href", "/parceiros/p1/contas-para-pagamento/nova");
    first.unmount();

    const second = renderEdit();
    expect(await screen.findByRole("heading", { level: 1, name: "João da Silva" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Nova conta para pagamento" })).not.toBeInTheDocument();
    second.unmount();

    renderEdit(
      restrictedTo("partner:read", "partner_payment_account:create", "partner_payment_account:read"),
    );
    expect(await screen.findByRole("heading", { level: 1, name: "João da Silva" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Nova conta para pagamento" })).not.toBeInTheDocument();
  });

  it("loads the partner with the address open and sends only what changed", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    servePartner();
    let sent: unknown = null;
    server.use(
      http.patch("/partners/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: { ...full, name: "João Silva" } });
      }),
    );
    renderEdit();

    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(await screen.findByRole("heading", { level: 1, name: "João da Silva" })).toBeInTheDocument();
    expect(field("Nome")).toHaveValue("João da Silva");
    expect(field("CPF ou CNPJ (opcional)")).toHaveValue("529.982.247-25");
    expect(field("Telefone")).toHaveValue("(14) 99999-2222");
    expect(screen.getByRole("checkbox", { name: "Cliente" })).toBeChecked();
    expect(field(/Inscrição estadual/)).toHaveValue("123456789");
    expect(screen.getByRole("button", { name: "Endereço (opcional)" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    expect(field("CEP")).toHaveValue("17500-000");
    expect(screen.getByRole("button", { name: "Remover parceiro" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar e cadastrar outro" })).not.toBeInTheDocument();

    await userEvent.clear(field("Nome"));
    await userEvent.type(field("Nome"), "João Silva");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
    expect(sent).toEqual({ name: "João Silva" });
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
  });

  it("clears the inscrição estadual and the address with null", async () => {
    servePartner();
    let sent: unknown = null;
    server.use(
      http.patch("/partners/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: full });
      }),
    );
    renderEdit();

    await userEvent.clear(await screen.findByRole("textbox", { name: /Inscrição estadual/ }));
    await userEvent.click(screen.getByRole("button", { name: "Limpar endereço" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(sent).toEqual({ state_registration: null, address: null }));
  });

  it("explains a conflict and loads the partner again on Atualizar", async () => {
    let name = "João da Silva";
    server.use(
      http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail({ ...full, name }) })),
      http.patch("/partners/{id}", ({ response }) =>
        response(409).json(
          errorBody("conflict", "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente."),
        ),
      ),
    );
    renderEdit();

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " Jr");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Este registro já existe ou foi alterado por outra pessoa.");

    name = "João S.";
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(field("Nome")).toHaveValue("João S."));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("removes the partner from its page, after the warning of what is open", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    servePartner();
    serveOpenItems({ balance: 1 });
    server.use(
      http.delete("/partners/{id}", ({ response }) =>
        response(200).json({ data: { ...full, deleted_at: "2026-10-15T10:00:00Z" } }),
      ),
    );
    renderEdit();

    await userEvent.click(await screen.findByRole("button", { name: "Remover parceiro" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover o parceiro João da Silva?" });
    expect(await within(dialog).findByRole("link", { name: /^1 saldo no estoque/ })).toHaveAttribute(
      "href",
      "/estoque/saldos?dono=p1&safra=todas",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover mesmo assim" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
    expect(success).toHaveBeenCalledWith("Parceiro removido.");
  });

  it("shows a reader the data read-only with Voltar", async () => {
    servePartner(aPartner({ id: "p1", state_registration: "ISENTO", address }));
    renderEdit(restrictedTo("partner:read", "partner:delete"));

    expect(
      await screen.findByText("Você pode ver estes dados, mas não pode alterá-los."),
    ).toBeInTheDocument();
    expect(screen.getByText("529.982.247-25")).toBeInTheDocument();
    expect(screen.getByText("Isento")).toBeInTheDocument();
    expect(screen.getByText("17500-000")).toBeInTheDocument();
    expect(screen.getByText("SP · São Paulo")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", "/parceiros");
    expect(screen.getByRole("button", { name: "Remover parceiro" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("removes the partner from the read-only view of a member with partner:delete", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    servePartner();
    let removed = false;
    server.use(
      http.delete("/partners/{id}", ({ response }) => {
        removed = true;
        return response(200).json({ data: { ...full, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    renderEdit(restrictedTo("partner:read", "partner:delete"));

    expect(
      await screen.findByText("Você pode ver estes dados, mas não pode alterá-los."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover parceiro" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover o parceiro João da Silva?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
    expect(removed).toBe(true);
    expect(success).toHaveBeenCalledWith("Parceiro removido.");
  });

  it("hides Remover parceiro from who may change but not remove", async () => {
    servePartner();
    renderEdit(restrictedTo("partner:read", "partner:update"));

    expect(await screen.findByRole("textbox", { name: "Nome" })).toHaveValue("João da Silva");
    expect(screen.queryByRole("button", { name: "Remover parceiro" })).not.toBeInTheDocument();
  });

  it("says when a partner has no inscrição and no address", async () => {
    servePartner(aPartner({ id: "p1" }));
    renderEdit(restrictedTo("partner:read"));

    expect(await screen.findByText("Sem inscrição")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover parceiro" })).not.toBeInTheDocument();
    expect(screen.getByText("Endereço")).toBeInTheDocument();
    expect(screen.getByText("não informado")).toBeInTheDocument();
  });

  it("shows the not-found state and the forbidden state", async () => {
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    const first = renderEdit();
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para parceiros" })).toHaveAttribute(
      "href",
      "/parceiros",
    );
    first.unmount();

    renderEdit(restrictedTo("member:read"));
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("stays where the member went when the answer of an edit comes after leaving", async () => {
    const success = vi.spyOn(notify, "success");
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => {
      answer = resolve;
    });
    let sent = 0;
    server.use(
      http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(full) })),
      http.patch("/partners/{id}", async ({ response }) => {
        sent += 1;
        await waiting;
        return response(200).json({ data: aPartner() });
      }),
    );
    const view = renderEdit();
    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " Neto");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent).toBe(1));
    view.unmount();
    answer();
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(router.push).not.toHaveBeenCalled();
  });

  it("offers Tentar de novo when loading fails", async () => {
    let fail = true;
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        fail
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: aPartnerDetail(full) }),
      ),
    );
    renderEdit();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "João da Silva" })).toBeInTheDocument();
  });
});
