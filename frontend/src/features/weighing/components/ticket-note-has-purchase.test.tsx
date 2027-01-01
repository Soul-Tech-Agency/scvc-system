import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { anInvoice, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { NOTE_HAS_PURCHASE } from "../lib/ticket-view";
import { TICKET_ID, aTicket } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { TicketCorrectionPage } from "./ticket-correction-page";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const CAUSE =
  "O ticket não entrou porque a nota dele já tinha uma compra de insumos, que dá entrada no estoque. Para ele entrar, desligue a nota (na página da nota, “Mais ações” e “Desligar do ticket”) e depois relance.";
const ASK =
  "O ticket não entrou porque a nota dele já tinha uma compra de insumos, que dá entrada no estoque. Para ele entrar, peça a quem pode editar notas para desligar a nota do ticket e depois relance.";
const REFUSAL =
  "A nota 4821, ligada a este ticket, já tem uma compra de insumos, que dá entrada no estoque. Para o ticket entrar no estoque, desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”).";
const REPOST = "Relançar no estoque";

const note = anInvoice({ id: "n1", direction: "received", number: "4821", issuer_name: "João da Silva" });

function serve(total: number) {
  serveTicket(
    aTicket({
      direction: "inbound",
      stock_status: "rejected",
      stock_rejection: NOTE_HAS_PURCHASE,
      stock_movement_id: null,
    }),
  );
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: total > 0 ? [note] : [], meta: { page: 1, per_page: 1, total } }),
    ),
  );
}

async function openBlock(options?: Parameters<typeof renderPage>[1]) {
  renderPage(<TicketPage id={TICKET_ID} />, options);
  const heading = await screen.findByRole("heading", {
    level: 2,
    name: "Situação no estoque: Recusado pelo estoque",
  });
  return within(heading.closest("[data-slot='alert']") as HTMLElement);
}

beforeEach(() => resetNavigation());

describe("a ticket kept out of the stock by the purchase of its note", () => {
  it("says why and how to leave it, with the note first and the repost second", async () => {
    serve(1);
    const block = await openBlock();

    const link = await block.findByRole("link", { name: "Abrir a nota 4821" });
    expect(link).toHaveAttribute("href", "/fiscal/notas/n1");
    expect(block.getByText(CAUSE)).toBeInTheDocument();
    expect(block.queryByText(/Tente relançar|Código:/)).not.toBeInTheDocument();
    const repost = block.getByRole("button", { name: REPOST });
    expect(link.compareDocumentPosition(repost) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(repost).toHaveAttribute("data-variant", "outline");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has only the repost once the note is untied", async () => {
    serve(0);
    const block = await openBlock();
    await screen.findByText("Nenhuma nota ligada a este ticket.");

    expect(block.queryByRole("link", { name: /^Abrir a nota/ })).not.toBeInTheDocument();
    expect(block.getByRole("button", { name: REPOST })).toHaveAttribute("data-variant", "default");
  });

  it.each([
    ["see notes", []],
    ["edit notes", ["invoice:read"]],
  ])("sends who can't %s to who can, and keeps the repost without prominence", async (_what, permissions) => {
    serve(1);
    const block = await openBlock({ membership: restrictedTo("ticket:read", "ticket:update", ...permissions) });

    expect(block.getByText(ASK)).toBeInTheDocument();
    expect(block.queryByText(/Desligar do ticket/)).not.toBeInTheDocument();
    expect(block.queryByRole("link", { name: /^Abrir a nota/ })).not.toBeInTheDocument();
    expect(block.getByRole("button", { name: REPOST })).toHaveAttribute("data-variant", "outline");
  });

  it("keeps the API's refusal in the repost window", async () => {
    serve(1);
    server.use(
      http.post("/tickets/{id}/repost", ({ response }) => response(422).json(errorBody(NOTE_HAS_PURCHASE, REFUSAL))),
    );
    const block = await openBlock();
    await block.findByRole("link", { name: "Abrir a nota 4821" });
    await userEvent.click(block.getByRole("button", { name: REPOST }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(
      dialog.getByText("O estoque recusou este ticket antes: a nota do ticket já tinha uma compra de insumos, que dá entrada no estoque."),
    ).toBeInTheDocument();

    await userEvent.click(dialog.getByRole("button", { name: REPOST }));

    expect(await dialog.findByRole("alert")).toHaveTextContent(REFUSAL);
    expect(dialog.getByRole("button", { name: REPOST })).toBeDisabled();
  });

  it("doesn't ask for a correction on the correction page", async () => {
    serve(1);
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    expect(await screen.findByText(CAUSE)).toBeInTheDocument();
    expect(screen.queryByText(/Corrija o que estiver errado/)).not.toBeInTheDocument();
  });

  it("keeps the API's refusal of a correction written on the page", async () => {
    serve(1);
    server.use(
      http.patch("/tickets/{id}", ({ response }) => response(422).json(errorBody(NOTE_HAS_PURCHASE, REFUSAL))),
    );
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);
    const code = await screen.findByRole("textbox", { name: "Código do ticket" });
    await userEvent.clear(code);
    await userEvent.type(code, "99999");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo da correção" }), "Código errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(REFUSAL);
    expect(screen.getByRole("textbox", { name: "Código do ticket" })).toHaveValue("99999");
  });
});
