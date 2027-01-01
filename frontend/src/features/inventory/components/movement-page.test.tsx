import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMovement, aMovementLine, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { MovementPage } from "./movement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const purchase = aMovement({ id: "m1" });
const dieselExit = aMovement({
  id: "m2",
  kind: "exit",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  counterparty_id: "p5",
  counterparty_name: "Posto Bom Jesus",
  used_in_harvest_id: "h1",
  used_in_harvest_name: "Soja 2025/26",
  reason: "Abastecimento da colheitadeira",
  lines: [
    aMovementLine({
      product_name: "Diesel S10",
      category: "fuel",
      subcategory: "diesel_s10",
      unit: "liter",
      harvest_id: null,
      harvest_name: null,
      quantity: -1_200_000,
      cost: -732_000,
    }),
  ],
});

function serveMovement(movement = purchase) {
  server.use(http.get("/movements/{id}", ({ response }) => response(200).json({ data: movement })));
}

describe("MovementPage", () => {
  beforeEach(() => resetNavigation());

  it("shows an exit of a supply with its facts and its line", async () => {
    serveMovement(dieselExit);
    renderPage(<MovementPage id="m2" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Saída de Diesel S10" })).toBeInTheDocument();
    expect(screen.getByText("Saída", { selector: "[data-slot=badge]" })).toBeInTheDocument();
    expect(screen.getByText("Aconteceu em").nextSibling).toHaveTextContent("14/10/2026 14:30");
    expect(screen.getByText("Registrado em").nextSibling).toHaveTextContent("14/10/2026 14:32");
    expect(screen.getByText("Origem").nextSibling).toHaveTextContent("Manual");
    expect(screen.getByText("Comprador").nextSibling).toHaveTextContent("Posto Bom Jesus");
    expect(screen.getByRole("link", { name: "Soja 2025/26" })).toHaveAttribute("href", "/estoque/safras/h1/custos");
    expect(screen.getByText("Motivo").nextSibling).toHaveTextContent("Abastecimento da colheitadeira");
    const table = screen.getByRole("table", { name: "Linhas do movimento" });
    const row = within(table).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Estoque da companhia");
    expect(row).toHaveTextContent("−1.200 L");
    expect(row).toHaveTextContent("R$ 7.320,00");
    expect(row).not.toHaveTextContent("−R$");
    expect(screen.getByRole("button", { name: "Estornar" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Se este movimento foi registrado por engano, você pode estornar. O estoque volta ao que era, o custo sai da safra Soja 2025/26 e o movimento original continua no histórico.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar ajuste" })).toBeNull();
    expect(screen.getByRole("link", { name: "Ver o histórico deste movimento" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes?entidade=movement&registro=m2",
    );
  });

  it("offers no estorno for a manual entry and points to an adjustment", async () => {
    serveMovement({ ...dieselExit, kind: "entry", used_in_harvest_id: null, used_in_harvest_name: null });
    renderPage(<MovementPage id="m2" />);

    expect(await screen.findByRole("heading", { level: 1 })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    expect(screen.getByText(/Este movimento não pode ser estornado/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar ajuste" })).toHaveAttribute(
      "href",
      "/estoque/movimentos/novo?tipo=adjustment",
    );
  });

  it("reverses a purchase transfer and shows the new state", async () => {
    serveMovement(purchase);
    const reversed = aMovement({ id: "m1", reversed_by_id: "m9" });
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) => response(200).json({ negative_balances: [], data: reversed })),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Transferência de Soja" })).toBeInTheDocument();
    expect(screen.getByText("Objetivo").nextSibling).toHaveTextContent("Compra");
    expect(screen.getByText(/você pode estornar/)).toBeInTheDocument();
    const rows = within(screen.getByRole("table", { name: "Linhas do movimento" })).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("João da Silva");
    expect(rows[1]).toHaveTextContent("−12.000 kg");
    expect(rows[1]).toHaveTextContent("200,00 sc");
    expect(rows[2]).toHaveTextContent("+12.000 kg");

    server.use(http.get("/movements/{id}", ({ response }) => response(200).json({ data: reversed })));
    await userEvent.click(screen.getByRole("button", { name: "Estornar" }));
    const dialog = screen.getByRole("alertdialog", { name: "Estornar a compra de Soja?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(success).toHaveBeenCalledWith("Compra estornada.");
    expect(await screen.findByText("Estornado")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o estorno" })).toHaveAttribute("href", "/estoque/movimentos/m9");
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Como corrigir" })).toBeNull();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Transferência de Soja" })).toHaveFocus(),
    );
  });

  it("hides Estornar from who may not create movements", async () => {
    serveMovement(purchase);
    renderPage(<MovementPage id="m1" />, { membership: restrictedTo("movement:read") });

    await screen.findByRole("heading", { level: 1, name: "Transferência de Soja" });
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    expect(screen.getByText(/^Quem pode registrar movimentos pode estornar este movimento\./)).toBeInTheDocument();
    expect(screen.queryByText(/você pode estornar/)).toBeNull();
    expect(screen.queryByRole("link", { name: "Ver o histórico deste movimento" })).toBeNull();
  });

  it("links a reversal to its original and a ticket's movement to its ticket", async () => {
    serveMovement(
      aMovement({ id: "m9", kind: "reversal", origin: "reversal", origin_id: "m1", transfer_purpose: "purchase" }),
    );
    const { unmount } = renderPage(<MovementPage id="m9" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Estorno de Soja" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o movimento original" })).toHaveAttribute(
      "href",
      "/estoque/movimentos/m1",
    );
    unmount();

    serveMovement(
      aMovement({ id: "m3", kind: "entry", origin: "ticket", origin_id: "t1", transfer_purpose: null, lines: [aMovementLine()] }),
    );
    renderPage(<MovementPage id="m3" />);
    expect(
      await screen.findByText("Este movimento veio de um ticket. Para desfazer, desfaça o lançamento no ticket."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o ticket" })).toHaveAttribute("href", "/balanca/tickets/t1");
  });

  it("sends the residue of a load's cleaning to its ticket and offers no estorno", async () => {
    serveMovement(
      aMovement({
        id: "m5",
        kind: "entry",
        origin: "ticket_residue",
        origin_id: "t1",
        transfer_purpose: null,
        lines: [
          aMovementLine({
            product_name: "Resíduo de Soja",
            category: "animal_feed",
            subcategory: "soybean_meal",
            harvest_id: null,
            harvest_name: null,
          }),
        ],
      }),
    );
    renderPage(<MovementPage id="m5" />);

    expect(await screen.findByText(/desfaça o lançamento no ticket/)).toBeInTheDocument();
    for (const name of ["Resíduo da limpeza", "Ver o ticket"]) {
      expect(screen.getByRole("link", { name })).toHaveAttribute("href", "/balanca/tickets/t1");
    }
    expect(screen.queryByRole("button", { name: /Estornar/ })).not.toBeInTheDocument();
  });

  it("explains that a harvest closing adjustment is fixed with another adjustment", async () => {
    serveMovement(
      aMovement({ id: "m4", kind: "adjustment", origin: "harvest_closing", origin_id: "f1", transfer_purpose: null }),
    );
    renderPage(<MovementPage id="m4" />);

    expect(
      await screen.findByText(
        "Este ajuste vem do fechamento da safra e não pode ser estornado. Se estiver errado, registre outro ajuste.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o fechamento" })).toHaveAttribute(
      "href",
      "/comercial/fechamentos-de-safra/f1",
    );
    expect(screen.getByRole("link", { name: "Registrar ajuste" })).toHaveAttribute(
      "href",
      "/estoque/movimentos/novo?tipo=adjustment",
    );
  });

  it("explains that a correction is undone with another one", async () => {
    serveMovement(aMovement({ transfer_purpose: "correction", origin: "manual", origin_id: null }));
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByText("Uma correção se desfaz com outra correção.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar outra correção" })).toHaveAttribute(
      "href",
      "/estoque/movimentos/novo?tipo=transfer",
    );
  });

  it("names the companies of a transfer between companies", async () => {
    serveMovement(
      aMovement({
        origin: "manual",
        origin_id: null,
        transfer_purpose: null,
        lines: [
          aMovementLine({ line: 1, quantity: -5_000_000 }),
          aMovementLine({ line: 2, company_id: "c2", company_name: "Cerealista Filial", product_id: null, product_name: null, category: null, subcategory: null, unit: null, harvest_id: null, harvest_name: null, quantity: 5_000_000 }),
        ],
      }),
    );
    renderPage(<MovementPage id="m1" />);

    const table = await screen.findByRole("table", { name: "Linhas do movimento" });
    const rows = within(table).getAllByRole("row");
    expect(rows[0]).toHaveTextContent("Companhia");
    expect(rows[1]).toHaveTextContent("Cerealista Boa Safra");
    expect(rows[2]).toHaveTextContent("Cerealista Filial");
    expect(rows[2]).toHaveTextContent("Produto de outra companhia");
    expect(rows[2]).toHaveTextContent("+5.000 kg");
    expect(screen.queryByText("Objetivo")).toBeNull();
  });

  it("shows the not-found state", async () => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<MovementPage id="x" />);

    expect(await screen.findByRole("link", { name: "Voltar para movimentos" })).toHaveAttribute(
      "href",
      "/estoque/movimentos",
    );
  });

  it("shows each line as a block on a phone", async () => {
    setViewportWidth(360);
    serveMovement(dieselExit);
    renderPage(<MovementPage id="m2" />);

    const list = await screen.findByRole("list", { name: "Linhas do movimento" });
    expect(within(list).getByRole("heading", { level: 3, name: "Diesel S10" })).toBeInTheDocument();
    expect(list).toHaveTextContent("−1.200 L");
  });
});
