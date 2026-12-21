import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, aPartnerDetail, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { PartnerEditPage, PartnerNewPage } from "./partner-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const field = (name: string | RegExp) => screen.getByRole("textbox", { name });

const withPhones = aPartner({
  id: "p1",
  phone: "+5514999991111",
  phones: [
    { phone: "+5514999991111", label: "Celular", is_main: true },
    { phone: "+551433332222", label: null, is_main: false },
  ],
});

function servePartner(partner = withPhones) {
  server.use(http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(partner) })));
}

function servePatch() {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/partners/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: withPhones });
    }),
  );
  return bodies;
}

async function paste(name: string | RegExp, text: string) {
  await userEvent.click(field(name));
  await userEvent.paste(text);
}

async function openEdit() {
  renderInCompany(<PartnerEditPage id="p1" />);
  await screen.findByRole("heading", { level: 1, name: "João da Silva" });
}

beforeEach(() => {
  resetNavigation();
});

describe("partner phones in the form", { timeout: 30_000 }, () => {
  it("starts with no rows, the empty line and an optional legend", () => {
    renderInCompany(<PartnerNewPage />);
    expect(screen.getByText("Telefones (opcional)")).toBeInTheDocument();
    expect(screen.getByText("Nenhum telefone cadastrado.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /^Telefone/ })).toBeNull();
    expect(screen.queryByRole("radio", { name: /^(?!Pessoa)/ })).toBeNull();
    expect(screen.queryByRole("textbox", { name: /Rótulo/ })).toBeNull();
  });

  it("registers a partner with only the document, sending no phones", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/partners", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aPartner() });
      }),
    );
    renderInCompany(<PartnerNewPage />);
    await paste("Nome", "João da Silva");
    await paste("CPF ou CNPJ (opcional)", "52998224725");
    await userEvent.click(screen.getByRole("checkbox", { name: "Produtor" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ phones: [] });
    expect(screen.queryByText("Informe o telefone com DDD.")).toBeNull();
  });

  it("a single row has no radio, the first added row is the principal, and removing it returns to the empty line", async () => {
    renderInCompany(<PartnerNewPage />);
    const add = screen.getByRole("button", { name: "Adicionar telefone" });
    await userEvent.click(add);
    expect(field("Telefone")).toHaveFocus();
    expect(screen.queryByRole("radio", { name: /^(?!Pessoa)/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Remover telefone 1" }));
    expect(screen.getByText("Nenhum telefone cadastrado.")).toBeInTheDocument();
    expect(add).toHaveFocus();
    expect(screen.getAllByRole("status").some((el) => el.textContent === "Telefone removido. Nenhum telefone.")).toBe(true);
  });

  it("keeps an empty row as an error on save", async () => {
    renderInCompany(<PartnerNewPage />);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByText("Informe o telefone com DDD.")).toBeInTheDocument();
  });

  it("removing the last stored phone on edit sends an empty list", async () => {
    servePartner(aPartner({ id: "p1", phones: [{ phone: "+5514999991111", label: null, is_main: true }] }));
    const bodies = servePatch();
    await openEdit();
    await userEvent.click(screen.getByRole("button", { name: "Remover telefone 1" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({ phones: [] });
  });

  it("says there is no phone in the read-only view", async () => {
    servePartner(aPartner({ id: "p1", phone: null, phones: [] }));
    renderInCompany(<PartnerEditPage id="p1" />, { membership: restrictedTo("partner:read") });
    await screen.findByRole("heading", { level: 1, name: "João da Silva" });
    expect(screen.getByText("Nenhum telefone cadastrado.")).toBeInTheDocument();
    expect(screen.getByText("Telefones")).toBeInTheDocument();
  });

  it("adds a row with focus, announces it, and stops at five with the limit text", async () => {
    renderInCompany(<PartnerNewPage />);
    const add = screen.getByRole("button", { name: "Adicionar telefone" });
    await userEvent.click(add);
    await userEvent.click(add);
    expect(field("Telefone 2")).toHaveFocus();
    expect(screen.getAllByRole("status").some((el) => el.textContent === "Telefone adicionado. 2 telefones.")).toBe(true);
    expect(screen.getByRole("radio", { name: "Principal, telefone 1" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Principal, telefone 2" })).not.toBeChecked();
    for (let i = 0; i < 3; i += 1) await userEvent.click(add);
    expect(screen.getAllByRole("textbox", { name: /^Telefone \d$/ })).toHaveLength(5);
    expect(add).toBeDisabled();
    expect(add).toHaveAccessibleDescription("Limite de 5 telefones.");
    await userEvent.click(screen.getByRole("button", { name: "Remover telefone 5" }));
    expect(add).toBeEnabled();
    expect(screen.queryByText("Limite de 5 telefones.")).toBeNull();
  });

  it("registers with phones, the chosen principal, and not the old phone field", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/partners", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aPartner() });
      }),
    );
    renderInCompany(<PartnerNewPage />);
    await paste("Nome", "João da Silva");
    await paste("CPF ou CNPJ (opcional)", "52998224725");
    await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
    await paste("Telefone", "14999992222");
    await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
    await userEvent.click(field("Telefone 2"));
    await userEvent.paste("1433332222");
    await userEvent.click(screen.getByRole("radio", { name: "Principal, telefone 2" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Produtor" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      phones: [
        { phone: "+5514999992222", label: null, is_main: false },
        { phone: "+551433332222", label: null, is_main: true },
      ],
    });
    expect(bodies[0]).not.toHaveProperty("phone");
  });

  it("flags the same number twice under the second row and an empty extra row", async () => {
    renderInCompany(<PartnerNewPage />);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
    await paste("Telefone", "14999992222");
    await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
    await userEvent.click(field("Telefone 2"));
    await userEvent.paste("14999992222");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByText("Este telefone já está na lista.")).toBeInTheDocument();
    expect(field("Telefone 2")).toHaveAccessibleDescription("Este telefone já está na lista.");
    await userEvent.clear(field("Telefone 2"));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByText("Informe o telefone com DDD.")).toBeInTheDocument();
  });

  it("loads the principal first and sends phones only when the list changed", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    servePartner();
    const bodies = servePatch();
    await openEdit();
    expect(field("Telefone 1")).toHaveValue("(14) 99999-1111");
    expect(field("Telefone 2")).toHaveValue("(14) 3333-2222");
    expect(screen.getByRole("radio", { name: "Principal, telefone 1" })).toBeChecked();

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(bodies).toEqual([]);
  });

  it("sends the stored labels back although the label field is off", async () => {
    servePartner();
    const bodies = servePatch();
    await openEdit();
    await userEvent.click(screen.getByRole("radio", { name: "Principal, telefone 2" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      phones: [
        { phone: "+5514999991111", label: "Celular", is_main: false },
        { phone: "+551433332222", label: null, is_main: true },
      ],
    });
  });

  it("checks the clicked radio and follows the arrow keys", async () => {
    servePartner();
    await openEdit();
    const second = screen.getByRole("radio", { name: "Principal, telefone 2" });
    await userEvent.click(second);
    expect(second).toBeChecked();
    expect(screen.getByRole("radio", { name: "Principal, telefone 1" })).not.toBeChecked();
    screen.getByRole("radio", { name: "Principal, telefone 1" }).focus();
    await userEvent.keyboard("{ArrowDown}");
    expect(second).toBeChecked();
    await userEvent.keyboard("{ArrowUp}");
    expect(screen.getByRole("radio", { name: "Principal, telefone 1" })).toBeChecked();
  });

  it("treats a blank stored label like no label when deciding if the list changed", async () => {
    const spaced = aPartner({
      id: "p1",
      phones: [{ phone: "+5514999992222", label: "  ", is_main: true }],
    });
    servePartner(spaced);
    const bodies = servePatch();
    await openEdit();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Salvando…" })).toBeNull());
    expect(bodies).toEqual([]);
  });

  it("moves focus to the first radio on an API error about the phones", async () => {
    servePartner();
    server.use(
      http.patch("/partners/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", "Telefone inválido.", "phones")),
      ),
    );
    await openEdit();
    await userEvent.click(screen.getByRole("radio", { name: "Principal, telefone 2" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByText("Telefone inválido.");
    await waitFor(() => expect(screen.getByRole("radio", { name: "Principal, telefone 1" })).toHaveFocus());
  });

  it("drops the stored label of a row whose number was edited", async () => {
    servePartner();
    const bodies = servePatch();
    await openEdit();
    await userEvent.clear(field("Telefone 1"));
    await userEvent.paste("14988887777");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      phones: [
        { phone: "+5514988887777", label: null, is_main: true },
        { phone: "+551433332222", label: null, is_main: false },
      ],
    });
  });

  it("removing the principal chooses nobody: asks to choose and does not save", async () => {
    servePartner(
      aPartner({
        id: "p1",
        phones: [
          { phone: "+5514999991111", label: null, is_main: true },
          { phone: "+551433332222", label: null, is_main: false },
          { phone: "+551433334444", label: null, is_main: false },
        ],
      }),
    );
    const bodies = servePatch();
    await openEdit();
    await userEvent.click(screen.getByRole("button", { name: "Remover telefone 1" }));
    expect(await screen.findByText("Escolha qual telefone é o principal.")).toBeInTheDocument();
    expect(screen.getAllByRole("radio").every((radio) => !(radio as HTMLButtonElement).getAttribute("aria-checked")?.includes("true"))).toBe(true);
    expect(field("Telefone 1")).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(bodies).toEqual([]);
    await userEvent.click(screen.getByRole("radio", { name: "Principal, telefone 2" }));
    await waitFor(() => expect(screen.queryByText("Escolha qual telefone é o principal.")).toBeNull());
  });

  it("removing down to one row keeps it as the principal", async () => {
    servePartner();
    const bodies = servePatch();
    await openEdit();
    await userEvent.click(screen.getByRole("button", { name: "Remover telefone 1" }));
    expect(screen.queryByRole("radio", { name: /^(?!Pessoa)/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({ phones: [{ phone: "+551433332222", label: null, is_main: true }] });
  });

  it("shows an API 422 on the phones list with its message", async () => {
    servePartner();
    server.use(
      http.patch("/partners/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", "Telefone inválido.", "phones")),
      ),
    );
    await openEdit();
    await userEvent.click(screen.getByRole("radio", { name: "Principal, telefone 2" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Telefone inválido.")).toBeInTheDocument();
  });

  it("lists every number with the principal marked in the read-only view", async () => {
    servePartner();
    renderInCompany(<PartnerEditPage id="p1" />, { membership: restrictedTo("partner:read") });
    await screen.findByRole("heading", { level: 1, name: "João da Silva" });
    const items = screen.getAllByRole("listitem").filter((item) => /\(14\) \d/.test(item.textContent ?? ""));
    expect(items).toHaveLength(2);
    expect(items[0]).toHaveTextContent("(14) 99999-1111");
    expect(items[0]).toHaveTextContent("Principal");
    expect(items[0]).not.toHaveTextContent("Celular");
    expect(items[1]).not.toHaveTextContent("Principal");
  });
});
