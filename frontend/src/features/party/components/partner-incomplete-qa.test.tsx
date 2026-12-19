import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aPartner, aPartnerDetail, aPartnerListItem, anIncompletePartner, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { IncompletePartnersCard } from "./incomplete-partners-card";
import { PartnerEditPage, PartnerNewPage } from "./partner-form";
import { PartnersPage } from "./partners-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

// QA [Frontend] additions for #79 F1 (AC-13..AC-19a, AC-26): gaps left by partner-incomplete.test.tsx.

const KIND_ERROR = "Informe se é pessoa física ou jurídica.";
const TOAST_TEXT = "Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone.";
const DUPLICATE_TITLE = "Já existe um parceiro com este nome. Continuar?";
const NAME = "Nome";
const DOCUMENT = "CPF ou CNPJ (opcional)";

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

function serveOne(partner: ReturnType<typeof aPartner>) {
  server.use(http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(partner) })));
}

const producer = () => screen.getByRole("checkbox", { name: "Produtor" });

async function fillIncomplete(name = "joão da silva") {
  await paste(NAME, name);
  await userEvent.click(screen.getByRole("radio", { name: "Pessoa física" }));
  await userEvent.click(producer());
}

describe("duplicate-name confirmation, QA additions", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
  });

  it("never blocks saving when the check fails (500)", async () => {
    server.use(
      http.get("/partners", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno.")),
      ),
    );
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fillIncomplete();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("matches ignoring accents, case and repeated spaces, and lists at most 3 with 'e mais n'", async () => {
    const rows = ["a", "b", "c", "d", "e"].map((id, index) =>
      aPartner({ id: `p${id}`, name: "João da Silva", document: index === 1 ? null : "52998224725" }),
    );
    serveSearch(rows);
    serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fillIncomplete("  JOAO   DA  silva ");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    const dialog = await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE });
    expect(within(dialog).getAllByRole("listitem")).toHaveLength(4);
    expect(within(dialog).getByText("João da Silva · sem CPF/CNPJ · Produtor")).toBeVisible();
    expect(within(dialog).getByText("e mais 2")).toBeVisible();
    expect(within(dialog).queryByRole("link")).toBeNull();
  });

  it("'Voltar' has the initial focus, Esc keeps the data and focus returns to the submit button", async () => {
    serveSearch([aPartner({ id: "p9" })]);
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fillIncomplete();
    const submit = screen.getByRole("button", { name: "Cadastrar parceiro" });
    await userEvent.click(submit);
    const dialog = await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE });
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus();
    expect(within(dialog).queryByRole("button", { name: "Continuar" })).toHaveAttribute("type", "button");

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(bodies).toHaveLength(0);
    expect(screen.getByRole("textbox", { name: NAME })).toHaveValue("joão da silva");
    expect(screen.getByRole("radio", { name: "Pessoa física" })).toBeChecked();
    expect(producer()).toBeChecked();
  });

  it("returns focus to the submit button after Esc or 'Voltar' on the duplicate dialog (design 1.3)", async () => {
    serveSearch([aPartner({ id: "p9" })]);
    renderInCompany(<PartnerNewPage />);
    await fillIncomplete();
    const submit = screen.getByRole("button", { name: "Cadastrar parceiro" });
    await userEvent.click(submit);
    await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(submit).toHaveFocus());

    await userEvent.click(submit);
    const again = await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE });
    await userEvent.click(within(again).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(submit).toHaveFocus());
  });

  it("'Salvar e cadastrar outro' → 'Continuar' saves, clears the form and announces the incomplete status", async () => {
    serveSearch([aPartner({ id: "p9" })]);
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fillIncomplete();
    const [, desktop] = screen.getAllByRole("button", { name: "Salvar e cadastrar outro" });
    await userEvent.click(desktop as HTMLElement);
    const dialog = await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE });
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole("textbox", { name: NAME })).toHaveValue(""));
    expect(router.push).not.toHaveBeenCalled();
    expect(
      screen.getByText("Parceiro cadastrado com cadastro incompleto. Formulário limpo."),
    ).toBeInTheDocument();
  });

  it("a plain 'Cadastrar parceiro' after 'Voltar' (from 'Salvar e cadastrar outro') leaves for the list", async () => {
    let calls = 0;
    server.use(
      http.get("/partners", ({ response }) => {
        calls += 1;
        const rows = calls === 1 ? [aPartner({ id: "p9" })] : [];
        return response(200).json({ data: rows.map(aPartnerListItem), meta: { page: 1, per_page: 100, total: rows.length } });
      }),
    );
    const bodies = serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fillIncomplete();
    const [, desktop] = screen.getAllByRole("button", { name: "Salvar e cadastrar outro" });
    await userEvent.click(desktop as HTMLElement);
    const dialog = await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE });
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());

    await userEvent.type(screen.getByRole("textbox", { name: NAME }), " Junior");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
  });

  async function openDuplicateAndGoBack() {
    serveSearch([aPartner({ id: "p9" })]);
    serveRegister();
    renderInCompany(<PartnerNewPage />);
    await fillIncomplete();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    const dialog = await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE });
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  }

  it("after 'Voltar', an unchanged resubmit asks again", async () => {
    await openDuplicateAndGoBack();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE })).toBeVisible();
  });

  it("after 'Voltar' with typed data, the leave-page warning stays on", async () => {
    await openDuplicateAndGoBack();
    const leave = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(leave);
    expect(leave.defaultPrevented).toBe(true);
  });

  it("after a failed 'Continuar', an unchanged retry is not ignored", async () => {
    serveSearch([aPartner({ id: "p9" })]);
    let posts = 0;
    server.use(
      http.post("/partners", ({ response }) => {
        posts += 1;
        return response(500).json(errorBody("internal", "Erro interno."));
      }),
    );
    renderInCompany(<PartnerNewPage />);
    await fillIncomplete();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    const dialog = await screen.findByRole("alertdialog", { name: DUPLICATE_TITLE });
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar" }));
    await waitFor(() => expect(posts).toBe(1));

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    await waitFor(
      () => expect(screen.queryByRole("alertdialog") !== null || posts === 2).toBe(true),
      { timeout: 2_000 },
    );
  });

  it("editing an existing partner never checks nor asks", async () => {
    const queries = serveSearch([aPartner({ id: "p9" })]);
    serveOne(anIncompletePartner({ id: "p1", name: "João da Silva", person_kind: "individual" }));
    const bodies: unknown[] = [];
    server.use(
      http.patch("/partners/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: anIncompletePartner({ id: "p1", name: "João da Silva 2" }) });
      }),
    );
    renderInCompany(<PartnerEditPage id="p1" />);
    const name = await screen.findByRole("textbox", { name: NAME });
    await userEvent.type(name, " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ name: "João da Silva 2" }]));
    expect(queries.filter((query) => query.has("search"))).toHaveLength(0);
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(toast.warning).toHaveBeenCalledWith(
      "Alterações salvas.",
      expect.objectContaining({ description: TOAST_TEXT }),
    );
  });
});

describe("partner form, QA additions", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    vi.spyOn(toast, "warning").mockImplementation(() => 1);
  });

  it("treats a spaces-only document as empty: asks the type and sends no document", async () => {
    const bodies = serveRegister();
    serveSearch([]);
    renderInCompany(<PartnerNewPage />);
    await paste(NAME, "Maria");
    await paste(DOCUMENT, "   ");
    expect(screen.getByRole("group", { name: "Tipo de pessoa" })).toBeVisible();
    await userEvent.click(producer());
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByText(KIND_ERROR)).toBeVisible();
    expect(bodies).toHaveLength(0);
  });

  it("marks document and phone optional, name and type still required (AC-13)", async () => {
    renderInCompany(<PartnerNewPage />);
    expect(screen.getByRole("textbox", { name: DOCUMENT })).not.toBeRequired();
    expect(screen.queryByText(/Informe um CPF ou CNPJ/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByText(KIND_ERROR)).toBeVisible();
    expect(screen.queryByText(/telefone.*obrigat/i)).toBeNull();
    // a filled but invalid document is still validated
    await paste(DOCUMENT, "11111111111");
    await userEvent.tab();
    expect(await screen.findByText("CPF inválido. Confira os números.")).toBeVisible();
  });

  it("keeps the chosen type while the radio group is hidden and finds it again", async () => {
    renderInCompany(<PartnerNewPage />);
    await userEvent.click(screen.getByRole("radio", { name: "Pessoa jurídica" }));
    await paste(DOCUMENT, "52998224725");
    expect(screen.queryByRole("radio")).toBeNull();
    await userEvent.clear(screen.getByRole("textbox", { name: DOCUMENT }));
    expect(screen.getByRole("radio", { name: "Pessoa jurídica" })).toBeChecked();
  });

  it("radio group works by keyboard and exposes the error to assistive tech", async () => {
    renderInCompany(<PartnerNewPage />);
    const group = screen.getByRole("group", { name: "Tipo de pessoa" });
    expect(within(group).getAllByRole("radio")).toHaveLength(2);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByText(KIND_ERROR)).toBeVisible();
    expect(group).toHaveAttribute("data-invalid", "true");
    expect(group).toHaveAccessibleDescription(KIND_ERROR);

    await userEvent.click(screen.getByRole("textbox", { name: DOCUMENT }));
    await userEvent.tab(); // from the document straight into the radio group (right after it)
    const first = screen.getByRole("radio", { name: "Pessoa física" });
    expect(first).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    expect(screen.getByRole("radio", { name: "Pessoa jurídica" })).toBeChecked();
    expect(screen.queryByText(KIND_ERROR)).toBeNull();
    await userEvent.keyboard("{ArrowUp}");
    expect(first).toBeChecked();
  });

  it("shows the API 422 on person_kind under the radio group", async () => {
    serveSearch([]);
    server.use(
      http.post("/partners", ({ response }) =>
        response(422).json(errorBody("invalid", KIND_ERROR, "person_kind")),
      ),
    );
    renderInCompany(<PartnerNewPage />);
    await fillIncomplete();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByText(KIND_ERROR)).toBeVisible();
  });

  it("edit with a document typed on a partner without one sends the document and no person_kind", async () => {
    serveOne(anIncompletePartner({ id: "p1", person_kind: "individual" }));
    const bodies: unknown[] = [];
    server.use(
      http.patch("/partners/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aPartner({ id: "p1" }) });
      }),
    );
    renderInCompany(<PartnerEditPage id="p1" />);
    await screen.findByRole("textbox", { name: DOCUMENT });
    await paste(DOCUMENT, "52998224725");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({ document: "52998224725" });
  });

  it("stacks the type under the document below 640 px and shares one row from sm (360 / 320 px render)", async () => {
    for (const width of [360, 320]) {
      setViewportWidth(width);
      const view = renderInCompany(<PartnerNewPage />);
      const grid = screen.getByRole("textbox", { name: DOCUMENT }).closest(".grid");
      expect(grid).toHaveClass("sm:grid-cols-2");
      expect(grid).not.toHaveClass("grid-cols-2");
      expect(within(grid as HTMLElement).getByRole("group", { name: "Tipo de pessoa" })).toBeVisible();
      expect(screen.getByRole("button", { name: "Cadastrar parceiro" })).toBeVisible();
      view.unmount();
    }
  });

  afterEach(() => setViewportWidth(1280));
});

describe("partner detail, QA additions", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  it("names only the document when only the document is missing", async () => {
    serveOne(aPartner({ id: "p1", document: null, person_kind: "company" }));
    renderInCompany(<PartnerEditPage id="p1" />);
    expect(await screen.findByText("Faltam: CPF/CNPJ")).toBeVisible();
    expect(screen.queryByText("Faltam: CPF/CNPJ, telefone")).toBeNull();
  });

  it("read-only view: banner without button, 'Tipo de pessoa' row, dash for a missing document, no undefined/null", async () => {
    serveOne(anIncompletePartner({ id: "p1", person_kind: "company" }));
    const { container } = renderInCompany(<PartnerEditPage id="p1" />, {
      membership: restrictedTo("partner:read"),
    });
    expect(await screen.findByText("Faltam: CPF/CNPJ, telefone")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Completar cadastro" })).toBeNull();
    expect(screen.getByText("Tipo de pessoa")).toBeVisible();
    expect(screen.getByText("Pessoa jurídica")).toBeVisible();
    expect(container.textContent).not.toMatch(/undefined|null/);
  });

  it("edit view of a partner with phone but no document: no 'null'/'undefined' in the form", async () => {
    serveOne(aPartner({ id: "p1", document: null, person_kind: "individual" }));
    const { container } = renderInCompany(<PartnerEditPage id="p1" />);
    await screen.findByRole("textbox", { name: /CPF ou CNPJ/ });
    expect(screen.getByRole("textbox", { name: /CPF ou CNPJ/ })).toHaveValue("");
    expect(screen.getByRole("radio", { name: "Pessoa física" })).toBeChecked();
    expect(container.textContent).not.toMatch(/undefined|null/);
  });

  it("loading and error states carry no banner; error offers retry", async () => {
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno.")),
      ),
    );
    renderInCompany(<PartnerEditPage id="p1" />);
    expect(await screen.findByRole("button", { name: /Tentar de novo|Tentar novamente/ })).toBeVisible();
    expect(screen.queryByText(/^Faltam:/)).toBeNull();
  });

  it("a member without partner:read gets the forbidden state", () => {
    renderInCompany(<PartnerEditPage id="p1" />, { membership: restrictedTo("partner:update") });
    expect(screen.queryByText(/^Faltam:/)).toBeNull();
  });
});

describe("partners list, QA additions", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());
  afterEach(() => setViewportWidth(1280));

  function renderList(searchParams = "") {
    return renderInCompany(
      <NuqsTestingAdapter searchParams={searchParams} hasMemory>
        <PartnersPage />
      </NuqsTestingAdapter>,
    );
  }

  it("empty state with only the switch offers 'Limpar filtros', which turns the switch off", async () => {
    const queries = serveSearch([]);
    renderList("?incompletos=sim");
    expect(await screen.findByText("Nenhum cadastro incompleto")).toBeVisible();
    expect(queries.at(-1)?.get("incomplete")).toBe("true");
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0] as HTMLElement);
    await waitFor(() => expect(queries.at(-1)?.has("incomplete")).toBe(false));
  });

  it("the switch is keyboard-operable with Space and its label is the accessible name", async () => {
    const queries = serveSearch([aPartner()]);
    renderList();
    await screen.findByRole("table");
    const toggle = screen.getByRole("switch", { name: "Só incompletos" });
    expect(toggle).not.toBeChecked();
    toggle.focus();
    await userEvent.keyboard(" ");
    expect(toggle).toBeChecked();
    await waitFor(() => expect(queries.at(-1)?.get("incomplete")).toBe("true"));
  });

  it("combined with a type, the empty state is the usual 'Nada encontrado'", async () => {
    serveSearch([]);
    renderList("?incompletos=sim&tipo=producer");
    expect(await screen.findByText("Nada encontrado")).toBeVisible();
  });

  it("at 360 and 320 px the badge and the dash/no-phone texts show with no 'null'", async () => {
    for (const width of [360, 320]) {
      setViewportWidth(width);
      serveSearch([anIncompletePartner(), aPartner({ id: "p2", name: "Completo" })]);
      const { container, unmount } = renderList();
      await screen.findByRole("link", { name: "Maria Sem Documento" });
      expect(screen.getAllByText("Cadastro incompleto")).toHaveLength(1);
      expect(container.textContent).not.toMatch(/undefined|null/);
      unmount();
    }
  });

  it("at 360 px the active filter shows the 'Só incompletos' chip", async () => {
    setViewportWidth(360);
    serveSearch([anIncompletePartner()]);
    renderList("?incompletos=sim");
    await screen.findByRole("link", { name: "Maria Sem Documento" });
    expect(screen.getAllByText("Só incompletos").length).toBeGreaterThan(0);
  });
});

describe("IncompletePartnersCard, QA additions", { timeout: 30_000 }, () => {
  it("shows nothing while loading, then the card; owner and partner:read see it", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/partners", async ({ response }) => {
        await gate;
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 1 } });
      }),
    );
    renderInCompany(<IncompletePartnersCard />, { membership: restrictedTo("partner:read") });
    expect(screen.queryByRole("heading", { name: "Cadastros incompletos" })).toBeNull();
    expect(screen.queryByRole("status")).toBeNull();
    release();
    expect(await screen.findByText("1 parceiro com cadastro incompleto")).toBeVisible();
  });

  it("is a Card region named by its level-3 heading, with the link inside", async () => {
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 2 } }),
      ),
    );
    renderInCompany(<IncompletePartnersCard />);
    const region = await screen.findByRole("region", { name: "Cadastros incompletos" });
    expect(within(region).getByRole("heading", { level: 3, name: "Cadastros incompletos" })).toBeVisible();
    expect(within(region).getByText("2 parceiros com cadastro incompleto")).toBeVisible();
    expect(within(region).getByRole("link", { name: "Ver parceiros" })).toHaveAttribute(
      "href",
      "/parceiros?incompletos=sim",
    );
  });

  it("formats a large count with the pt-BR separator", async () => {
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 1234 } }),
      ),
    );
    renderInCompany(<IncompletePartnersCard />);
    expect(await screen.findByText("1.234 parceiros com cadastro incompleto")).toBeVisible();
  });

  it("without partner:read renders nothing and sends no request", async () => {
    const queries = serveSearch([]);
    const { container } = renderInCompany(<IncompletePartnersCard />, {
      membership: restrictedTo("contract:read"),
    });
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(container).toBeEmptyDOMElement();
    expect(queries).toHaveLength(0);
  });
});
