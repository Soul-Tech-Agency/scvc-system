import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { useState, type ReactElement, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider, useActiveCompany } from "@/lib/account/active-company-context";
import { clearActiveCompanyId, setActiveCompanyId, useActiveCompanyId } from "@/lib/active-company";
import { URL_OF } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { AttachDocumentDialog } from "../documents/components/attach-document-dialog";
import { CARD_OFFER, PAYMENT_ID, aCardPayment, failure } from "../shared-accounts/test/serve";
import { ACCOUNT_TOTALS, aSettlement, aTitle, anAccount } from "../test/factories";
import { renderPage, titleRow } from "../test/helpers";
import { SettlementDialog } from "./settlement-dialog";
import { TitlePage } from "./title-page";
import { TitlesPage } from "./titles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const FIRST = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10";
const OTHER = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a11";
const META = { page: 1, per_page: 100, total: 1 };

let asked: string[] = [];
let client: QueryClient;

const companyOf = (request: Request) => (request.headers.get("X-Company-Id") === FIRST ? "first" : "other");
const switchCompany = () => act(() => setActiveCompanyId(OTHER));
const loadAgain = () => act(() => client.invalidateQueries());

beforeEach(() => {
  asked = [];
  setActiveCompanyId(FIRST);
  server.use(
    http.get("/accounts", ({ request, response }) => {
      const company = companyOf(request);
      asked.push(`accounts ${company}`);
      const name = company === "first" ? "Caixa da primeira" : "Caixa da outra";
      return response(200).json({ data: [anAccount({ name })], meta: { ...META, totals: ACCOUNT_TOTALS } });
    }),
    http.get("/offered-accounts", ({ request, response }) => {
      asked.push(`offered ${companyOf(request)}`);
      return response(200).json({ data: [CARD_OFFER] });
    }),
    http.get("/titles", ({ request, response }) => {
      asked.push(`titles ${companyOf(request)}`);
      return response(200).json({
        data: [aTitle({ id: "t2", description: "Frete de outubro" })],
        meta: { ...META, totals: { open_amount: 0, overdue_amount: 0 } },
      });
    }),
    http.get("/titles/{id}", ({ request, response }) => {
      asked.push(`title ${companyOf(request)}`);
      return response(200).json({ data: aTitle({ id: "t2", description: "Frete de outubro", settlements: [aSettlement()] }) });
    }),
  );
});

afterEach(() => clearActiveCompanyId());

function Settle({ seed }: { seed?: (client: QueryClient) => void }) {
  const queryClient = useQueryClient();
  const [open, setOpen] = useState(false);
  return (
    <>
      <button
        type="button"
        onClick={() => {
          client = queryClient;
          seed?.(queryClient);
          setOpen(true);
        }}
      >
        Abrir
      </button>
      <SettlementDialog open={open} onOpenChange={setOpen} title={aTitle()} />
    </>
  );
}

async function openSettlement(seed?: (client: QueryClient) => void) {
  renderPage(<Settle seed={seed} />);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  return screen.findByRole("dialog", { name: /Dar baixa em/ });
}

const accountOf = (dialog: HTMLElement) => within(dialog).getByRole("combobox", { name: "Pagar com" });

describe("the company of the settlement window", () => {
  it("loads the lists and registers the baixa in the company it opened with", async () => {
    server.use(
      http.post("/settlements", ({ request, response }) => {
        asked.push(`settle ${companyOf(request)}`);
        return response(201).json({ data: aSettlement() });
      }),
    );
    const dialog = await openSettlement();
    switchCompany();
    asked = [];
    await loadAgain();
    await waitFor(() => expect(accountOf(dialog)).toHaveTextContent("Caixa da primeira"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    await waitFor(() => expect(asked).toContain("settle first"));
    expect(asked).toEqual(expect.arrayContaining(["accounts first", "offered first"]));
    expect(asked.filter((each) => each.endsWith("other"))).toEqual([]);
  });

  it("pays with an offered account and reads the title again in the company it opened with", async () => {
    server.use(
      http.post("/intercompany-payments", ({ request, response }) => {
        asked.push(`pay ${companyOf(request)}`);
        return response.untyped(failure(404, "not_found", "Registro não encontrado."));
      }),
    );
    const dialog = await openSettlement();
    await userEvent.click(accountOf(dialog));
    await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
    switchCompany();
    asked = [];
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    await waitFor(() => expect(asked).toEqual(expect.arrayContaining(["pay first", "title first", "offered first"])));
    expect(asked.filter((each) => each.endsWith("other"))).toEqual([]);
  });

  it("does not reuse accounts kept from another company", async () => {
    const dialog = await openSettlement((queryClient) => {
      queryClient.setDefaultOptions({ queries: { staleTime: Infinity, retry: false } });
      queryClient.setQueryData(["finance", "accounts", "list", { page: 1, per_page: 100 }], {
        data: [anAccount({ name: "Caixa da outra" })],
        meta: META,
      });
    });

    await waitFor(() => expect(accountOf(dialog)).toHaveTextContent("Caixa da primeira"));
    expect(screen.queryByText("Caixa da outra")).not.toBeInTheDocument();
  });
});

describe("the company of the list of accounts to link", () => {
  it("lists the accounts and their baixas in the company the window opened with", async () => {
    renderPage(
      <AttachDocumentDialog open onOpenChange={vi.fn()} target={{ kind: "title", id: "t1", label: "Energia de setembro" }} />,
    );
    const dialog = await screen.findByRole("dialog");
    switchCompany();
    await userEvent.click(within(dialog).getByRole("combobox", { name: /Tipo do documento/ }));
    await userEvent.click(await screen.findByRole("option", { name: "Outro" }));
    await userEvent.click(within(dialog).getByRole("button", { name: /Vincular também a/ }));
    await userEvent.click(within(dialog).getByRole("radio", { name: "Baixas" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Buscar conta" }));
    await userEvent.click(await screen.findByRole("option", { name: /Frete de outubro/ }));

    expect(await within(dialog).findByRole("list", { name: "Baixas da conta" })).toBeInTheDocument();
    expect(asked).toEqual(["titles first", "title first"]);
  });
});

function InActiveCompany({ children }: { children: ReactNode }) {
  const base = useActiveCompany();
  const active = useActiveCompanyId();
  if (!base) return null;
  const value = active === OTHER ? { ...base, membership: restrictedTo("account:read") } : base;
  return <ActiveCompanyProvider value={value}>{children}</ActiveCompanyProvider>;
}

function renderAcrossCompanies(ui: ReactElement) {
  client = renderPage(ui).queryClient;
}

function serveBaixaWithFailingReceipt() {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  server.use(
    http.get("/titles/{id}", ({ request, response }) => {
      const company = companyOf(request);
      asked.push(`title ${company}`);
      if (company === "other") return response.untyped(failure(404, "not_found", "Registro não encontrado."));
      return response(200).json({ data: aTitle() });
    }),
    http.post("/settlements", ({ request, response }) => {
      asked.push(`settle ${companyOf(request)}`);
      return response(201).json({ data: aSettlement({ title_id: aTitle().id }) });
    }),
    rawHttp.get(URL_OF("/documents/duplicates"), ({ request }) => {
      asked.push(`duplicates ${companyOf(request)}`);
      return HttpResponse.json({ duplicates: [], restricted_count: 0 });
    }),
    rawHttp.post(URL_OF("/documents"), ({ request }) => {
      asked.push(`receipt ${companyOf(request)}`);
      return failure(500, "internal", "Erro interno.");
    }),
  );
}

async function settleAfterSwitching() {
  const dialog = await screen.findByRole("dialog", { name: /Dar baixa em/ });
  await userEvent.click(within(dialog).getByRole("button", { name: /Comprovante \(opcional\)/ }));
  await userEvent.upload(
    dialog.querySelector("input[type=file]") as HTMLInputElement,
    new File(["%PDF"], "pix.pdf", { type: "application/pdf" }),
  );
  await waitFor(() => expect(asked).toContain("duplicates first"));
  await waitFor(() => expect(accountOf(dialog)).toHaveTextContent("Caixa da primeira"));
  switchCompany();
  asked = [];
  await loadAgain();
  expect(within(dialog).getByText("pix.pdf")).toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

  const retry = await screen.findByRole("dialog", { name: "Baixa registrada" });
  expect(within(retry).getByRole("button", { name: "Tentar enviar de novo" })).toBeInTheDocument();
  await userEvent.click(within(retry).getByRole("button", { name: "Tentar enviar de novo" }));
  await waitFor(() => expect(asked.filter((each) => each === "receipt first")).toHaveLength(2));
  expect(asked.filter((each) => each === "settle first")).toHaveLength(1);
  expect(asked.filter((each) => /^(settle|receipt|accounts|offered|duplicates) other$/.test(each))).toEqual([]);
}

describe("the pages behind the settlement window", () => {
  it("keeps the page of the conta and the window when the other company cannot see it", async () => {
    serveBaixaWithFailingReceipt();
    renderAcrossCompanies(
      <InActiveCompany>
        <TitlePage id={aTitle().id} kind="payable" />
      </InActiveCompany>,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Dar baixa" }));
    await settleAfterSwitching();

    expect(asked).toContain("title first");
    expect(asked).not.toContain("title other");
    expect(screen.queryByText("Registro não encontrado")).not.toBeInTheDocument();
  });

  it("saves a baixa with the version read again after a conflict", async () => {
    let version = 1;
    const sent: unknown[] = [];
    server.use(
      http.get("/titles/{id}", ({ response }) =>
        response(200).json({ data: aTitle({ version, has_settlements: true, settlements: [aSettlement({ discount: 100 })] }) }),
      ),
      http.patch("/settlements/{id}", async ({ request, response }) => {
        const body = await request.json();
        sent.push(body.version);
        if (body.version === 2) return response(200).json({ data: aSettlement() });
        version = 2;
        return response.untyped(failure(409, "conflict", "Registro alterado."));
      }),
    );
    renderPage(<TitlePage id={aTitle().id} kind="payable" />);
    await userEvent.click((await screen.findAllByRole("button", { name: /^Editar a baixa/ }))[0]);
    const dialog = await screen.findByRole("dialog");
    const change = async () => {
      await userEvent.type(await within(dialog).findByRole("textbox", { name: "Desconto" }), "1");
      await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    };
    await change();
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(within(dialog).queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument());
    await change();
    await waitFor(() => expect(sent).toEqual([1, 2]));
  });

  it("opens the window in the company of the page after a switch", async () => {
    serveBaixaWithFailingReceipt();
    renderPage(<TitlePage id={aTitle().id} kind="payable" />);
    const settle = await screen.findByRole("button", { name: "Dar baixa" });
    switchCompany();
    asked = [];
    await userEvent.click(settle);
    const dialog = await screen.findByRole("dialog", { name: /Dar baixa em/ });
    await waitFor(() => expect(accountOf(dialog)).toHaveTextContent("Caixa da primeira"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await waitFor(() => expect(asked).toContain("settle first"));
  });

  it.each([
    ["an ordinary baixa", aSettlement(), "settlement"],
    [
      "a baixa paid with an offered account",
      {
        ...aSettlement({ account_id: null, kind: "intercompany" }),
        intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: "Fazenda São Carlos" },
      },
      "payment",
    ],
  ])("reverses %s in the company of the page", async (_name, settlement, route) => {
    server.use(
      http.get("/titles/{id}", ({ response }) =>
        response(200).json({ data: aTitle({ has_settlements: true, settlements: [settlement] }) }),
      ),
      http.delete("/settlements/{id}", ({ request, response }) => {
        asked.push(`settlement ${companyOf(request)}`);
        return response(200).json({ data: settlement });
      }),
      http.get("/intercompany-payments/{id}", ({ response }) =>
        response(200).json({ data: aCardPayment({ credit_card: false }) }),
      ),
      http.delete("/intercompany-payments/{id}", ({ request, response }) => {
        asked.push(`payment ${companyOf(request)}`);
        return response(204).empty();
      }),
    );
    renderPage(<TitlePage id={aTitle().id} kind="payable" />);
    await userEvent.click((await screen.findAllByRole("button", { name: /^Estornar a baixa/ }))[0]);
    const dialog = await screen.findByRole("alertdialog");
    switchCompany();
    const confirm = within(dialog).getByRole("button", { name: "Estornar baixa" });
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);

    await waitFor(() => expect(asked.filter((each) => /^(settlement|payment) /.test(each))).toEqual([`${route} first`]));
  });

  it("follows the permission of its own company", async () => {
    serveBaixaWithFailingReceipt();
    renderPage(<TitlePage id={aTitle().id} kind="payable" />, { membership: restrictedTo("account:read") });
    expect(await screen.findByRole("heading", { name: /Sem permissão|não tem permissão/ })).toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("keeps the chosen comprovante when the other company cannot register a baixa", async () => {
    serveBaixaWithFailingReceipt();
    renderAcrossCompanies(
      <InActiveCompany>
        <Settle />
      </InActiveCompany>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    await settleAfterSwitching();
  });

  it("keeps the window over the list of contas when the other company cannot see it", async () => {
    serveBaixaWithFailingReceipt();
    server.use(
      http.get("/payables", ({ response }) =>
        response(200).json({ data: [titleRow(aTitle())], meta: { ...META, totals: { open_amount: 0, overdue_amount: 0 } } }),
      ),
    );
    renderAcrossCompanies(
      <InActiveCompany>
        <TitlesPage kind="payable" />
      </InActiveCompany>,
    );
    await userEvent.click((await screen.findAllByRole("button", { name: /Ações da conta/ }))[0]);
    await userEvent.click(await screen.findByRole("menuitem", { name: /^Dar baixa/ }));
    await settleAfterSwitching();
  });
});
