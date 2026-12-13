import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";
import { notify } from "@/lib/notify";

import { aScaleRemoval, aTicket } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

async function scaleBlock() {
  const heading = await screen.findByRole("heading", { level: 2, name: /^Situação na balança:/ });
  const block = heading.closest("[data-slot='alert']");
  if (!(block instanceof HTMLElement)) throw new Error("No scale block");
  return block;
}

describe("TicketPage, the scale block", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
  });

  it("shows a ticket in review with its reasons, the decisions, and the stock held", async () => {
    serveTicket(
      aTicket({
        scale_removal: aScaleRemoval({
          reasons: ["auto_off"],
          links: [],
        }),
      }),
    );
    renderPage(<TicketPage id={aTicket().id} />);

    const block = await scaleBlock();
    expect(block).toHaveTextContent(/Este ticket foi excluído na balança em .*, por Operador Teste\. Nada foi estornado\./);
    expect(within(block).getByText("Estorno automático desligado nesta balança.")).toBeInTheDocument();
    expect(within(block).getByRole("link", { name: "Ligar em Balanças" })).toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Estornar do estoque: ticket 48213" })).toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Manter no sistema: ticket 48213" })).toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Corrigir ticket: ticket 48213" })).toBeInTheDocument();
    expect(within(block).getByRole("link", { name: "Balança: para revisar" })).toHaveAttribute("href", "/balanca/revisao");
    expect(screen.getAllByText("Excluído na balança · para revisar").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Desfazer lançamento" })).not.toBeInTheDocument();
    expect(screen.getByText("Decida a exclusão acima antes de mexer no estoque.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Corrigir" })).toBeDisabled();
    expect(screen.getByText("Use «Manter no sistema» antes de alterar o ticket.")).toBeInTheDocument();
  });

  it("only reads for a member without ticket:update", async () => {
    serveTicket(aTicket({ scale_removal: aScaleRemoval({ reasons: ["backlog"] }) }));
    renderPage(<TicketPage id={aTicket().id} />, { membership: restrictedTo("ticket:read") });

    const block = await scaleBlock();
    expect(within(block).queryByRole("button")).not.toBeInTheDocument();
    expect(within(block).getByText("Peça a quem corrige tickets para decidir.")).toBeInTheDocument();
  });

  it("sets the reason from the block", async () => {
    let ticket = aTicket({ scale_removal: aScaleRemoval({ status: "excluded", outcome: "reversed_by_system", reversed_at: "2026-12-03T13:52:00Z" }) });
    serveTicket(() => ticket);
    const bodies: unknown[] = [];
    server.use(
      http.put("/tickets/{id}/scale-removal/reason", async ({ request, response }) => {
        bodies.push(await request.json());
        ticket = aTicket({
          scale_removal: aScaleRemoval({
            status: "excluded",
            outcome: "reversed_by_system",
            reason: "truck_cancelled",
            reason_set_at: "2026-12-03T14:00:00Z",
            reason_set_by: { kind: "user", user_id: "u1", name: "Ana Souza" },
          }),
        });
        return response(200).json({ data: ticket });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<TicketPage id={ticket.id} />);

    const block = await scaleBlock();
    expect(block).toHaveTextContent(/O sistema estornou o estoque em/);
    expect(within(block).queryByRole("button", { name: /Estornar/ })).not.toBeInTheDocument();
    await userEvent.click(within(block).getByRole("button", { name: "Informar motivo: ticket 48213" }));
    const dialog = await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    expect(within(dialog).queryByRole("button", { name: "Salvar e próximo" })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar motivo" }));
    expect(await within(dialog).findByText("Informe o motivo da exclusão para continuar.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Motivo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Caminhão desistiu ou cancelou" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar motivo" }));

    await waitFor(() => expect(bodies).toEqual([{ reason: "truck_cancelled" }]));
    expect(success).toHaveBeenCalledWith("Motivo salvo.");
    expect(await within(await scaleBlock()).findByText("Motivo da exclusão: Caminhão desistiu ou cancelou")).toBeInTheDocument();
  });

  it("shows a kept ticket without decisions and a ticket that came back", async () => {
    serveTicket(
      aTicket({
        scale_removal: aScaleRemoval({
          status: "kept",
          outcome: "kept",
          reason: "test",
          resolved_at: "2026-12-03T15:00:00Z",
          resolved_by: { user_id: "u1", name: "Ana Souza" },
        }),
      }),
    );
    const { unmount } = renderPage(<TicketPage id={aTicket().id} />);
    const block = await scaleBlock();
    expect(block).toHaveTextContent(/mas Ana Souza o manteve no sistema em/);
    expect(within(block).queryByRole("button", { name: /Manter|Estornar/ })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Corrigir" })).toBeInTheDocument();
    unmount();

    serveTicket(
      aTicket({
        stock_status: "reverted",
        scale_removal: aScaleRemoval({ status: "returned", outcome: "returned", returned_at: "2026-12-04T10:00:00Z" }),
      }),
    );
    renderPage(<TicketPage id={aTicket().id} />);
    const back = await scaleBlock();
    expect(back).toHaveTextContent(/Voltou na balança em .*\. Relance no estoque se estiver certo\./);
    expect(screen.getByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();
  });
});
