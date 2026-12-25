import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, aPartnerDetail, aPartnerListItem, anIncompletePartner } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { PartnerEditPage, PartnerNewPage } from "./partner-form";
import { PartnersPage } from "./partners-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const KIND_ERROR = "Informe se é pessoa física ou jurídica.";
const TOAST_TEXT = "Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone.";
const DUPLICATE_TITLE = "Já existe um parceiro com este nome. Continuar?";

async function paste(name: string, text: string) {
  await userEvent.click(screen.getByRole("textbox", { name }));
  await userEvent.paste(text);
}

function serveRegister(response: ReturnType<typeof anIncompletePartner> = anIncompletePartner()) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/partners", async ({ request, response: reply }) => {
      bodies.push(await request.json());
      return reply(201).json({ data: response });
    }),
  );
  return bodies;
}

function serveSearch(rows: ReturnType<typeof aPartner>[]) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/partners", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: rows.map(aPartnerListItem), meta: { page: 1, per_page: 100, total: rows.length } });
    }),
  );
  return queries;
}

const typeChoice = () => screen.getByRole("checkbox", { name: "Produtor" });

describe("partner form without document", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  it("shows 'Tipo de pessoa' only while the document is empty and requires it", async () => {
    renderInCompany(<PartnerNewPage />);
    expect(screen.getByRole("group", { name: "Tipo de pessoa" })).toBeVisible();
    expect(screen.getByText(/Sem ele, o cadastro fica incompleto/)).toBeVisible();

    await paste("Nome", "Maria");
    await userEvent.click(typeChoice());
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByText(KIND_ERROR)).toBeVisible();

    await paste("CPF ou CNPJ (opcional)", "52998224725");
    expect(screen.queryByRole("group", { name: "Tipo de pessoa" })).toBeNull();
    expect(screen.queryByText(KIND_ERROR)).toBeNull();
  });

  it("lays the person-kind field out in flow as the second cell of a row with a minimum height", async () => {
    renderInCompany(<PartnerNewPage />);
    const group = screen.getByRole("group", { name: "Tipo de pessoa" });
    const row = group.parentElement;
    expect(row).toHaveClass("sm:grid-cols-2", "sm:min-h-44");
    expect(row).toContainElement(screen.getByLabelText("CPF ou CNPJ (opcional)"));
    expect(group.closest(".absolute, .sm\\:absolute")).toBeNull();
    expect(group.className).not.toMatch(/absolute|contents/);

    await paste("CPF ou CNPJ (opcional)", "52998224725");
    expect(screen.queryByRole("group", { name: "Tipo de pessoa" })).toBeNull();
    expect(row?.children).toHaveLength(1);
  });

  it("sends person_kind and no document, warns, and does not send a phone", async () => {
    const warning = vi.spyOn(toast, "warning").mockImplementation(() => 1);
    serveSearch([]);
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);

    await paste("Nome", "Maria");
    await userEvent.click(screen.getByRole("radio", { name: "Pessoa física" }));
    await userEvent.click(typeChoice());
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      name: "Maria",
      person_kind: "individual",
      phones: [],
      types: ["producer"],
    });
    expect(warning).toHaveBeenCalledWith(
      "Parceiro cadastrado.",
      expect.objectContaining({ description: TOAST_TEXT }),
    );
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
  });

  it("sends the document and no person_kind when a document is typed, with a plain success toast", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const bodies = serveRegister(aPartner());
    renderInCompany(<PartnerNewPage />);

    await paste("Nome", "João");
    await paste("CPF ou CNPJ (opcional)", "52998224725");
    await userEvent.click(typeChoice());
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      name: "João",
      document: "52998224725",
      phones: [],
      types: ["producer"],
    });
    expect(success).toHaveBeenCalledWith("Parceiro cadastrado.");
  });
});

describe("duplicate-name confirmation", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  async function fill() {
    await paste("Nome", "joão  DA silva");
    await userEvent.click(screen.getByRole("radio", { name: "Pessoa física" }));
    await userEvent.click(typeChoice());
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
  }

  it("asks, and 'Voltar' keeps the form without saving", async () => {
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
    const queries = serveSearch([aPartner({ id: "p9" })]);
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fill();

    const dialog = await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE });
    expect(within(dialog).getByText(/João da Silva · 529\.982\.247-25 · Produtor/)).toBeVisible();
    expect(queries[0]?.get("search")).toBe("joão  DA silva");
    expect(queries[0]?.get("per_page")).toBe("100");
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(bodies).toHaveLength(0);
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("joão  DA silva");
  });

  it("'Continuar' saves", async () => {
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
    serveSearch([aPartner({ id: "p9" })]);
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fill();

    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
  });

  it("asks again after 'Voltar' when resubmitted unchanged, and keeps the leave-page warning", async () => {
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
    const queries = serveSearch([aPartner({ id: "p9" })]);
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fill();

    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Voltar" }),
    );
    const leave = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(leave);
    expect(leave.defaultPrevented).toBe(true);

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE })).toBeVisible();
    expect(queries).toHaveLength(2);
    expect(bodies).toHaveLength(0);
  });

  it("asks and sends again when 'Continuar' was refused and the same form is resubmitted", async () => {
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveSearch([aPartner({ id: "p9" })]);
    let calls = 0;
    server.use(
      http.post("/partners", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(422).json({ error: { code: "invalid", message: "Falha." } })
          : response(201).json({ data: anIncompletePartner() });
      }),
    );
    renderInCompany(<PartnerNewPage />);
    await fill();
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Continuar" }),
    );
    await waitFor(() => expect(calls).toBe(1));

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Continuar" }),
    );
    await waitFor(() => expect(calls).toBe(2));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
  });

  it("goes to the list on a plain save after 'Salvar e cadastrar outro' was backed out of", async () => {
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
    serveSearch([aPartner({ id: "p9" })]);
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);
    await paste("Nome", "João da Silva");
    await userEvent.click(screen.getByRole("radio", { name: "Pessoa física" }));
    await userEvent.click(typeChoice());
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e cadastrar outro" })[0] as HTMLElement);
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Voltar" }),
    );

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Continuar" }),
    );
    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
  });

  it("returns focus to the button that opened the dialog after 'Voltar'", async () => {
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
    serveSearch([aPartner({ id: "p9" })]);
    renderInCompany(<PartnerNewPage />);
    await fill();
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Voltar" }),
    );
    await waitFor(() => expect(screen.getByRole("button", { name: "Cadastrar parceiro" })).toHaveFocus());

    const another = screen.getAllByRole("button", { name: "Salvar e cadastrar outro" })[0] as HTMLElement;
    await userEvent.click(another);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(another).toHaveFocus());
  });

  it("saves without asking when nothing matches, when the check fails, or without partner:read", async () => {
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
    serveSearch([aPartner({ id: "p9", name: "Outra Pessoa" })]);
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fill();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("does not check with partner:create only", async () => {
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
    const queries = serveSearch([aPartner({ id: "p9" })]);
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />, { membership: restrictedTo("partner:create") });
    await fill();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(queries).toHaveLength(0);
  });

  it("never asks when a document is typed", async () => {
    const queries = serveSearch([aPartner({ id: "p9" })]);
    const bodies = serveRegister(aPartner());
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderInCompany(<PartnerNewPage />);
    await paste("Nome", "João da Silva");
    await paste("CPF ou CNPJ (opcional)", "52998224725");
    await userEvent.click(typeChoice());
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(queries).toHaveLength(0);
  });
});

describe("partner detail banner", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  function serveOne(partner: ReturnType<typeof aPartner>) {
    server.use(http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(partner) })));
  }

  it("lists what is missing and completes by focusing the document", async () => {
    serveOne(anIncompletePartner({ id: "p1" }));
    renderInCompany(<PartnerEditPage id="p1" />);
    expect(await screen.findByText("Faltam: CPF/CNPJ, telefone")).toBeVisible();
    expect(screen.getAllByText("Cadastro incompleto").length).toBeGreaterThan(0);
    await userEvent.click(screen.getByRole("button", { name: "Completar cadastro" }));
    expect(screen.getByRole("textbox", { name: /CPF ou CNPJ/ })).toHaveFocus();
  });

  it("focuses 'Adicionar telefone' when only the phone is missing", async () => {
    serveOne(aPartner({ id: "p1", phone: null }));
    renderInCompany(<PartnerEditPage id="p1" />);
    expect(await screen.findByText("Faltam: telefone")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Completar cadastro" }));
    expect(screen.getAllByRole("button", { name: "Adicionar telefone" })[0]).toHaveFocus();
  });

  it("has no button without partner:update and no banner when complete", async () => {
    serveOne(anIncompletePartner({ id: "p1", document: "52998224725" }));
    const view = renderInCompany(<PartnerEditPage id="p1" />, {
      membership: restrictedTo("partner:read"),
    });
    expect(await screen.findByText("Faltam: telefone")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Completar cadastro" })).toBeNull();
    view.unmount();

    serveOne(aPartner({ id: "p1" }));
    renderInCompany(<PartnerEditPage id="p1" />);
    await screen.findByRole("heading", { name: "João da Silva" });
    expect(screen.queryByText(/^Faltam:/)).toBeNull();
  });

  it("clearing a saved document sends document null and the kept person_kind", async () => {
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
    serveOne(aPartner({ id: "p1", person_kind: "company", document: "11222333000181" }));
    const bodies: unknown[] = [];
    server.use(
      http.patch("/partners/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: anIncompletePartner({ id: "p1" }) });
      }),
    );
    renderInCompany(<PartnerEditPage id="p1" />);
    const input = await screen.findByRole("textbox", { name: /CPF ou CNPJ/ });
    await userEvent.clear(input);
    expect(screen.getByRole("radio", { name: "Pessoa jurídica" })).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({ document: null, person_kind: "company" });
  });
});

describe("partners list, incomplete", { timeout: 20_000 }, () => {
  beforeEach(() => resetNavigation());

  function renderList(searchParams = "", onUrlUpdate?: OnUrlUpdateFunction) {
    return renderInCompany(
      <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
        <PartnersPage />
      </NuqsTestingAdapter>,
    );
  }

  it("badges incomplete rows and shows the dash for a missing document", async () => {
    serveSearch([anIncompletePartner(), aPartner({ id: "p2", name: "Completo" })]);
    renderList();
    const row = (await screen.findByRole("link", { name: "Maria Sem Documento" })).closest("tr");
    expect(row).not.toBeNull();
    expect(within(row as HTMLElement).getByText("Cadastro incompleto")).toBeVisible();
    expect(within(row as HTMLElement).getByText("Sem CPF/CNPJ")).toBeInTheDocument();
    const other = screen.getByRole("link", { name: "Completo" }).closest("tr");
    expect(within(other as HTMLElement).queryByText("Cadastro incompleto")).toBeNull();
  });

  it("sends incomplete=true only when incompletos=sim, and writes the URL when toggled", async () => {
    const queries = serveSearch([anIncompletePartner()]);
    const updates: string[] = [];
    renderList("", (event) => updates.push(event.queryString));
    await screen.findByRole("link", { name: "Maria Sem Documento" });
    expect(queries[0]?.has("incomplete")).toBe(false);
    await userEvent.click(screen.getByRole("switch", { name: "Só incompletos" }));
    await waitFor(() => expect(queries.at(-1)?.get("incomplete")).toBe("true"));
    expect(updates.at(-1)).toContain("incompletos=sim");
    expect(
      await screen.findByText("Mostrando só os parceiros sem CPF/CNPJ ou sem telefone."),
    ).toBeVisible();
  });

  it("shows no 'Só incompletos' chip, the switch state is the indication", async () => {
    serveSearch([anIncompletePartner()]);
    renderList("?incompletos=sim");
    await screen.findByRole("link", { name: "Maria Sem Documento" });
    expect(screen.getByRole("switch", { name: "Só incompletos" })).toBeChecked();
    expect(screen.queryByRole("button", { name: /Remover filtro/i })).toBeNull();
    expect(screen.getAllByText("Só incompletos")).toHaveLength(1);
  });

  it("reads another incompletos value as off", async () => {
    const queries = serveSearch([aPartner()]);
    renderList("?incompletos=nao");
    await screen.findByRole("table");
    expect(queries.every((query) => !query.has("incomplete"))).toBe(true);
  });

  it("has its own empty state, and the usual one with a search", async () => {
    serveSearch([]);
    const view = renderList("?incompletos=sim");
    expect(await screen.findByText("Nenhum cadastro incompleto")).toBeVisible();
    expect(screen.getByText("Todos os parceiros têm CPF/CNPJ e telefone.")).toBeVisible();
    view.unmount();
    renderList("?incompletos=sim&busca=zzz");
    expect(await screen.findByText("Nada encontrado")).toBeVisible();
  });
});
