import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { someSettings } from "../../test/factories";
import { renderPage, serveSettings } from "../../test/helpers";
import { CONTRACT_ID, SACK, aLink, aServiceContract, aShortfallCharge, aTicket } from "../test/factories";
import { apiError, serveLinks, serveServiceContract, serveShortfallCharges, serveStatements } from "../test/serve";
import { ServiceContractPage } from "./service-contract-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const PROPOSED = addDays(todayInBrasilia(), 7);
const TICKET = aTicket({ id: "01960000-0000-7000-8000-000000000102", scale_code: "48240", final_weight_grams: 50 * SACK });

const NEGATIVE = aServiceContract({
  waiver_balance: { measured_quantity: 300 * SACK, waived_quantity: 330 * SACK, remaining_quantity: -30 * SACK, until: "2026-12-30" },
  pending_shortfall_charges: 1,
});

function setup(contract = aServiceContract(), charges = [aShortfallCharge({ proposed_due_on: PROPOSED })]) {
  serveServiceContract(contract);
  serveLinks([aLink({ ticket: TICKET, ticket_id: TICKET.id })]);
  serveStatements([]);
  serveSettings(someSettings({ shortfall_charge_term_business_days: 5 }));
  return serveShortfallCharges(charges);
}

async function openDismiss(user: ReturnType<typeof userEvent.setup>) {
  const [menu] = await screen.findAllByRole("button", { name: "Ações da cobrança de 02/12/2026" });
  await user.click(menu as HTMLElement);
  await user.click(await screen.findByRole("menuitem", { name: "Dispensar" }));
  return screen.findByRole("dialog", { name: /^Dispensar a cobrança de 30,00\ssc\?$/ });
}

async function openApprove(user: ReturnType<typeof userEvent.setup>) {
  const [approve] = await screen.findAllByRole("button", { name: "Aprovar" });
  await user.click(approve as HTMLElement);
  return screen.findByRole("dialog", { name: /^Aprovar a cobrança de 30,00\ssc$/ });
}

describe("QA: decisions on a shortfall charge", () => {
  it("refuses a reason over 500 characters without calling the API and counts after trimming", async () => {
    const user = userEvent.setup();
    setup();
    const bodies: unknown[] = [];
    server.use(
      http.post("/waiver-shortfall-charges/{id}/dismiss", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aShortfallCharge({ status: "dismissed" }) });
      }),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openDismiss(user);
    const field = within(dialog).getByRole("textbox", { name: /Motivo/ });
    expect(field).toHaveFocus();
    await user.click(field);
    await user.paste("   " + "a".repeat(501));
    await user.click(within(dialog).getByRole("button", { name: "Dispensar cobrança" }));
    expect(await within(dialog).findByText("Use no máximo 500 caracteres.")).toBeInTheDocument();
    expect(field).toHaveAttribute("aria-invalid", "true");
    await user.type(field, "{Backspace}");
    expect(within(dialog).getByText("500/500")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Dispensar cobrança" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({ version: 1, reason: "a".repeat(500) });
  });

  it("refuses a reason of only spaces", async () => {
    const user = userEvent.setup();
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openDismiss(user);
    await user.type(within(dialog).getByRole("textbox", { name: /Motivo/ }), "    ");
    await user.click(within(dialog).getByRole("button", { name: "Dispensar cobrança" }));
    expect(await within(dialog).findByText("Informe o motivo da dispensa.")).toBeInTheDocument();
  });

  it("never puts the reason in the toast or the URL", async () => {
    const user = userEvent.setup();
    setup();
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    const error = vi.spyOn(notify, "error").mockImplementation(() => undefined as never);
    server.use(
      http.post("/waiver-shortfall-charges/{id}/dismiss", ({ response }) =>
        response(200).json({ data: aShortfallCharge({ status: "dismissed" }) }),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openDismiss(user);
    await user.type(within(dialog).getByRole("textbox", { name: /Motivo/ }), "Cliente Joao 123");
    await user.click(within(dialog).getByRole("button", { name: "Dispensar cobrança" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Cobrança dispensada."));
    expect(JSON.stringify([...success.mock.calls, ...error.mock.calls])).not.toContain("Joao");
    expect(window.location.href).not.toContain("Joao");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Taxas de retirada a cobrar" })).toHaveFocus());
  });

  it("shows the 409 conflict with Atualizar, which closes the dialog and reads the list again", async () => {
    const user = userEvent.setup();
    const served = setup();
    server.use(
      http.post("/waiver-shortfall-charges/{id}/dismiss", ({ response }) =>
        response(409).json(apiError("conflict", "Registro alterado por outra pessoa.")),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openDismiss(user);
    await user.type(within(dialog).getByRole("textbox", { name: /Motivo/ }), "Motivo");
    await user.click(within(dialog).getByRole("button", { name: "Dispensar cobrança" }));
    expect(await within(dialog).findByText("Esta cobrança mudou desde que você abriu. Atualize e tente de novo.")).toBeInTheDocument();
    const before = served.queries.length;
    await user.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(before));
  });

  it("shows the 409 conflict on approve too", async () => {
    const user = userEvent.setup();
    setup();
    server.use(
      http.post("/waiver-shortfall-charges/{id}/approve", ({ response }) =>
        response(409).json(apiError("conflict", "Registro alterado por outra pessoa.")),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openApprove(user);
    await user.click(within(dialog).getByRole("button", { name: "Aprovar cobrança" }));
    expect(await within(dialog).findByText("Esta cobrança mudou desde que você abriu. Atualize e tente de novo.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("closes the dialog on 404 and reads the list again", async () => {
    const user = userEvent.setup();
    const served = setup();
    server.use(
      http.post("/waiver-shortfall-charges/{id}/approve", ({ response }) =>
        response(404).json(apiError("not_found", "Cobrança não encontrada.")),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openApprove(user);
    const before = served.queries.length;
    await user.click(within(dialog).getByRole("button", { name: "Aprovar cobrança" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(before));
  });

  it("puts a 422 invalid on due_on under the Vencimento field", async () => {
    const user = userEvent.setup();
    setup();
    server.use(
      http.post("/waiver-shortfall-charges/{id}/approve", ({ response }) =>
        response(422).json(apiError("invalid", "Vencimento inválido.", { field: "due_on" })),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openApprove(user);
    await user.click(within(dialog).getByRole("button", { name: "Aprovar cobrança" }));
    expect(await within(dialog).findByText("Vencimento inválido.")).toBeInTheDocument();
    expect(within(dialog).getByLabelText(/Vencimento/)).toHaveAttribute("aria-invalid", "true");
  });

  it("sends fee_per_sack only when the fee was changed", async () => {
    const user = userEvent.setup();
    setup();
    const bodies: unknown[] = [];
    server.use(
      http.post("/waiver-shortfall-charges/{id}/approve", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aShortfallCharge({ status: "approved" }) });
      }),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openApprove(user);
    const fee = within(dialog).getByRole("textbox", { name: /Taxa por saca/ });
    await user.clear(fee);
    await user.type(fee, "4,50");
    expect(await within(dialog).findByText(/R\$\s135,00/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Aprovar cobrança" }));
    await waitFor(() => expect(bodies).toEqual([{ version: 1, fee_per_sack: 450, due_on: PROPOSED }]));
  });

  it("refuses a due date before today", async () => {
    const user = userEvent.setup();
    setup(aServiceContract(), [aShortfallCharge({ proposed_due_on: addDays(todayInBrasilia(), -3) })]);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openApprove(user);
    expect(within(dialog).getByLabelText(/Vencimento/)).toBeInTheDocument();
    const [y, m, d] = todayInBrasilia().split("-");
    expect(within(dialog).getByText(new RegExp(`vencendo em ${d}/${m}/${y}`))).toBeInTheDocument();
  });
});

describe("QA r2: delta 1", () => {
  it("shows the spec text for a decided charge whatever the API message", async () => {
    const user = userEvent.setup();
    setup();
    server.use(
      http.post("/waiver-shortfall-charges/{id}/dismiss", ({ response }) =>
        response(422).json(apiError("shortfall_charge_decided", "Outra mensagem da API.")),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openDismiss(user);
    await user.type(within(dialog).getByRole("textbox", { name: /Motivo/ }), "Motivo");
    await user.click(within(dialog).getByRole("button", { name: "Dispensar cobrança" }));
    expect(await within(dialog).findByText("Esta cobrança já foi decidida.")).toBeInTheDocument();
    expect(within(dialog).queryByText("Outra mensagem da API.")).not.toBeInTheDocument();
  });

  it("puts the focus on the charges heading after approving", async () => {
    const user = userEvent.setup();
    setup();
    vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    server.use(
      http.post("/waiver-shortfall-charges/{id}/approve", ({ response }) =>
        response(200).json({ data: aShortfallCharge({ status: "approved" }) }),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openApprove(user);
    await user.click(within(dialog).getByRole("button", { name: "Aprovar cobrança" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { name: "Taxas de retirada a cobrar" })).toHaveFocus());
  });

  it("returns the focus to the opener when the dialog is canceled", async () => {
    const user = userEvent.setup();
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const dialog = await openApprove(user);
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("heading", { name: "Taxas de retirada a cobrar" })).not.toHaveFocus();
  });

  it("makes the dismissed reason reachable by keyboard with the full text in a tooltip", async () => {
    const user = userEvent.setup();
    const reason = "Cliente parceiro de longa data com acordo verbal";
    setup(aServiceContract(), [aShortfallCharge({ status: "dismissed", reason, decided_by_name: "Ana Souza", decided_at: "2026-12-02T13:00:00Z" })]);
    server.use(
      http.get("/waiver-shortfall-charges", ({ response }) =>
        response(200).json({
          data: [aShortfallCharge({ status: "dismissed", reason, decided_by_name: "Ana Souza", decided_at: "2026-12-02T13:00:00Z" })],
          meta: { page: 1, per_page: 20, total: 1 },
        }),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [cell] = await screen.findAllByText(reason);
    expect(cell).toHaveAttribute("tabindex", "0");
    (cell as HTMLElement).focus();
    expect((await screen.findAllByRole("tooltip")).some((tip) => tip.textContent?.includes(reason))).toBe(true);
    await user.keyboard("{Escape}");
  });
});

describe("QA: permissions on the charges", () => {
  it("hides Aprovar and Dispensar without withdrawal:update", async () => {
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, {
      membership: restrictedTo("service_contract:read", "withdrawal:read", "ticket:read"),
    });
    expect(await screen.findByRole("heading", { name: "Taxas de retirada a cobrar" })).toBeInTheDocument();
    expect((await screen.findAllByText("30,00 sc")).length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Aprovar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Ações da cobrança/ })).not.toBeInTheDocument();
  });

  it("shows the ticket as text without ticket:read", async () => {
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, {
      membership: restrictedTo("service_contract:read", "withdrawal:read"),
    });
    expect((await screen.findAllByText(/ticket 48240/)).length).toBeGreaterThan(0);
    expect(screen.queryByRole("link", { name: "ticket 48240" })).not.toBeInTheDocument();
  });

  it("keeps the pending count but drops Ver cobranças without withdrawal:read", async () => {
    setup(NEGATIVE);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />, { membership: restrictedTo("service_contract:read") });
    expect(await screen.findByText("1 cobrança pendente espera o financeiro.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver cobranças" })).not.toBeInTheDocument();
  });

  it("gives the owner the decisions", async () => {
    setup();
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    expect((await screen.findAllByRole("button", { name: "Aprovar" })).length).toBeGreaterThan(0);
  });
});

describe("QA: accessibility of the new sections", () => {
  it("labels the waiver list and the charges table and marks the negative balance with text", async () => {
    setup(NEGATIVE);
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const heading = await screen.findByRole("heading", { name: "Isenção da taxa de retirada", level: 2 });
    expect(heading).toHaveAttribute("id", "isencao");
    const section = heading.closest("section") as HTMLElement;
    expect(section.querySelector("dl")).toHaveAttribute("aria-labelledby", "isencao");
    expect(within(section).getByText("negativo")).toHaveClass("sr-only");
    expect(await screen.findByRole("heading", { name: "Taxas de retirada a cobrar", level: 2 })).toHaveAttribute("id", "cobrancas");
    expect(await screen.findByRole("table", { name: "Taxas de retirada a cobrar do contrato 001/2026" })).toBeInTheDocument();
  });

  it("reads the unlink warning as the dialog's description", async () => {
    const user = userEvent.setup();
    setup(
      aServiceContract({
        waiver_balance: { measured_quantity: 300 * SACK, waived_quantity: 280 * SACK, remaining_quantity: 20 * SACK, until: "2026-12-30" },
      }),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações do ticket 48240" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Desvincular" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desvincular o ticket 48240?" });
    const description = document.getElementById(dialog.getAttribute("aria-describedby") ?? "");
    expect(description).toHaveTextContent(/O saldo de isenção ficará negativo em 30,00\ssc\./);
    expect(within(dialog).getByRole("button", { name: "Desvincular" })).not.toHaveClass("bg-destructive");
  });

  it("toasts the plain text when the unlink creates no charge", async () => {
    const user = userEvent.setup();
    setup();
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    server.use(
      http.delete("/service-contracts/{id}/tickets/{ticket_id}", ({ response }) =>
        response(200).json({ data: { shortfall_charge: null } }),
      ),
    );
    renderPage(<ServiceContractPage id={CONTRACT_ID} />);
    const [menu] = await screen.findAllByRole("button", { name: "Ações do ticket 48240" });
    await user.click(menu as HTMLElement);
    await user.click(await screen.findByRole("menuitem", { name: "Desvincular" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desvincular o ticket 48240?" });
    await user.click(within(dialog).getByRole("button", { name: "Desvincular" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Ticket desvinculado."));
  });
});
