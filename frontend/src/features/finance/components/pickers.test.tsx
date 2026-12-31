import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ACCOUNT_ID, ACCOUNT_TOTALS, CASH_ID, aCashBox, aCategory, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCategories } from "../test/helpers";
import { AccountSelect } from "./account-select";
import { CategorySelect } from "./category-select";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function AccountHarness({ initial = null, variant }: { initial?: string | null; variant?: "field" | "filter" }) {
  const [value, setValue] = useState<string | null>(initial);
  return (
    <>
      <label htmlFor="conta">Conta</label>
      <AccountSelect id="conta" value={value} variant={variant} onChange={(next) => setValue(next)} />
      <output>{value ?? "nenhuma"}</output>
    </>
  );
}

function CategoryHarness({ kind, initial = null }: { kind: "expense" | "income" | null; initial?: string | null }) {
  const [value, setValue] = useState<string | null>(initial);
  return (
    <>
      <label htmlFor="categoria">Categoria</label>
      <CategorySelect
        id="categoria"
        kind={kind}
        variant={kind === null ? "filter" : "field"}
        value={value}
        onChange={(next) => setValue(next)}
      />
      <output>{value ?? "nenhuma"}</output>
    </>
  );
}

describe("AccountSelect", () => {
  beforeEach(() => resetNavigation());

  it("lists each account with its bank or Caixa and its balance", async () => {
    serveAccounts([anAccount(), aCashBox()]);
    renderPage(<AccountHarness />);
    const trigger = screen.getByRole("combobox", { name: "Conta" });
    expect(trigger).toHaveTextContent("Escolha a conta");
    await userEvent.click(trigger);
    const option = await screen.findByRole("option", { name: /^Sicredi Principal/ });
    expect(option).toHaveTextContent("Banco 748 · Ag. 0101 · 12345-6");
    expect(option).toHaveTextContent("R$ 120.000,00");
    expect(screen.getByRole("option", { name: /^Caixa da balança/ })).toHaveTextContent("Caixa");
    await userEvent.click(option);
    expect(screen.getByRole("status")).toHaveTextContent(ACCOUNT_ID);
    expect(trigger).toHaveTextContent("Sicredi Principal");
  });

  it("works as a filter with all the accounts first", async () => {
    serveAccounts([anAccount(), aCashBox()]);
    renderPage(<AccountHarness variant="filter" initial={CASH_ID} />);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta: Caixa da balança" })).toBeInTheDocument(),
    );
    expect(screen.getByRole("combobox", { name: "Conta: Caixa da balança" })).toHaveAttribute("data-active", "true");
    await userEvent.click(screen.getByRole("combobox", { name: "Conta: Caixa da balança" }));
    await userEvent.click(await screen.findByRole("option", { name: "Todas as contas" }));
    expect(screen.getByRole("combobox", { name: "Conta: Todas" })).toHaveAttribute("data-active", "false");
    expect(screen.getByRole("status")).toHaveTextContent("nenhuma");
  });

  it("shows the placeholder for an account that is gone", async () => {
    serveAccounts([anAccount()]);
    renderPage(<AccountHarness initial="gone" />);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Escolha a conta"),
    );
  });

  it("offers to retry a failed list and to register the first account", async () => {
    let calls = 0;
    server.use(
      http.get("/accounts", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0, totals: ACCOUNT_TOTALS } });
      }),
    );
    renderPage(<AccountHarness />);
    await userEvent.click(screen.getByRole("combobox", { name: "Conta" }));
    await userEvent.click(
      await screen.findByRole("option", { name: "Não foi possível carregar. Tentar de novo." }),
    );
    await userEvent.click(screen.getByRole("combobox", { name: "Conta" }));
    const listbox = await screen.findByRole("listbox");
    expect(await within(listbox).findByText("Nenhuma conta encontrada.")).toBeInTheDocument();
    await userEvent.click(within(listbox).getByRole("option", { name: "Cadastrar conta" }));
    expect(router.push).toHaveBeenCalledWith("/financeiro/contas/nova");
  });

  it("is replaced by a sentence without account:read", () => {
    renderPage(<AccountHarness />, { membership: restrictedTo("transaction:read") });
    expect(screen.getByText("Você não tem permissão para ver as contas. Peça a um dono a permissão “Contas e caixa: Ver”.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
  });
});

describe("CategorySelect", () => {
  it("lists only the categories of the form's kind, marking the system ones", async () => {
    const served = serveCategories([
      aCategory(),
      aCategory({ id: "g", name: "Compra de grão", system_key: "grain_purchase" }),
      aCategory({ id: "r", name: "Outras receitas", kind: "income" }),
    ]);
    renderPage(<CategoryHarness kind="expense" />);
    await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
    expect(await screen.findByRole("option", { name: /^Compra de grão/ })).toHaveTextContent("Do sistema");
    expect(screen.getByRole("option", { name: "Energia" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Outras receitas" })).not.toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Cadastrar categoria" })).toBeInTheDocument();
    expect(served.queries[0]?.get("kind")).toBe("expense");
    expect(served.queries[0]?.get("per_page")).toBe("100");
  });

  it("groups both kinds as a filter, without the register option", async () => {
    serveCategories([aCategory(), aCategory({ id: "r", name: "Outras receitas", kind: "income" })]);
    renderPage(<CategoryHarness kind={null} />);
    await userEvent.click(screen.getByRole("combobox", { name: "Categoria: Todas" }));
    const listbox = await screen.findByRole("listbox");
    expect(within(listbox).getByRole("option", { name: "Todas as categorias" })).toBeInTheDocument();
    expect(await within(listbox).findByRole("group", { name: "Despesas" })).toBeInTheDocument();
    expect(within(listbox).getByRole("group", { name: "Receitas" })).toBeInTheDocument();
    expect(within(listbox).queryByRole("option", { name: "Cadastrar categoria" })).not.toBeInTheDocument();
  });

  it("says that a filter's category was not found, instead of Todas, and lets it be cleared", async () => {
    serveCategories([aCategory()]);
    renderPage(<CategoryHarness kind={null} initial="01960000-0000-7000-8000-0000000000f9" />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Categoria: não encontrada" }));
    await userEvent.click(await screen.findByRole("option", { name: "Todas as categorias" }));
    expect(screen.getByText("nenhuma")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Categoria: Todas" })).toBeInTheDocument();
  });

  describe("for who may not see the pay (#158)", () => {
    const reader = restrictedTo("category:read", "employee_payment:create", "title:read", "title_without_salary:read");
    const salaries = aCategory({ id: "01960000-0000-7000-8000-0000000000fa", name: "Salários", is_payroll: true });

    it.each([
      ["a form", "expense", "Categoria"],
      ["a filter", null, "Categoria: Todas"],
    ] as const)("leaves the payroll categories the API still sends out of %s", async (_where, kind, name) => {
      serveCategories([aCategory(), salaries]);
      renderPage(<CategoryHarness kind={kind} />, { membership: reader });
      await userEvent.click(screen.getByRole("combobox", { name }));
      expect(await screen.findByRole("option", { name: "Energia" })).toBeInTheDocument();
      expect(screen.queryByRole("option", { name: "Salários" })).not.toBeInTheDocument();
    });

    it("doesn't name one that a filter of an old address brings", async () => {
      serveCategories([aCategory(), salaries]);
      renderPage(<CategoryHarness kind={null} initial={salaries.id} />, { membership: reader });
      expect(await screen.findByRole("combobox", { name: "Categoria: não encontrada" })).toBeInTheDocument();
    });

    it("keeps offering them to everyone else", async () => {
      serveCategories([aCategory(), salaries]);
      renderPage(<CategoryHarness kind="expense" />, {
        membership: restrictedTo("category:read", "title:read", "title_without_salary:read", "salary:read"),
      });
      await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
      expect(await screen.findByRole("option", { name: "Salários" })).toBeInTheDocument();
    });
  });

  it("hides the register option from a member without category:create", async () => {
    serveCategories([aCategory()]);
    renderPage(<CategoryHarness kind="expense" />, { membership: restrictedTo("category:read") });
    await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
    expect(await screen.findByRole("option", { name: "Energia" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Cadastrar categoria" })).not.toBeInTheDocument();
  });

  it("is replaced by a sentence without category:read", () => {
    renderPage(<CategoryHarness kind="expense" />, { membership: restrictedTo("transaction:create") });
    expect(screen.getByText("Você não tem permissão para ver as categorias.")).toBeInTheDocument();
  });
});
