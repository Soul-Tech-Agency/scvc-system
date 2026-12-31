import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { someSettings } from "../../test/factories";
import { renderPage, serveSettings } from "../../test/helpers";
import { CONTRACT_ID, SACK, aLink, aServiceContract, aShortfallCharge, aTicket } from "../test/factories";
import {
  apiError,
  serveLinks,
  serveServiceContract,
  serveShortfallCharge,
  serveShortfallCharges,
  serveStatements,
} from "../test/serve";
import { ServiceContractPage } from "./service-contract-page";
import { leveledChargesText } from "./ticket-suggestions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const PROPOSED = addDays(todayInBrasilia(), 7);

const TICKET = aTicket({ id: "01960000-0000-7000-8000-000000000102", scale_code: "48240", final_weight_grams: 50 * SACK });

function setup(contract = aServiceContract(), charges = [aShortfallCharge({ proposed_due_on: PROPOSED })]) {
  serveServiceContract(contract);
  serveLinks([aLink({ ticket: TICKET, ticket_id: TICKET.id })]);
  serveStatements([]);
  serveSettings(someSettings({ shortfall_charge_term_business_days: 5 }));
  return serveShortfallCharges(charges);
}

const NEGATIVE = aServiceContract({
  waiver_balance: {
    measured_quantity: 300 * SACK,
    waived_quantity: 330 * SACK,
    remaining_quantity: -30 * SACK,
    until: "2026-12-30",
  },
  pending_shortfall_charges: 1,
});

describe("Isenção da taxa de secagem e limpeza", () => {
  it("shows the measured, waived and remaining sacas and the end date", async () => {
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const section = (await screen.findByRole("heading", { name: "Isenção da taxa de secagem e limpeza" })).closest("section") as HTMLElement;
    expect(
      within(section).getByText(
        "As retiradas de Soja de Prado Cereais não pagam a taxa de secagem e limpeza até as sacas medidas neste contrato, até 30/12/2026. O que passar paga a taxa.",
      ),
    ).toBeInTheDocument();
    expect(within(section).getByText("1.500,00 sc (90.000 kg)")).toBeInTheDocument();
    expect(within(section).getByText("1.280,00 sc (76.800 kg)")).toBeInTheDocument();
    expect(within(section).getByText("220,00 sc (13.200 kg)")).toBeInTheDocument();
    expect(screen.queryByText("Taxa de secagem e limpeza")).not.toBeInTheDocument();
  });

  it("warns about a negative balance with the pending count", async () => {
    setup(NEGATIVE);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(
      await screen.findByText("Saldo de isenção negativo: 30,00 sc retiradas sem taxa além do medido."),
    ).toBeInTheDocument();
    expect(screen.getByText("1 cobrança pendente espera o financeiro.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver cobranças" })).toHaveAttribute("href", "#cobrancas");
    expect(screen.getByText(/−30,00 sc/)).toBeInTheDocument();
  });
});

describe("Taxas de retirada a cobrar", () => {
  it("lists the pending charges of the contract", async () => {
    const served = setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(await screen.findByRole("heading", { name: "Taxas de retirada a cobrar" })).toBeInTheDocument();
    expect((await screen.findAllByRole("link", { name: "ticket 48240" })).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/^Ticket desvinculado/).length).toBeGreaterThan(0);
    expect(screen.getAllByText("por Ana Souza").length).toBeGreaterThan(0);
    const pending = served.queries.find((query) => query.get("status") === "pending");
    expect(pending?.get("service_contract_id")).toBe(CONTRACT_ID);
  });

  it("is absent without withdrawal:read", async () => {
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, { membership: restrictedTo("service_contract:read") });
    expect(await screen.findByRole("heading", { name: "Isenção da taxa de secagem e limpeza" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Taxas de retirada a cobrar" })).not.toBeInTheDocument();
  });

  it("is absent when the contract never had a charge", async () => {
    setup(aServiceContract(), []);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(await screen.findByRole("heading", { name: "Isenção da taxa de secagem e limpeza" })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Taxas de retirada a cobrar" })).not.toBeInTheDocument());
  });

  it("approves with the fee and the proposed due date", async () => {
    const user = userEvent.setup();
    setup();
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    const bodies: unknown[] = [];
    server.use(
      http.post("/waiver-shortfall-charges/{id}/approve", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aShortfallCharge({ status: "approved" }) });
      }),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [approve] = await screen.findAllByRole("button", { name: "Aprovar" });
    await user.click(approve as HTMLElement);
    const dialog = await screen.findByRole("dialog", { name: /^Aprovar a cobrança de 30,00\ssc$/ });
    expect(within(dialog).getByText("Prado Cereais · Soja · contrato 001/2026")).toBeInTheDocument();
    expect(await within(dialog).findByText("Hoje mais 5 dias úteis, o prazo da configuração.")).toBeInTheDocument();
    expect(
      within(dialog).getByText(`Será criada uma conta a receber de Prado Cereais de R$ 90,00, vencendo em ${formatCalendarDate(PROPOSED)}.`),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Aprovar cobrança" }));
    await waitFor(() => expect(bodies).toEqual([{ version: 1, due_on: PROPOSED }]));
    expect(success).toHaveBeenCalledWith("Cobrança aprovada. Conta a receber criada.");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Taxas de retirada a cobrar" })).toHaveFocus());
  });

  it("shows the due date's sentence only for a complete date, typed key by key or cleared", async () => {
    const user = userEvent.setup();
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [approve] = await screen.findAllByRole("button", { name: "Aprovar" });
    await user.click(approve as HTMLElement);
    const dialog = await screen.findByRole("dialog", { name: /^Aprovar a cobrança de 30,00\ssc$/ });
    const due = within(dialog).getByRole("textbox", { name: "Vencimento" });
    const proposed = formatCalendarDate(PROPOSED);
    const digits = proposed.replaceAll("/", "");
    await user.clear(due);
    expect(due).toHaveValue("");
    expect(within(dialog).queryByText(/vencendo em/)).not.toBeInTheDocument();
    await user.type(due, digits.slice(0, -1));
    expect(within(dialog).queryByText(/vencendo em/)).not.toBeInTheDocument();
    await user.type(due, digits.slice(-1));
    expect(due).toHaveValue(proposed);
    expect(within(dialog).getByText(new RegExp(`vencendo em ${proposed}`))).toBeInTheDocument();
    await user.clear(due);
    expect(due).toHaveValue("");
    expect(within(dialog).queryByText(/vencendo em/)).not.toBeInTheDocument();
  });

  it("asks for the fee when the charge has none", async () => {
    const user = userEvent.setup();
    setup(aServiceContract(), [aShortfallCharge({ fee_per_sack: null, value: null })]);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect(await screen.findAllByText("Sem taxa")).not.toHaveLength(0);
    const [approve] = await screen.findAllByRole("button", { name: "Aprovar" });
    await user.click(approve as HTMLElement);
    const dialog = await screen.findByRole("dialog", { name: /^Aprovar a cobrança de 30,00\ssc$/ });
    await user.click(within(dialog).getByRole("button", { name: "Aprovar cobrança" }));
    expect(await within(dialog).findByText("Informe a taxa por saca.")).toBeInTheDocument();
  });

  it("shows a decided charge with Atualizar", async () => {
    const user = userEvent.setup();
    setup();
    server.use(
      http.post("/waiver-shortfall-charges/{id}/approve", ({ response }) =>
        response(422).json(apiError("shortfall_charge_decided", "Cobrança dispensada por outra pessoa.")),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [approve] = await screen.findAllByRole("button", { name: "Aprovar" });
    await user.click(approve as HTMLElement);
    const dialog = await screen.findByRole("dialog", { name: /^Aprovar a cobrança de 30,00\ssc$/ });
    await user.click(within(dialog).getByRole("button", { name: "Aprovar cobrança" }));
    expect(await within(dialog).findByText("Esta cobrança já foi decidida.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("dismisses with a required reason", async () => {
    const user = userEvent.setup();
    setup();
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    const bodies: unknown[] = [];
    server.use(
      http.post("/waiver-shortfall-charges/{id}/dismiss", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aShortfallCharge({ status: "dismissed" }) });
      }),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações da cobrança de 02/12/2026" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Dispensar" }));
    const dialog = await screen.findByRole("dialog", { name: /^Dispensar a cobrança de 30,00\ssc\?$/ });
    expect(within(dialog).getByText("Essas sacas não serão cobradas de novo se o saldo cair outra vez.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Dispensar cobrança" }));
    expect(await within(dialog).findByText("Informe o motivo da dispensa.")).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: /Motivo/ }), "  Cliente parceiro ");
    await user.click(within(dialog).getByRole("button", { name: "Dispensar cobrança" }));
    await waitFor(() => expect(bodies).toEqual([{ version: 1, reason: "Cliente parceiro" }]));
    expect(success).toHaveBeenCalledWith("Cobrança dispensada.");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Taxas de retirada a cobrar" })).toHaveFocus());
  });

  it("shows a dismissed charge's reason in a tooltip reachable by keyboard", async () => {
    const reason = "Cliente parceiro de longa data, a diretoria decidiu não cobrar esta diferença.";
    setup(aServiceContract(), [
      aShortfallCharge({ status: "dismissed", reason, decided_by_name: "Bia Lima", decided_at: "2026-12-03T13:00:00Z" }),
    ]);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, { searchParams: "?cobrancas=todas" });
    const [trigger] = await screen.findAllByText(reason);
    expect(trigger).toHaveAttribute("tabindex", "0");
    expect(trigger).not.toHaveAttribute("title");
    (trigger as HTMLElement).focus();
    expect((await screen.findAllByRole("tooltip")).length).toBeGreaterThan(0);
  });

  it("shows a reduced charge and reads its reductions by id", async () => {
    const user = userEvent.setup();
    const reduced = aShortfallCharge({ quantity: 20 * SACK, original_quantity: 30 * SACK, reduced: true, value: 6_000 });
    setup(aServiceContract(), [reduced]);
    serveShortfallCharge({
      ...reduced,
      reductions: [
        {
          created_at: "2026-12-03T13:00:00Z",
          quantity_before: 30 * SACK,
          quantity_after: 20 * SACK,
          cause: "ticket_linked",
          cause_text: "Ticket vinculado novamente",
          ticket_id: TICKET.id,
          ticket_scale_code: "48213",
          withdrawal_id: null,
          created_by_name: null,
        },
      ],
    });
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect((await screen.findAllByText("Reduzida de 30,00 sc")).length).toBeGreaterThan(0);
    const [toggle] = screen.getAllByRole("button", { name: "Ver as reduções" });
    await user.click(toggle as HTMLElement);
    expect(
      await screen.findByText("03/12/2026 · de 30,00 sc para 20,00 sc · Ticket vinculado novamente (ticket 48213) · pelo sistema"),
    ).toBeInTheDocument();
  });
});

describe("Desvincular with the waiver", () => {
  it("warns the balance goes negative and toasts the created charge", async () => {
    const user = userEvent.setup();
    setup(
      aServiceContract({
        waiver_balance: { measured_quantity: 300 * SACK, waived_quantity: 280 * SACK, remaining_quantity: 20 * SACK, until: "2026-12-30" },
      }),
    );
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    server.use(
      http.delete("/service-contracts/{id}/tickets/{ticket_id}", ({ response }) =>
        response(200).json({ data: { shortfall_charge: aShortfallCharge() } }),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações do ticket 48240" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Desvincular" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desvincular o ticket 48240?" });
    expect(
      within(dialog).getByText(
        "O saldo de isenção ficará negativo em 30,00 sc. Será criada uma cobrança pendente da taxa de secagem e limpeza sobre essa diferença, para o financeiro aprovar ou dispensar.",
      ),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Desvincular" }));
    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(String(success.mock.calls[0]?.[0]).replace(/\s/g, " ")).toBe("Ticket desvinculado. Cobrança pendente de 30,00 sc criada.");
    await waitFor(() => expect(document.getElementById("cobrancas")).toHaveFocus());
  });

  it("speaks of the new part when the balance was already negative", async () => {
    const user = userEvent.setup();
    setup(NEGATIVE);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações do ticket 48240" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Desvincular" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desvincular o ticket 48240?" });
    expect(
      within(dialog).getByText(
        "O saldo de isenção ficará negativo em 80,00 sc. Será criada uma cobrança pendente da taxa de secagem e limpeza sobre a parte nova, 50,00 sc, para o financeiro aprovar ou dispensar.",
      ),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(document.getElementById("tickets")).toHaveFocus());
  });

  it("states the balance that stays when it covers the ticket", async () => {
    const user = userEvent.setup();
    setup(
      aServiceContract({
        waiver_balance: { measured_quantity: 300 * SACK, waived_quantity: 100 * SACK, remaining_quantity: 200 * SACK, until: "2026-12-30" },
      }),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações do ticket 48240" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Desvincular" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desvincular o ticket 48240?" });
    expect(within(dialog).getByText("O saldo de isenção fica em 150,00 sc.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Desvincular" })).toHaveAttribute("data-variant", "default");
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(document.getElementById("tickets")).toHaveFocus());
  });
});

describe("leveledChargesText", () => {
  it("names only the parts that apply", () => {
    expect(leveledChargesText(0, 0)).toBeNull();
    expect(leveledChargesText(1, 0)).toBe("Taxas de retirada a cobrar: 1 cancelada. O saldo voltou.");
    expect(leveledChargesText(2, 1)).toBe("Taxas de retirada a cobrar: 2 canceladas, 1 reduzida. O saldo voltou.");
  });
});
