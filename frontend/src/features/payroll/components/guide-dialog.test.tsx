import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aCharges, anError, serveCharges, serveGuides } from "@/test/payroll/handlers";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";

import type { ChargeGuideData, RevenueCodeData } from "../api/types";
import { ChargesPage } from "./charges-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const ACCOUNTANT = restrictedTo("payroll_guide:manage");
const PAYABLE = { id: "t9", payee_name: "Receita Fictícia", due_on: "2026-11-20", total: 40_903 };
const CODE: RevenueCodeData = {
  id: "c1",
  code: "1082",
  description: "Terceiros fictício",
  component: "third_parties",
  version: 1,
};
const GUIDE: ChargeGuideData = {
  guide: {
    id: "g1",
    competence: "2026-10-01",
    guide_kind: "dctfweb_darf",
    period: "monthly",
    version: 3,
    titles: [
      { title_id: "t1", role: "personnel" },
      { title_id: "t2", role: "funrural_production" },
      { title_id: "t3", role: "personnel" },
    ],
    lines: [{ revenue_code_id: "c1", amount: 40_903 }],
    created_at: "2026-11-05T12:00:00Z",
  },
  titles: [
    { title_id: "t1", total: 40_903, removed_in_finance: false, due_on: "2026-11-20" },
    { title_id: "t2", total: 50_000, removed_in_finance: false, due_on: "2026-11-20" },
    { title_id: "t3", total: null, removed_in_finance: true, due_on: null },
  ],
  consistency: [],
  no_breakdown: false,
};

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
});

afterEach(() => {
  vi.useRealTimers();
});

async function choose(field: HTMLElement, option: string) {
  await userEvent.click(field);
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

describe("the guides of the month", () => {
  it("lets the accountant record a guide alone, with the amounts he types", async () => {
    serveCharges(aCharges({ fgts_by_employee: null }));
    const served = serveGuides({ payables: [PAYABLE], codes: [CODE] });
    renderPayrollPage(<ChargesPage />, { membership: ACCOUNTANT });

    await userEvent.click(await screen.findByRole("button", { name: "Registrar guia" }));
    const dialog = await screen.findByRole("dialog", { name: "Registrar guia de 10/2026" });
    await choose(await within(dialog).findByRole("combobox", { name: "Guia" }), "DARF DCTFWeb");
    expect(within(dialog).queryByRole("checkbox", { name: "É a guia do 13º" })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("checkbox", { name: /Receita Fictícia · vence em 20\/11\/2026/ }));
    expect(within(dialog).queryByRole("combobox", { name: "Código 1" })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar código" }));
    expect(within(dialog).getByRole("textbox", { name: "Valor do código 1" })).toHaveValue("");
    await choose(within(dialog).getByRole("combobox", { name: "Código 1" }), "1082 · Terceiros fictício");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Valor do código 1" }), "40903");
    expect(await seriousAxeViolations(dialog)).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar guia" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(served.recorded).toEqual([
      {
        competence: "2026-10-01",
        guide_kind: "dctfweb_darf",
        period: "monthly",
        titles: [{ title_id: "t9", role: "personnel" }],
        lines: [{ revenue_code_id: "c1", amount: 40_903 }],
      },
    ]);
  });

  it("asks for the guide and the bill before sending", async () => {
    serveCharges(aCharges());
    const served = serveGuides({ payables: [PAYABLE], codes: [CODE] });
    renderPayrollPage(<ChargesPage />, { membership: ACCOUNTANT });

    await userEvent.click(await screen.findByRole("button", { name: "Registrar guia" }));
    await userEvent.click(await screen.findByRole("button", { name: "Salvar guia" }));

    expect(await screen.findByText("Escolha a guia.")).toBeInTheDocument();
    expect(screen.getByText("Marque ao menos uma conta a pagar.")).toBeInTheDocument();
    expect(served.recorded).toEqual([]);
  });

  it.each([
    [
      "the accountant is told to ask for one with a payee that has a CNPJ, the only ones he gets",
      ACCOUNTANT,
      "Nenhuma conta a pagar para vincular. Peça a quem lança contas que ponha a guia em Contas a pagar, numa categoria de folha, com um favorecido que tenha CNPJ.",
    ],
    [
      "whoever gets every bill but can't record one is told to ask too",
      restrictedTo("payroll_guide:manage", "title:read", "payroll:read"),
      "Nenhuma conta a pagar para vincular. Peça a quem lança contas que ponha a guia em Contas a pagar, numa categoria de folha, com um favorecido que tenha CNPJ.",
    ],
    [
      "whoever gets every bill and records them is sent to do it",
      restrictedTo("payroll_guide:manage", "title:read", "title:create", "payroll:read"),
      "Nenhuma conta a pagar para vincular. Lance a guia em Contas a pagar, numa categoria de folha, e volte aqui.",
    ],
  ])("without a bill to link, %s", async (_, membership, text) => {
    serveCharges(aCharges());
    serveGuides({ codes: [CODE] });
    renderPayrollPage(<ChargesPage />, { membership });

    await userEvent.click(await screen.findByRole("button", { name: "Registrar guia" }));

    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it.each([
    ["is told to ask for a guide that isn't there, without every bill", ACCOUNTANT, 1],
    ["isn't, with every bill", restrictedTo("payroll_guide:manage", "title:read", "payroll:read"), 0],
  ])("with other bills to link, the person %s", async (_, membership, times) => {
    serveCharges(aCharges());
    serveGuides({ codes: [CODE], payables: [PAYABLE] });
    renderPayrollPage(<ChargesPage />, { membership });

    await userEvent.click(await screen.findByRole("button", { name: "Registrar guia" }));

    expect(await screen.findByRole("checkbox", { name: /^Receita Fictícia/ })).toBeInTheDocument();
    expect(
      screen.queryAllByText(
        "A guia não está na lista? Peça a quem lança contas que a ponha em Contas a pagar, numa categoria de folha, com um favorecido que tenha CNPJ.",
      ),
    ).toHaveLength(times);
  });

  it("offers the 13º only on a DARF of December", async () => {
    serveCharges(aCharges({ competence: "2026-12-01" }));
    const served = serveGuides({ payables: [PAYABLE] });
    renderPayrollPage(<ChargesPage />, { membership: ACCOUNTANT, searchParams: "?competencia=2026-12" });

    await userEvent.click(await screen.findByRole("button", { name: "Registrar guia" }));
    const kind = await screen.findByRole("combobox", { name: "Guia" });
    await choose(kind, "FGTS Digital");
    expect(screen.queryByRole("checkbox", { name: "É a guia do 13º" })).not.toBeInTheDocument();
    await choose(kind, "DARF IRRF");
    await userEvent.click(screen.getByRole("checkbox", { name: "É a guia do 13º" }));
    await userEvent.click(screen.getByRole("checkbox", { name: /Receita Fictícia/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar guia" }));

    await waitFor(() => expect(served.recorded[0]?.period).toBe("thirteenth"));
  });

  it("registers a revenue code and puts it on the guide", async () => {
    serveCharges(aCharges());
    const served = serveGuides({ payables: [PAYABLE] });
    renderPayrollPage(<ChargesPage />, { membership: ACCOUNTANT });

    await userEvent.click(await screen.findByRole("button", { name: "Registrar guia" }));
    await userEvent.click(await screen.findByRole("button", { name: "Cadastrar código de receita" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo código de receita" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Código" }), "1082");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Descrição" }), "Terceiros fictício");
    await choose(within(dialog).getByRole("combobox", { name: "O que este código paga" }), "Terceiros");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar código" }));

    expect(await screen.findByRole("combobox", { name: "Código 1" })).toHaveTextContent("1082 · Terceiros fictício");
    expect(served.codes).toEqual([{ code: "1082", description: "Terceiros fictício", component: "third_parties" }]);
  });

  it("edits a guide keeping its Funrural bill and leaving out the one finance removed", async () => {
    serveCharges(aCharges({ guides: [GUIDE] }));
    const served = serveGuides({ codes: [CODE] });
    renderPayrollPage(<ChargesPage />, { membership: ACCOUNTANT });

    await userEvent.click(await screen.findByRole("button", { name: "Editar a guia DARF DCTFWeb 10/2026" }));
    const amount = await screen.findByRole("textbox", { name: "Valor do código 1" });
    expect(screen.getAllByRole("checkbox")).toHaveLength(1);
    expect(screen.getByRole("checkbox", { name: /Já vinculada a esta guia/ })).toBeChecked();
    await userEvent.clear(amount);
    await userEvent.type(amount, "40904");
    await userEvent.click(screen.getByRole("button", { name: "Salvar guia" }));

    await waitFor(() =>
      expect(served.updated).toEqual([
        {
          id: "g1",
          body: {
            version: 3,
            titles: [
              { title_id: "t1", role: "personnel" },
              { title_id: "t2", role: "funrural_production" },
            ],
            lines: [{ revenue_code_id: "c1", amount: 40_904 }],
          },
        },
      ]),
    );
  });

  it("shows why the server refused, inside the dialog", async () => {
    serveCharges(aCharges({ guides: [GUIDE] }));
    serveGuides({
      codes: [CODE],
      writeFailure: { status: 409, body: anError("title_linked", "Esta conta já está vinculada a outra guia.") },
    });
    renderPayrollPage(<ChargesPage />, { membership: ACCOUNTANT });

    await userEvent.click(await screen.findByRole("button", { name: "Editar a guia DARF DCTFWeb 10/2026" }));
    await userEvent.click(await screen.findByRole("button", { name: "Salvar guia" }));

    expect(await screen.findByText("Esta conta já está vinculada a outra guia.")).toBeInTheDocument();
  });

  it("removes a guide after the confirmation", async () => {
    serveCharges(aCharges({ guides: [GUIDE] }));
    const served = serveGuides();
    renderPayrollPage(<ChargesPage />, { membership: ACCOUNTANT });

    await userEvent.click(await screen.findByRole("button", { name: "Remover a guia DARF DCTFWeb 10/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a guia DARF DCTFWeb 10/2026?" });
    expect(served.removed).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover guia" }));

    await waitFor(() => expect(served.removed).toEqual([{ id: "g1", version: "3" }]));
  });
});
