import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMovement, aMovementLine, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage, serveFinanceWithoutSettlements } from "../test/helpers";
import { MovementPage } from "./movement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const purchase = aMovement({ id: "m1" });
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
const inputEntry = aMovement({
  id: "m5",
  kind: "entry",
  origin: "input_purchase",
  origin_id: "ip1",
  transfer_purpose: null,
  lines: [
    aMovementLine({
      product_id: "u1",
      product_name: "Ureia 46%",
      category: "fertilizer",
      subcategory: "urea",
      unit: "kilogram",
      harvest_id: null,
      harvest_name: null,
      quantity: 5_000_000,
      cost: 1_100_000,
    }),
  ],
});

function serveMovement(movement = purchase) {
  server.use(http.get("/movements/{id}", ({ response }) => response(200).json({ data: movement })));
}

async function openDialog(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
  return screen.getByRole("alertdialog", { name });
}

describe("MovementPage estorno", () => {
  beforeEach(() => {
    resetNavigation();
    serveFinanceWithoutSettlements();
  });

  it("asks about a purchase with the stock sentence and the finance sentence, and starts on Cancelar", async () => {
    serveMovement(purchase);
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");

    expect(dialog).toHaveTextContent(
      "O estoque volta ao que era antes. O movimento original continua no histórico e um movimento de estorno é criado.",
    );
    expect(dialog).toHaveTextContent(
      "O financeiro cancela a compra e estorna a conta a pagar dela. Se a conta já tem baixa, o estorno é recusado: estorne antes as baixas da conta.",
    );
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toBeRequired();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();
  });

  it("returns focus to Estornar when the dialog is cancelled", async () => {
    serveMovement(purchase);
    renderPage(<MovementPage id="m1" />);
    const trigger = await screen.findByRole("button", { name: "Estornar" });

    const dialog = await openDialog("Estornar a compra de Soja?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("closes the dialog with Escape and returns focus to Estornar", async () => {
    serveMovement(purchase);
    renderPage(<MovementPage id="m1" />);
    const trigger = await screen.findByRole("button", { name: "Estornar" });

    await openDialog("Estornar a compra de Soja?");
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("asks about a sale with its own sentence and toasts Venda estornada", async () => {
    serveMovement(sale);
    const reversed = aMovement({ ...sale, reversed_by_id: "m9" });
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) => response(200).json({ negative_balances: [], data: reversed })),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<MovementPage id="m4" />);

    expect(await screen.findByText("Objetivo")).toBeInTheDocument();
    const dialog = await openDialog("Estornar a venda de Soja?");
    expect(dialog).toHaveTextContent("O financeiro cancela a venda, e a conta a receber dela fica no histórico como “Estornada”.");
    expect(dialog).toHaveTextContent("a quantidade volta a ficar livre nas fixações");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Venda estornada."));
  });

  it("reverses an entry of a purchase of supplies and toasts the right words", async () => {
    serveMovement(inputEntry);
    const reversed = aMovement({ ...inputEntry, reversed_by_id: "m9" });
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) => response(200).json({ negative_balances: [], data: reversed })),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<MovementPage id="m5" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Entrada de Ureia 46%" })).toBeInTheDocument();
    const dialog = await openDialog("Estornar a compra de insumos?");
    expect(dialog).toHaveTextContent("Todas as entradas desta compra de insumos são estornadas juntas.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Compra de insumos estornada."));
  });

  it("sends the reason of the estorno", async () => {
    serveMovement(purchase);
    let body: string | null = null;
    server.use(
      http.post("/movements/{id}/reverse", async ({ request, response }) => {
        body = await request.text();
        return response(200).json({ negative_balances: [], data: aMovement({ reversed_by_id: "m9" }) });
      }),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(body).toBe(JSON.stringify({ reason: "Lançada por engano" })));
  });

  it("keeps insufficient stock inside the dialog with the explanation, and the page as it was", async () => {
    serveMovement(purchase);
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(422).json(errorBody("insufficient_stock", "Saldo insuficiente.")),
      ),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByText("Saldo insuficiente.")).toBeInTheDocument();
    expect(dialog).toHaveTextContent("O estoque já não tem a quantidade. Por exemplo, o grão comprado já foi vendido.");
    expect(screen.getByRole("alertdialog")).toBe(dialog);
    expect(success).not.toHaveBeenCalled();
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
  });

  it("shows a movement that can not be reversed inside the dialog and reads the movement again as Estornado", async () => {
    let reads = 0;
    server.use(
      http.get("/movements/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: reads === 1 ? purchase : aMovement({ reversed_by_id: "m9" }) });
      }),
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(422).json(errorBody("movement_not_reversible", "Este movimento não pode ser estornado.")),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByText("Este movimento não pode ser estornado.")).toBeInTheDocument();
    await waitFor(() => expect(reads).toBeGreaterThan(1));
    await waitFor(() => expect(screen.getAllByText("Estornado").length).toBeGreaterThan(0));
    expect(screen.getByRole("link", { name: "Ver o estorno", hidden: true })).toHaveAttribute(
      "href",
      "/estoque/movimentos/m9",
    );
  });

  it("shows a conflict as a toast, reads the movement again, and keeps the dialog open", async () => {
    let reads = 0;
    server.use(
      http.get("/movements/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: purchase });
      }),
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(409).json(errorBody("conflict", "Estornado ao mesmo tempo. Tente de novo.")),
      ),
    );
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Estornado ao mesmo tempo. Tente de novo."));
    await waitFor(() => expect(reads).toBeGreaterThan(1));
    expect(screen.getByRole("alertdialog")).toBe(dialog);
  });

  it("shows a missing permission and a record that is gone as toasts", async () => {
    serveMovement(purchase);
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));

    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Registro não encontrado."));
  });

  it("shows Estornando… and disables both buttons while the API works", async () => {
    serveMovement(purchase);
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/movements/{id}/reverse", async ({ response }) => {
        await gate;
        return response(200).json({ negative_balances: [], data: aMovement({ reversed_by_id: "m9" }) });
      }),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a compra de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    const pending = await within(dialog).findByRole("button", { name: "Estornando…" });
    expect(pending).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("alertdialog")).toBe(dialog);
    release();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  });
});

describe("MovementPage states and facts", () => {
  beforeEach(() => resetNavigation());

  it("shows the API's error with a retry", async () => {
    let calls = 0;
    server.use(
      http.get("/movements/{id}", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: purchase });
      }),
    );
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("heading", { level: 1, name: "Transferência de Soja" })).toBeInTheDocument();
  });

  it("shows the forbidden state when the API refuses", async () => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows the forbidden state to a member without movement:read", () => {
    renderPage(<MovementPage id="m1" />, { membership: restrictedTo("product:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("marks a reversed movement and points to its reversal, with no way to fix it again", async () => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(200).json({ data: aMovement({ reversed_by_id: "m9" }) }),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Transferência de Soja" })).toBeInTheDocument();
    expect(screen.getByText("Estornado", { selector: "[data-slot=badge]" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o estorno" })).toHaveAttribute("href", "/estoque/movimentos/m9");
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Como corrigir" })).toBeNull();
  });

  it.each([
    ["entry", "Entrada de Soja"],
    ["exit", "Saída de Soja"],
    ["adjustment", "Ajuste de Soja"],
    ["loss", "Perda de Soja"],
    ["reversal", "Estorno de Soja"],
  ] as const)("titles a %s as %s", async (kind, title) => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(200).json({
          data: aMovement({
            kind,
            origin: kind === "reversal" ? "reversal" : "manual",
            origin_id: kind === "reversal" ? "m1" : null,
            transfer_purpose: null,
            reason: kind === "adjustment" || kind === "loss" ? "Contagem" : null,
            lines: [aMovementLine({ quantity: kind === "entry" ? 1_000_000 : -1_000_000 })],
          }),
        }),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeInTheDocument();
  });

  it("shows the sacas under the kilos of grain and a dash with a hidden reason in Custo", async () => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(200).json({
          data: aMovement({
            kind: "entry",
            origin: "manual",
            origin_id: null,
            transfer_purpose: null,
            lines: [aMovementLine({ quantity: 12_500_000 })],
          }),
        }),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    const row = within(await screen.findByRole("table", { name: "Linhas do movimento" })).getAllByRole("row")[1];
    expect(row).toHaveTextContent("+12.500 kg");
    expect(row).toHaveTextContent("208,33 sc");
    expect(within(row).getByText("não se aplica a grãos")).toBeInTheDocument();
  });

  it("shows a removed partner and Sem safra on the lines", async () => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(200).json({
          data: aMovement({
            kind: "exit",
            origin: "manual",
            origin_id: null,
            transfer_purpose: null,
            lines: [
              aMovementLine({ owner_id: "p9", owner_name: null, harvest_id: null, harvest_name: null, quantity: -1_000_000 }),
            ],
          }),
        }),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    const row = within(await screen.findByRole("table", { name: "Linhas do movimento" })).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Parceiro removido");
    expect(row).toHaveTextContent("Sem safra");
  });

  it("reads a transfer between companies from the destination company's side", async () => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(200).json({
          data: aMovement({
            company_id: "c2",
            origin: "manual",
            origin_id: null,
            transfer_purpose: null,
            lines: [
              aMovementLine({
                line: 1,
                company_id: "c2",
                company_name: "Cerealista Filial",
                product_id: null,
                product_name: null,
                category: null,
                subcategory: null,
                unit: null,
                harvest_id: null,
                harvest_name: null,
                quantity: -5_000_000,
              }),
              aMovementLine({ line: 2, quantity: 5_000_000 }),
            ],
          }),
        }),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Transferência de Soja" })).toBeInTheDocument();
    const rows = within(await screen.findByRole("table", { name: "Linhas do movimento" })).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("Cerealista Filial");
    expect(rows[1]).toHaveTextContent("Produto de outra companhia");
    expect(rows[1]).toHaveTextContent("−5.000 kg");
    expect(rows[2]).toHaveTextContent("Cerealista Boa Safra");
    expect(rows[2]).toHaveTextContent("+5.000 kg");
    expect(screen.queryByText("Objetivo")).toBeNull();
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
  });

  it("names a removed company as Outra companhia", async () => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(200).json({
          data: aMovement({
            origin: "manual",
            origin_id: null,
            transfer_purpose: null,
            lines: [
              aMovementLine({ line: 1, quantity: -5_000_000 }),
              aMovementLine({ line: 2, company_id: "c9", product_id: null, product_name: null, category: null, subcategory: null, unit: null, harvest_id: null, harvest_name: null, quantity: 5_000_000 }),
            ],
          }),
        }),
      ),
    );
    renderPage(<MovementPage id="m1" />);

    const rows = within(await screen.findByRole("table", { name: "Linhas do movimento" })).getAllByRole("row");
    expect(within(rows[2]).getByRole("cell", { name: "Outra companhia" })).toBeInTheDocument();
    expect(rows[2]).toHaveTextContent("Produto de outra companhia");
  });

  it("keeps the harvest of use as plain text without harvest:read", async () => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(200).json({
          data: aMovement({
            kind: "exit",
            origin: "manual",
            origin_id: null,
            transfer_purpose: null,
            used_in_harvest_id: "h1",
            used_in_harvest_name: "Soja 2025/26",
            lines: [
              aMovementLine({
                product_name: "Diesel S10",
                category: "fuel",
                subcategory: "diesel_s10",
                unit: "liter",
                harvest_id: null,
                harvest_name: null,
                quantity: -1_000_000,
                cost: -610_000,
              }),
            ],
          }),
        }),
      ),
    );
    renderPage(<MovementPage id="m1" />, { membership: restrictedTo("movement:read") });

    expect(await screen.findByText("Soja 2025/26")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Soja 2025/26" })).toBeNull();
    expect(screen.queryByRole("link", { name: "Registrar ajuste" })).toBeNull();
    expect(screen.queryByRole("link", { name: "Ver o histórico deste movimento" })).toBeNull();
  });
});
