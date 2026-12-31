import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider, type ActiveCompany } from "@/lib/account/active-company-context";
import { setActiveCompanyId } from "@/lib/active-company";
import type { components } from "@/lib/api/schema";
import { aCompany, aPartner, anInvoice, errorBody, pageOf } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderInCompany, renderWithProviders, restrictedTo } from "@/test/render";

import type { PartnerDraft } from "../api/note-partner";
import { PartnerNewPage } from "./partner-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

type DraftAnswer = components["schemas"]["PartnerDraftData"];

const NOTE = "01960000-0000-7000-8000-0000000000e1";
const NOTE_PAGE = `/fiscal/notas/${NOTE}`;
const BATCH = "01960000-0000-7000-8000-00000000b001";
const FILE = "01960000-0000-7000-8000-00000000f001";
const BATCH_PAGE = `/fiscal/importar/${BATCH}`;
const NEW_PARTNER = aPartner({ id: "01960000-0000-7000-8000-0000000000b7", name: "Agro Insumos Ltda" });

const LINE = "Dados da nota.";
const ADJUSTED = "Dados da nota. O nome foi ajustado para maiúsculas e minúsculas: confira.";
const UNAVAILABLE = "Não foi possível trazer os dados da nota. Preencha o cadastro.";
const IN_USE = "Já existe um parceiro com este CPF ou CNPJ nesta companhia.";

const draft: PartnerDraft = {
  name: "Agro Insumos Ltda",
  document: "11222333000181",
  types: ["supplier"],
  state_registration: "123456789",
  phone: "1433334444",
  address: {
    street: "Rua das Flores",
    number: "100",
    complement: null,
    district: "Centro",
    city: "Marília",
    city_code: "3529005",
    state: "SP",
    zip: "17500000",
  },
};

const field = (name: string | RegExp) => screen.getByRole("textbox", { name });
const documentField = () => field("CPF ou CNPJ (opcional)");
const registerButton = () => screen.getByRole("button", { name: "Cadastrar parceiro" });

function serveNote(answer: () => DraftAnswer = () => ({ partner: null, partner_draft: draft }), issuer = "AGRO INSUMOS LTDA") {
  const companies: (string | null)[] = [];
  server.use(
    http.get("/invoices/{id}/partner-draft", ({ request, response }) => {
      companies.push(request.headers.get("X-Company-Id"));
      return response(200).json({ data: answer() });
    }),
    http.get("/invoices/{id}", ({ response }) =>
      response(200).json({ data: anInvoice({ id: NOTE, direction: "received", issuer_name: issuer }) }),
    ),
  );
  return companies;
}

function serveRegister() {
  const bodies: unknown[] = [];
  server.use(
    http.post("/partners", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: NEW_PARTNER });
    }),
  );
  return bodies;
}

function serveTaken() {
  let sent = 0;
  server.use(
    http.post("/partners", ({ response }) => {
      sent += 1;
      return response(409).json(errorBody("partner_document_in_use", IN_USE));
    }),
  );
  return () => sent;
}

function openFrom(search: string, membership?: ActiveCompany["membership"]) {
  setLocation("/parceiros/novo", search);
  return renderInCompany(<PartnerNewPage />, membership ? { membership } : {});
}

const openFromNote = (membership?: ActiveCompany["membership"]) =>
  openFrom(`nota=${NOTE}&retorno=${NOTE_PAGE}`, membership);

async function retype(name: string | RegExp, text: string) {
  await userEvent.clear(field(name));
  await userEvent.click(field(name));
  await userEvent.paste(text);
}

beforeEach(() => resetNavigation());

describe("PartnerNewPage opened from a note", () => {
  it("opens filled, says what came from the note and saves nothing by itself", async () => {
    serveNote();
    const bodies = serveRegister();
    openFromNote();

    expect(await screen.findByText(ADJUSTED)).toBeInTheDocument();
    expect(field("Nome")).toHaveValue("Agro Insumos Ltda");
    expect(field("Nome")).toHaveAccessibleDescription("Da nota.");
    expect(documentField()).toHaveValue("11.222.333/0001-81");
    expect(documentField()).toHaveAccessibleDescription(/Da nota\.$/);
    expect(field("Telefone")).toHaveValue("(14) 3333-4444");
    expect(screen.getByRole("group", { name: "Telefones (opcional)" })).toHaveAccessibleDescription("Da nota.");
    expect(screen.getByRole("checkbox", { name: "Fornecedor" })).toBeChecked();
    expect(screen.getByRole("group", { name: "Tipo de parceiro" })).toHaveAccessibleDescription(
      "Escolha pelo menos um. Sugestão pela nota: Fornecedor.",
    );
    expect(field(/Inscrição estadual/)).toHaveValue("123456789");
    expect(field(/Inscrição estadual/)).toHaveAccessibleDescription(/Da nota\.$/);
    const address = screen.getByRole("button", { name: "Endereço (opcional)" });
    expect(address).toHaveAttribute("aria-expanded", "true");
    expect(address).toHaveAccessibleDescription("Da nota.");
    expect(field("CEP")).toHaveValue("17500-000");
    expect(field("Rua")).toHaveValue("Rua das Flores");
    expect(screen.getByRole("combobox", { name: "Município" })).toHaveTextContent("Marília");
    expect(screen.queryByRole("button", { name: "Salvar e cadastrar outro" })).not.toBeInTheDocument();
    expect(bodies).toHaveLength(0);
  });

  it("saves what was changed, keeps the note's text beside it and returns with the partner", async () => {
    serveNote();
    const bodies = serveRegister();
    openFromNote();
    await screen.findByText(ADJUSTED);

    await retype("Nome", "Agro Insumos Marília");
    await userEvent.click(screen.getByRole("button", { name: "Limpar endereço" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Transportadora" }));

    expect(field("Nome")).toHaveAccessibleDescription("Na nota: Agro Insumos Ltda");
    expect(screen.getByRole("button", { name: "Endereço (opcional)" })).toHaveAccessibleDescription(
      "Na nota: Rua das Flores, 100, Centro, Marília/SP, CEP 17500-000",
    );
    await userEvent.click(registerButton());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`${NOTE_PAGE}?parceiro=${NEW_PARTNER.id}`));
    expect(router.push).toHaveBeenCalledTimes(1);
    expect(bodies).toEqual([
      {
        name: "Agro Insumos Marília",
        document: "11222333000181",
        phones: [{ phone: "+551433334444", label: null, is_main: true }],
        types: ["supplier", "carrier"],
        state_registration: "123456789",
      },
    ]);
  });

  it("sends the phone of the note as the main one, or another typed over it", async () => {
    serveNote(() => ({ partner: null, partner_draft: { ...draft, phone: "14999992222" } }));
    const bodies = serveRegister();
    openFromNote();
    await screen.findByText(ADJUSTED);
    expect(field("Telefone")).toHaveValue("(14) 99999-2222");

    await retype("Telefone", "1433335555");
    expect(screen.getByRole("group", { name: "Telefones (opcional)" })).toHaveAccessibleDescription(
      "Na nota: (14) 99999-2222",
    );
    await userEvent.click(registerButton());

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ phones: [{ phone: "+551433335555", label: null, is_main: true }] });
  });

  it("leaves empty what the form refuses, with the note's text, and still saves", async () => {
    serveNote(() => ({
      partner: null,
      partner_draft: {
        ...draft,
        document: "11222333000100",
        phone: "3333",
        state_registration: "PR1234",
        address: draft.address && { ...draft.address, number: null },
      },
    }));
    const bodies = serveRegister();
    openFromNote();
    await screen.findByText(ADJUSTED);

    expect(documentField()).toHaveValue("");
    expect(documentField()).toHaveAccessibleDescription(/Na nota: 11222333000100$/);
    expect(screen.queryByRole("textbox", { name: "Telefone" })).not.toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Telefones (opcional)" })).toHaveAccessibleDescription("Na nota: 3333");
    expect(field(/Inscrição estadual/)).toHaveValue("");
    expect(field(/Inscrição estadual/)).toHaveAccessibleDescription(/Na nota: PR1234$/);
    const address = screen.getByRole("button", { name: "Endereço (opcional)" });
    expect(address).toHaveAttribute("aria-expanded", "false");
    expect(address).toHaveAccessibleDescription("Na nota: Rua das Flores, Centro, Marília/SP, CEP 17500-000");

    await userEvent.click(screen.getByRole("radio", { name: "Pessoa jurídica" }));
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([]))));
    await userEvent.click(registerButton());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`${NOTE_PAGE}?parceiro=${NEW_PARTNER.id}`));
    expect(bodies).toEqual([
      { name: "Agro Insumos Ltda", person_kind: "company", phones: [], types: ["supplier"] },
    ]);
  });

  it("doesn't speak of the name when the note already had it written that way", async () => {
    serveNote(undefined, "Agro Insumos Ltda");
    openFromNote();

    expect(await screen.findByText(LINE)).toBeInTheDocument();
  });

  it("reads the file of an import, on whatever page it is, before the note", async () => {
    const pages: (string | null)[] = [];
    server.use(
      http.get("/invoice-imports/{id}", ({ request, response }) => {
        const page = new URL(request.url).searchParams.get("page");
        pages.push(page);
        const file =
          page === "2"
            ? { id: FILE, partner: null, partner_draft: { ...draft, name: null, address: null, phone: null, state_registration: null }, note: null }
            : { id: "another", partner: null, partner_draft: draft, note: null };
        return response.untyped(
          HttpResponse.json({ data: { files: [file] }, meta: { page: Number(page), per_page: 1, total: 2 } }),
        );
      }),
    );
    openFrom(`lote=${BATCH}&arquivo=${FILE}&nota=${NOTE}&retorno=${encodeURIComponent(BATCH_PAGE)}`);

    expect(await screen.findByText(LINE)).toBeInTheDocument();
    expect(pages).toEqual(["1", "2"]);
    expect(field("Nome")).toHaveValue("");
    expect(field("Nome")).not.toHaveAccessibleDescription();
    expect(documentField()).toHaveValue("11.222.333/0001-81");

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(BATCH_PAGE);
  });
});

describe("PartnerNewPage opened from a note whose partner exists", () => {
  it("offers only the way back with him when he is already registered", async () => {
    serveNote(() => ({ partner: { id: "p1", name: "João da Silva", removed: false }, partner_draft: null }));
    openFromNote();

    expect(await screen.findByText("Já existe o parceiro João da Silva com este documento.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", `${NOTE_PAGE}?parceiro=p1`);
    expect(screen.queryByRole("textbox", { name: "Nome" })).not.toBeInTheDocument();
  });

  it("opens empty when he was removed", async () => {
    serveNote(() => ({ partner: { id: "p1", name: "João da Silva", removed: true }, partner_draft: null }));
    openFromNote();

    expect(await screen.findByText("O parceiro João da Silva com este documento foi removido.")).toBeInTheDocument();
    expect(field("Nome")).toHaveValue("");
  });

  it("names him under the document when someone registered him meanwhile, and goes back without a second one", async () => {
    let registered = false;
    serveNote(() =>
      registered
        ? { partner: { id: "p1", name: "João da Silva", removed: false }, partner_draft: null }
        : { partner: null, partner_draft: draft },
    );
    const sent = serveTaken();
    openFromNote();
    await screen.findByText(ADJUSTED);

    registered = true;
    await userEvent.click(registerButton());

    expect(await screen.findByRole("link", { name: "Voltar com este parceiro" })).toHaveAttribute(
      "href",
      `${NOTE_PAGE}?parceiro=p1`,
    );
    expect(documentField()).toHaveAccessibleDescription(
      `${IN_USE} É João da Silva. Voltar com este parceiro Da nota.`,
    );
    expect(sent()).toBe(1);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("only says that the document is taken when it isn't the note's", async () => {
    const asked = serveNote();
    serveTaken();
    openFromNote();
    await screen.findByText(ADJUSTED);

    await retype("CPF ou CNPJ (opcional)", "52998224725");
    await userEvent.click(registerButton());

    await waitFor(() => expect(documentField()).toHaveAccessibleDescription(`${IN_USE} Na nota: 11.222.333/0001-81`));
    expect(screen.queryByRole("link", { name: "Voltar com este parceiro" })).not.toBeInTheDocument();
    expect(asked).toHaveLength(1);
  });
});

describe("PartnerNewPage opened from a note, leaving", () => {
  it("cancels at once when nothing was changed, without choosing a partner", async () => {
    serveNote();
    openFrom(`nota=${NOTE}&retorno=${encodeURIComponent(`${NOTE_PAGE}?parceiro=p9`)}`);
    await screen.findByText(ADJUSTED);

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(router.push).toHaveBeenCalledWith(NOTE_PAGE);
  });

  it("asks before dropping what was changed", async () => {
    serveNote();
    openFromNote();
    await screen.findByText(ADJUSTED);
    await retype("Nome", "Outro nome");

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = screen.getByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(NOTE_PAGE));
  });

  it.each(["https://exemplo.invalid", "//exemplo.invalid", "/.//exemplo.invalid", "/\\exemplo.invalid", ""])(
    "never goes to %j",
    async (address) => {
      serveNote();
      openFrom(`nota=${NOTE}&retorno=${encodeURIComponent(address)}`);
      await screen.findByText(ADJUSTED);

      await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

      expect(router.push).toHaveBeenCalledWith("/parceiros");
    },
  );

  it("doesn't return to the note when the company changed while it was saving", async () => {
    serveNote();
    server.use(
      http.post("/partners", ({ response }) => {
        setActiveCompanyId("another-company");
        return response(201).json({ data: NEW_PARTNER });
      }),
    );
    openFromNote();
    await screen.findByText(ADJUSTED);
    await userEvent.click(registerButton());

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/parceiros"));
    expect(router.push).toHaveBeenCalledTimes(1);
  });
});

describe("PartnerNewPage opened from a note, what is kept", () => {
  it("reads the note again after a reload, because nothing of it was kept", async () => {
    const asked = serveNote();
    const first = openFromNote();
    await screen.findByText(ADJUSTED);
    first.unmount();

    const kept = () =>
      JSON.stringify([
        first.queryClient.getQueryCache().getAll().map((query) => query.state.data),
        { ...window.sessionStorage },
        { ...window.localStorage },
      ]);
    await waitFor(() => expect(kept()).not.toContain("11222333000181"));

    openFromNote();
    expect(await screen.findByText(ADJUSTED)).toBeInTheDocument();
    expect(field("Nome")).toHaveValue("Agro Insumos Ltda");
    expect(asked).toHaveLength(2);
  });

  it.each([403, 404, 422])("opens empty and still returns when the note can't be read (%i)", async (status) => {
    serveNote();
    server.use(
      http.get("/invoices/{id}/partner-draft", ({ response }) =>
        response.untyped(HttpResponse.json(errorBody("refused", "Recusado."), { status })),
      ),
    );
    openFromNote();

    expect(await screen.findByText(UNAVAILABLE)).toBeInTheDocument();
    expect(field("Nome")).toHaveValue("");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(NOTE_PAGE);
  });

  it("drops the note of one company when the other opens", async () => {
    const first = aCompany();
    const other = aCompany({ id: "01960000-0000-7000-8000-0000000000c2", name: "Fazenda Boa Vista", kind: "farm" });
    const asked: (string | null)[] = [];
    serveNote();
    server.use(
      http.get("/invoices/{id}/partner-draft", ({ request, response }) => {
        const company = request.headers.get("X-Company-Id");
        asked.push(company);
        return company === first.id
          ? response(200).json({ data: { partner: null, partner_draft: draft } })
          : response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    setLocation("/parceiros/novo", `nota=${NOTE}&retorno=${NOTE_PAGE}`);
    const pageIn = (company: ActiveCompany["company"]) => (
      <ActiveCompanyProvider value={{ company, membership: company.membership! }}>
        <PartnerNewPage />
      </ActiveCompanyProvider>
    );
    const { rerender } = renderWithProviders(pageIn(first));
    await screen.findByText(ADJUSTED);

    rerender(pageIn(other));

    expect(await screen.findByText(UNAVAILABLE)).toBeInTheDocument();
    expect(field("Nome")).toHaveValue("");
    expect(documentField()).toHaveValue("");
    expect(asked).toEqual([first.id, other.id]);
  });

  it("asks nothing of the note without the permission to register", () => {
    const { queryClient } = openFromNote(restrictedTo("partner:read", "invoice:read"));

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(queryClient.isFetching()).toBe(0);
  });

  it("keeps, on a phone, only the way back and the register button", async () => {
    setViewportWidth(360);
    serveNote();
    openFromNote();
    await screen.findByText(ADJUSTED);

    expect(screen.getByRole("button", { name: "Cancelar" })).toBeInTheDocument();
    expect(registerButton()).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar e cadastrar outro" })).not.toBeInTheDocument();
  });
});
