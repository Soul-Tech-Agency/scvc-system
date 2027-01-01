import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { MANUAL_TICKET_APPROVE } from "@/lib/permissions";
import { aHarvest, aStockBalance, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { ManualInfo } from "../lib/manual-ticket";
import { aTicketParticipant, aTicketProduct } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { MANUAL_TICKET_ID, aManualTicket, pick, safra, serveRecords, soja } from "../test/manual";
import { APPROVE_LABEL, ASK_APPROVER, REFUSE_LABEL, RELAUNCH_TO_APPROVE, WAITING_TEXT } from "./manual-approval";
import { HARVEST_ASKS_APPROVAL } from "./repost-ticket-dialog";
import { TicketPage } from "./ticket-page";
import { STATUS_HEADING_ID } from "./ticket-status-block";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
const flag = vi.hoisted(() => ({ approval: true }));
vi.mock("../lib/manual-ticket", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/manual-ticket")>()),
  get MANUAL_APPROVAL_OFFERED() {
    return flag.approval;
  },
}));

vi.setConfig({ testTimeout: 30_000 });

const NOBODY = { decided_at: null, decided_by_user_id: null, decided_by_name: null, reason: null };
const ANA = {
  decided_at: "2026-12-30T13:00:00Z",
  decided_by_user_id: "01960000-0000-7000-8000-000000000002",
  decided_by_name: "Ana Souza",
  reason: null,
};

function ticketWith(stock: Parameters<typeof aManualTicket>[0], approval: ManualInfo["approval"]) {
  return aManualTicket({ stock_movement_id: null, ...stock }, { approval });
}

const waiting = ticketWith(
  { stock_status: "rejected", stock_rejection: "awaiting_approval" },
  { status: "waiting", version: 3, ...NOBODY },
);
const approved = ticketWith(
  { stock_status: "requested", stock_rejection: null },
  { status: "approved", version: 4, ...ANA },
);
const refused = ticketWith(
  { stock_status: "rejected", stock_rejection: "approval_refused" },
  { status: "refused", version: 4, ...ANA, reason: "Peso não confere" },
);

describe("a manual ticket that waits for approval", () => {
  beforeEach(() => {
    resetNavigation();
    flag.approval = true;
  });

  it("goes to the stock only after the person confirms what they read", async () => {
    let current = waiting;
    const sent: unknown[] = [];
    serveTicket(() => current);
    server.use(
      http.post("/manual-tickets/{id}/approve", async ({ request, response }) => {
        sent.push(await request.json());
        current = approved;
        return response(200).json({ data: approved });
      }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByText(WAITING_TEXT)).toBeInTheDocument();
    expect(screen.queryByText(/Recusado pelo estoque/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Relançar no estoque" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: APPROVE_LABEL }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aprovar o ticket manual M-12?" });
    for (const label of ["Produto", "Produtor", "Data", "Placas", "Descontos", "Peso final", "Safra"]) {
      expect(within(dialog).getByText(label)).toBeInTheDocument();
    }
    expect(sent).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: APPROVE_LABEL }));

    expect(await screen.findByText(/^Ana Souza, /)).toBeInTheDocument();
    expect(sent).toEqual([{ version: 3 }]);
    await waitFor(() => expect(document.getElementById(STATUS_HEADING_ID)).toHaveFocus());
    expect(screen.queryByRole("button", { name: APPROVE_LABEL })).not.toBeInTheDocument();
  });

  it("keeps written in the window that the note already has a purchase", async () => {
    const message = "Uma nota ligada a este ticket já tem uma compra de insumos, que dá entrada no estoque.";
    serveTicket(waiting);
    server.use(
      http.post("/manual-tickets/{id}/approve", ({ response }) =>
        response(422).json(errorBody("ticket_note_has_purchase", message)),
      ),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: APPROVE_LABEL }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aprovar o ticket manual M-12?" });
    await userEvent.click(within(dialog).getByRole("button", { name: APPROVE_LABEL }));

    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });

  it("names no harvest for a product that isn't grain, which never has one", async () => {
    const product = aTicketProduct({ product_name: "Adubo", product_category: "fertilizer", product_subcategory: "npk" });
    serveTicket({ ...waiting, product });
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: APPROVE_LABEL }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aprovar o ticket manual M-12?" });
    expect(within(dialog).getByText("Adubo")).toBeInTheDocument();
    expect(within(dialog).queryByText("Safra")).not.toBeInTheDocument();
  });

  it("is refused only with a reason, and stays with it on the page", async () => {
    let current = waiting;
    const sent: unknown[] = [];
    serveTicket(() => current);
    server.use(
      http.post("/manual-tickets/{id}/refuse", async ({ request, response }) => {
        sent.push(await request.json());
        current = refused;
        return response(200).json({ data: refused });
      }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: REFUSE_LABEL }));
    const dialog = await screen.findByRole("alertdialog", { name: "Recusar o ticket manual M-12?" });
    await userEvent.click(within(dialog).getByRole("button", { name: REFUSE_LABEL }));
    expect(await within(dialog).findByText("Informe o motivo.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo da recusa" }), "Peso não confere");
    await userEvent.click(within(dialog).getByRole("button", { name: REFUSE_LABEL }));

    expect(await screen.findByText("Peso não confere")).toBeInTheDocument();
    expect(sent).toEqual([{ version: 3, reason: "Peso não confere" }]);
    expect(screen.getByRole("button", { name: APPROVE_LABEL })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: REFUSE_LABEL })).not.toBeInTheDocument();
  });

  it("shows who decided first when two people decide at once", async () => {
    let current = waiting;
    serveTicket(() => current);
    server.use(
      http.post("/manual-tickets/{id}/approve", ({ response }) => {
        current = refused;
        return response(409).json(errorBody("conflict", "Este ticket mudou enquanto você lia. Confira de novo."));
      }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: APPROVE_LABEL }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: APPROVE_LABEL }));

    expect(await within(dialog).findByText(/mudou enquanto você lia/)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: APPROVE_LABEL })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    expect(await screen.findByText(/^Ana Souza, /)).toBeInTheDocument();
  });

  it("says that an undone and corrected ticket still has to be relaunched before anyone can approve it", async () => {
    serveTicket(
      ticketWith({ stock_status: "reverted", stock_rejection: null }, { status: "waiting", version: 6, ...NOBODY }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByText(RELAUNCH_TO_APPROVE)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: APPROVE_LABEL })).not.toBeInTheDocument();
  });

  it("warns that relaunching an approved ticket with another harvest asks for a new approval", async () => {
    let current = ticketWith(
      { stock_status: "reverted", stock_rejection: null },
      { status: "approved", version: 6, ...ANA },
    );
    const bodies: unknown[] = [];
    serveRecords();
    serveTicket(() => current);
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        current = waiting;
        return response(200).json({ data: waiting });
      }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();
    expect(screen.queryByText(RELAUNCH_TO_APPROVE)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket M-12 no estoque?" });
    expect(within(dialog).queryByText(HARVEST_ASKS_APPROVAL)).not.toBeInTheDocument();
    await pick("Safra (opcional)", /Soja 2026\/27/);
    expect(await within(dialog).findByText(HARVEST_ASKS_APPROVAL)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

    expect(await screen.findByText(WAITING_TEXT)).toBeInTheDocument();
    expect(bodies).toEqual([{ harvest_id: safra.id }]);
  });

  it.each([true, false])(
    "warns about another harvest on a ticket typed before the rule only while the approval is on (%s)",
    async (on) => {
      flag.approval = on;
      serveRecords();
      serveTicket(ticketWith({ stock_status: "reverted", stock_rejection: null }, undefined));
      renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

      await userEvent.click(await screen.findByRole("button", { name: "Relançar no estoque" }));
      const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket M-12 no estoque?" });
      expect(within(dialog).queryByText(HARVEST_ASKS_APPROVAL)).not.toBeInTheDocument();
      await pick("Safra (opcional)", /Soja 2026\/27/);

      expect(within(dialog).queryAllByText(HARVEST_ASKS_APPROVAL)).toHaveLength(on ? 1 : 0);
    },
  );

  it("warns as soon as the dialog opens when the chosen harvest was removed, because none is sent", async () => {
    serveRecords();
    serveTicket(
      ticketWith(
        { stock_status: "reverted", stock_rejection: null, harvest_id: "01960000-0000-7000-8000-0000000000ff", harvest_name: null },
        { status: "approved", version: 6, ...ANA },
      ),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket M-12 no estoque?" });

    expect(within(dialog).getByText(HARVEST_ASKS_APPROVAL)).toBeInTheDocument();
  });

  describe("the balance of an exit", () => {
    const own = aTicketParticipant({ name: null, external_id: null, partner_id: null, partner_name: null, own_stock: true });
    const anExit = (overrides: Parameters<typeof aManualTicket>[0] = {}) =>
      ticketWith(
        {
          direction: "outbound",
          stock_status: "rejected",
          stock_rejection: "awaiting_approval",
          participants: [own],
          ...overrides,
        },
        { status: "waiting", version: 3, ...NOBODY },
      );
    const withoutHarvest = aStockBalance({ harvest_id: null, harvest_name: null, quantity: 2_000_000 });
    const ofTheHarvest = aStockBalance({ harvest_id: safra.id, harvest_name: safra.name, quantity: 20_000_000 });

    function serveBalances(rows: ReturnType<typeof aStockBalance>[]) {
      const asked: Record<string, string>[] = [];
      server.use(
        http.get("/stock-balances", ({ request, response }) => {
          asked.push(Object.fromEntries(new URL(request.url).searchParams));
          return response(200).json(pageOf(rows));
        }),
      );
      return asked;
    }

    async function openApproval() {
      await userEvent.click(await screen.findByRole("button", { name: APPROVE_LABEL }));
      return screen.findByRole("alertdialog", { name: "Aprovar o ticket manual M-12?" });
    }

    it("shows today's and the one after, below zero too, and doesn't hold the approval", async () => {
      serveTicket(anExit());
      const asked = serveBalances([withoutHarvest, aStockBalance({ quantity: 3_000_000 })]);
      renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
      const dialog = await openApproval();

      await waitFor(() => expect(dialog).toHaveTextContent("Saldo hoje, safras começadas até a pesagem5.000 kg"));
      expect(dialog).toHaveTextContent("Depois desta saída−13.000 kg (negativo)");
      expect(within(dialog).getByRole("button", { name: APPROVE_LABEL })).toBeEnabled();
      expect(asked).toEqual([{ product_id: soja.id, company_stock: "true", include_zero: "true", per_page: "100" }]);
    });

    it.each([
      ["the harvest chosen", { harvest_id: safra.id, harvest_name: safra.name }, "20.000 kg", "2.000 kg"],
      ["sem safra", { without_harvest: true }, "2.000 kg", "−16.000 kg (negativo)"],
      [
        "a partner",
        { participants: [aTicketParticipant()], harvest_id: safra.id, harvest_name: safra.name },
        "20.000 kg",
        "2.000 kg",
      ],
      [
        "a product without harvests",
        { product: aTicketProduct({ product_id: soja.id, product_category: "fertilizer" }) },
        "22.000 kg",
        "4.000 kg",
      ],
      [
        "more seed than the company has, which the stock refuses",
        { product: aTicketProduct({ product_id: soja.id, product_category: "seed" }), final_weight_kg: "30000" },
        "22.000 kg",
        "Falta saldo: o estoque vai recusar até a entrada ser lançada.",
      ],
      [
        "more seed than a partner has, who can owe it",
        {
          product: aTicketProduct({ product_id: soja.id, product_category: "seed" }),
          participants: [aTicketParticipant()],
          final_weight_kg: "30000",
        },
        "22.000 kg",
        "−8.000 kg (negativo)",
      ],
    ])("counts only what the exit takes from: %s", async (_case, overrides, today, after) => {
      serveTicket(anExit(overrides));
      const asked = serveBalances([withoutHarvest, ofTheHarvest]);
      renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
      const dialog = await openApproval();

      await waitFor(() => expect(dialog).toHaveTextContent(`Saldo hoje${today}Depois desta saída${after}`));
      expect(asked[0].owner_id).toBe("participants" in overrides ? aTicketParticipant().partner_id : undefined);
    });

    it("leaves out a harvest that began after the weighing, which the stock doesn't take from", async () => {
      const later = aHarvest({ id: "01960000-0000-7000-8000-0000000000f2", name: "Soja 2027/28", starts_on: "2026-12-16", ends_on: "2027-04-30" });
      serveRecords({ harvests: [later, { ...safra, starts_on: "2026-12-15" }] });
      serveTicket(anExit({ second_weighing_at: "2026-12-16T01:00:00Z" }));
      serveBalances([withoutHarvest, ofTheHarvest, aStockBalance({ harvest_id: later.id, quantity: 50_000_000 })]);
      const reader = renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
      const dialog = await openApproval();
      await waitFor(() =>
        expect(dialog).toHaveTextContent("Saldo hoje, safras começadas até a pesagem22.000 kgDepois desta saída4.000 kg"),
      );
      reader.unmount();

      renderPage(<TicketPage id={MANUAL_TICKET_ID} />, {
        membership: restrictedTo("ticket:read", "stock_balance:read", MANUAL_TICKET_APPROVE),
      });
      const withoutHarvests = await openApproval();
      await waitFor(() => expect(withoutHarvests).toHaveTextContent("Saldo hoje, todas as safras72.000 kg"));
    });

    it("asks nothing for an entry, nor for who can't see balances", async () => {
      const asked = serveBalances([withoutHarvest]);
      serveTicket(waiting);
      const entry = renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
      expect(await openApproval()).not.toHaveTextContent("Saldo hoje");
      entry.unmount();

      serveTicket(anExit());
      renderPage(<TicketPage id={MANUAL_TICKET_ID} />, { membership: restrictedTo("ticket:read", MANUAL_TICKET_APPROVE) });
      const dialog = await openApproval();
      expect(dialog).toHaveTextContent("Peso final18.000 kg");
      expect(dialog).not.toHaveTextContent("Saldo hoje");
      expect(asked).toEqual([]);
    });

    it("says that the balance couldn't be read and still lets the person decide", async () => {
      serveTicket(anExit());
      server.use(
        http.get("/stock-balances", ({ response }) =>
          response(500).json(errorBody("internal", "Algo deu errado. Tente novamente.")),
        ),
      );
      renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
      const dialog = await openApproval();

      await waitFor(() => expect(dialog).toHaveTextContent("Saldo hojeNão foi possível ler o saldo agora."));
      expect(dialog).not.toHaveTextContent("Depois desta saída");
      expect(within(dialog).getByRole("button", { name: APPROVE_LABEL })).toBeEnabled();
    });
  });

  it("tells who cannot decide whom to ask", async () => {
    serveTicket(waiting);
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />, {
      membership: restrictedTo("ticket:read", "ticket:update", "manual_ticket:create"),
    });

    expect(await screen.findByText(ASK_APPROVER)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: APPROVE_LABEL })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: REFUSE_LABEL })).not.toBeInTheDocument();
  });
});
