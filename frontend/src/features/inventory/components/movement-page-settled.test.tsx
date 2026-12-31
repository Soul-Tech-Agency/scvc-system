import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aMovement, aMovementLine, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  TITLE_ID,
  aPurchase,
  aSale,
  aTitle,
  aTitleSummary,
} from "../test/finance-factories";
import { renderPage } from "../test/helpers";
import { MovementPage } from "./movement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const purchase = aMovement({ id: "m1", origin_id: "pu1" });
const sale = aMovement({
  id: "m4",
  origin: "manual",
  origin_id: null,
  transfer_purpose: "sale",
  lines: [
    aMovementLine({ line: 1, quantity: -3_000_000 }),
    aMovementLine({ line: 2, owner_id: "pj", owner_name: "João da Silva", quantity: 3_000_000 }),
  ],
});

const PURCHASE_WARNING =
  "A conta a pagar desta compra tem baixa de R$ 109.800,00. Estorne a baixa antes, para a conta sair junto.";

type Finance = { calls: string[] };

function serve(movement = purchase, { settled = true }: { settled?: boolean } = {}): Finance {
  const finance: Finance = { calls: [] };
  const summary = aTitleSummary({ title_has_settlements: settled });
  server.use(
    http.get("/movements/{id}", ({ response }) => response(200).json({ data: movement })),
    http.get("/companies", ({ response }) => response(200).json(pageOf([]))),
    http.get("/purchases/{id}", ({ request, response }) => {
      finance.calls.push(new URL(request.url).pathname);
      return response(200).json({ data: aPurchase(summary) });
    }),
    http.get("/sales", ({ request, response }) => {
      const url = new URL(request.url);
      finance.calls.push(`${url.pathname}?${url.searchParams.toString()}`);
      return response(200).json(pageOf([aSale(summary)], 1));
    }),
    http.get("/titles/{id}", ({ request, response }) => {
      finance.calls.push(new URL(request.url).pathname);
      return response(200).json({ data: aTitle({ settled_amount: 10_980_000 }) });
    }),
  );
  return finance;
}

async function openDialog(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
  return screen.getByRole("alertdialog", { name });
}

describe("MovementPage estorno, the warning about a baixa", () => {
  beforeEach(() => resetNavigation());

  it("reads the conta only when the dialog opens and shows its baixa with the amount and the link", async () => {
    const finance = serve();
    renderPage(<MovementPage id="m1" />);

    await screen.findByRole("button", { name: "Estornar" });
    expect(finance.calls).toEqual([]);

    const dialog = await openDialog("Estornar a compra de Soja?");

    const warning = await within(dialog).findByRole("note");
    expect(warning).toHaveTextContent(PURCHASE_WARNING);
    expect(within(warning).getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(finance.calls).toEqual(["/purchases/pu1", `/titles/${TITLE_ID}`]);
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();
  });

  it("says what goes back to the contract when only an advance was deducted, and doesn't ask for more", async () => {
    const finance = serve();
    server.use(
      http.get("/purchases/{id}", ({ response }) =>
        response(200).json({
          data: aPurchase(
            aTitleSummary({
              title_has_settlements: true,
              title_settled_amount: 2_000_000,
              title_advance_amount: 2_000_000,
            }),
          ),
        }),
      ),
    );
    renderPage(<MovementPage id="m1" />);
    const dialog = await openDialog("Estornar a compra de Soja?");
    expect(await within(dialog).findByRole("note")).toHaveTextContent(
      "R$ 20.000,00 voltam para o adiantamento do contrato.",
    );
    expect(dialog).not.toHaveTextContent("Estorne a baixa antes, para");
    expect(finance.calls).toEqual([]);
  });

  it("opens with an empty polite live region and puts the warning into it when it arrives", async () => {
    serve();
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/purchases/{id}", async ({ response }) => {
        await held;
        return response(200).json({
          data: aPurchase(aTitleSummary({ title_has_settlements: true })),
        });
      }),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    const region = dialog.querySelector('[aria-live="polite"]');
    expect(region).not.toBeNull();
    expect(region).toBeEmptyDOMElement();
    expect(within(dialog).queryByRole("note")).toBeNull();

    release();

    const warning = await within(dialog).findByRole("note");
    expect(warning).toHaveTextContent(PURCHASE_WARNING);
    expect(region).toContainElement(warning);
    expect(dialog.querySelector('[aria-live="polite"]')).toBe(region);
  });

  it("shows no warning when the conta has no baixa", async () => {
    const finance = serve(purchase, { settled: false });
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");

    await waitFor(() => expect(finance.calls).toEqual(["/purchases/pu1"]));
    expect(within(dialog).queryByRole("note")).toBeNull();
    expect(dialog).not.toHaveTextContent("Estorne a baixa antes");
  });

  it("says there is a baixa, with no amount and no link, without title:read", async () => {
    const finance = serve();
    renderPage(<MovementPage id="m1" />, {
      membership: restrictedTo("movement:read", "movement:create", "purchase:read"),
    });

    const dialog = await openDialog("Estornar a compra de Soja?");

    const warning = await within(dialog).findByRole("note");
    expect(warning).toHaveTextContent(
      "A conta a pagar desta compra tem baixa. Estorne a baixa antes, para a conta sair junto.",
    );
    expect(within(warning).queryByRole("link")).toBeNull();
    expect(finance.calls).toEqual(["/purchases/pu1"]);
  });

  it("makes no finance call and draws no warning without the operation's read permission", async () => {
    const finance = serve();
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(200).json({ negative_balances: [], data: { ...purchase, reversed_by_id: "m9" } }),
      ),
    );
    renderPage(<MovementPage id="m1" />, {
      membership: restrictedTo("movement:read", "movement:create", "title:read"),
    });

    const dialog = await openDialog("Estornar a compra de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await screen.findByRole("link", { name: "Ver o estorno" })).toBeInTheDocument();
    expect(finance.calls).toEqual([]);
  });

  it("finds a sale by its movement and speaks of the conta a receber", async () => {
    const finance = serve(sale);
    renderPage(<MovementPage id="m4" />);

    const dialog = await openDialog("Estornar a venda de Soja?");

    const warning = await within(dialog).findByRole("note");
    expect(warning).toHaveTextContent(
      "A conta a receber desta venda tem baixa de R$ 109.800,00. Estorne a baixa antes, para a conta ser estornada junto.",
    );
    expect(within(warning).getByRole("link", { name: "Ver a conta a receber" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    expect(finance.calls[0]).toBe("/sales?movement_id=m4&per_page=1");
  });

  it("leaves the warning out when the finance read fails, and the estorno still works", async () => {
    serve();
    server.use(
      http.get("/purchases/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro inesperado.")),
      ),
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(200).json({ negative_balances: [], data: { ...purchase, reversed_by_id: "m9" } }),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");

    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(within(dialog).queryByRole("note")).toBeNull();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await screen.findByRole("link", { name: "Ver o estorno" })).toBeInTheDocument();
  });
});
