import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { clearActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { AttachDocumentDialog } from "../documents/components/attach-document-dialog";
import { CARD_OFFER, failure } from "../shared-accounts/test/serve";
import { aSettlement, aTitle, anAccount } from "../test/factories";
import { renderPage } from "../test/helpers";
import { SettlementDialog } from "./settlement-dialog";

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
      return response(200).json({ data: [anAccount({ name })], meta: META });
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

const accountOf = (dialog: HTMLElement) => within(dialog).getByRole("combobox", { name: "Pagar com a conta" });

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
