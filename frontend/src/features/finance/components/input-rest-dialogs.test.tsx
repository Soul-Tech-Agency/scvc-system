import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { InputPurchase } from "../api/input-purchases";
import { INPUT_PURCHASE_ID, TITLE_ID, anInputPurchase, anInputPurchaseItem, someSettings } from "../test/factories";
import { renderPage, serveInputPurchase, serveSettings } from "../test/helpers";
import { InputPurchasePage } from "./input-purchase-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const RECEIVER = restrictedTo("input_receipt:create");
const CHANGED = "Esta compra mudou desde que você abriu. Atualize e tente de novo.";

const adubo = anInputPurchaseItem({
  line: 1,
  product_id: "01960000-0000-7000-8000-0000000003a1",
  product_name: "Adubo Exemplo",
  product_unit: "kilogram",
  quantity: 1_000_000,
  received_quantity: 800_000,
  missing_quantity: 200_000,
  missing_cost: 40_000,
});
const semente = anInputPurchaseItem({
  line: 2,
  product_id: "01960000-0000-7000-8000-0000000003a2",
  product_name: "Semente Exemplo",
  product_unit: "kilogram",
  quantity: 800_000,
  received_quantity: 0,
  missing_quantity: 800_000,
  missing_cost: 440_000,
});
const closing = {
  id: "closing-1",
  line: 1,
  quantity: 200_000,
  cost: 40_000,
  reason: "O fornecedor não tem mais.",
  closed_by_name: "Maria",
  closed_at: "2027-04-10T13:00:00Z",
};

function waiting(overrides: Partial<InputPurchase> = {}): InputPurchase {
  return anInputPurchase({
    awaits_delivery: true,
    delivery: "partial",
    version: 3,
    items: [adubo, semente],
    receipts: [],
    ...overrides,
  });
}
const closed = (overrides: Partial<InputPurchase> = {}) =>
  waiting({
    version: 4,
    items: [{ ...adubo, missing_quantity: 0, missing_cost: 0, closed_quantity: 200_000 }, semente],
    closings: [closing],
    ...overrides,
  });

function serveAct(path: "/input-purchases/{id}/closings" | "/input-purchases/{id}/closings/{closing_id}/reopen", answer: (attempt: number) => Response) {
  const bodies: unknown[] = [];
  server.use(
    http.post(path, async ({ request, response }) => {
      bodies.push(await request.json());
      return response.untyped(answer(bodies.length));
    }),
  );
  return bodies;
}
const saved = (purchase: InputPurchase) => Response.json({ data: purchase });
const refused = (status: number, code: string, message: string, field?: string) =>
  Response.json(errorBody(code, message, field), { status });

async function openClose() {
  await userEvent.click(await screen.findByRole("button", { name: "Encerrar o que falta" }));
  return screen.findByRole("dialog", { name: "Encerrar o que falta?" });
}
const confirmClose = (dialog: HTMLElement) =>
  userEvent.click(within(dialog).getByRole("button", { name: "Encerrar o que falta" }));

beforeEach(() => {
  resetNavigation();
  serveSettings(someSettings({ input_receipts_active: true }));
  serveInputPurchase(() => waiting());
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
    ),
  );
});

describe("Encerrar o que falta", () => {
  it("asks for an item and a reason, and closes only what was ticked", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveAct("/input-purchases/{id}/closings", () => saved(closed()));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openClose();
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveFocus());
    expect(dialog).toHaveTextContent("Se o fornecedor vai descontar, registre o desconto na conta.");
    expect(within(dialog).getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    const first = within(dialog).getByRole("checkbox", { name: /^Adubo Exemplo Falta 200\skg · R\$\s400,00$/ });
    expect(first).not.toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: /^Semente Exemplo/ })).not.toBeChecked();
    expect(await seriousAxeViolations(dialog)).toEqual([]);

    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "   ");
    await confirmClose(dialog);
    expect(await within(dialog).findByText("Escolha pelo menos um item.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o motivo.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.click(first);
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Motivo" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Acabou.{Enter}Não vem mais.");
    await confirmClose(dialog);
    await waitFor(() => expect(success).toHaveBeenCalledWith("O que faltava foi encerrado."));
    expect(bodies).toEqual([{ version: 3, lines: [1], reason: "Acabou.\nNão vem mais." }]);
    expect(await screen.findByRole("list", { name: "O que não veio de Adubo Exemplo" })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Situação: Registrada" })).toHaveFocus(),
    );
  });

  it("comes ticked with a single item missing, and shows no value to who only receives", async () => {
    serveInputPurchase(() => closed());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership: RECEIVER });
    const dialog = await openClose();
    expect(within(dialog).getAllByRole("checkbox")).toHaveLength(1);
    expect(within(dialog).getByRole("checkbox", { name: /^Semente Exemplo Falta 800\skg$/ })).toBeChecked();
    expect(within(dialog).queryByRole("link")).not.toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("desconto");
    expect(document.body).not.toHaveTextContent("R$");
  });

  it("reads again after a conflict and keeps the reason and what can still be closed", async () => {
    const bodies = serveAct("/input-purchases/{id}/closings", (attempt) =>
      attempt === 1 ? refused(409, "conflict", "O registro mudou.") : saved(closed({ version: 5 })),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openClose();
    for (const box of within(dialog).getAllByRole("checkbox")) await userEvent.click(box);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Não vem mais.");
    await confirmClose(dialog);
    const alert = (await within(dialog).findByText(CHANGED)).closest<HTMLElement>("[role=alert]");
    await waitFor(() => expect(alert).toHaveFocus());
    serveInputPurchase(() => closed());
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(within(dialog).getAllByRole("checkbox")).toHaveLength(1));
    expect(within(dialog).queryByText(CHANGED)).not.toBeInTheDocument();
    await confirmClose(dialog);
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toEqual({ version: 4, lines: [2], reason: "Não vem mais." });
  });

  it.each<[string, Partial<InputPurchase>, string]>([
    [
      "nothing is missing",
      { items: [adubo, semente].map((item) => ({ ...item, missing_quantity: 0, missing_cost: 0 })) },
      "Não falta mais nada nesta compra.",
    ],
    ["the purchase was undone", { status: "canceled", delivery: null }, "Esta compra foi estornada ou desfeita."],
  ])("closes and says why when, read again, %s", async (_, overrides, text) => {
    const info = vi.spyOn(notify, "info");
    info.mockClear();
    serveAct("/input-purchases/{id}/closings", () => refused(409, "conflict", "O registro mudou."));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openClose();
    await userEvent.click(within(dialog).getAllByRole("checkbox")[0]);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Não vem mais.");
    await confirmClose(dialog);
    await within(dialog).findByText(CHANGED);
    serveInputPurchase(() => waiting({ version: 5, ...overrides }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith(text);
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: /^Situação:/ })).toHaveFocus());
  });

  it("puts the server's refusal under its field", async () => {
    serveAct("/input-purchases/{id}/closings", () =>
      refused(422, "invalid", "Não falta nada deste item.", "lines"),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openClose();
    await userEvent.click(within(dialog).getAllByRole("checkbox")[0]);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Não vem mais.");
    await confirmClose(dialog);
    expect(await within(dialog).findByText("Não falta nada deste item.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue("Não vem mais.");
  });
});

describe("Reabrir o que falta", () => {
  const openReopen = async () => {
    await userEvent.click(await screen.findByRole("button", { name: "Reabrir o que falta de Adubo Exemplo" }));
    return screen.findByRole("alertdialog", { name: "Reabrir o que falta de Adubo Exemplo?" });
  };
  const confirm = (dialog: HTMLElement) =>
    userEvent.click(within(dialog).getByRole("button", { name: "Reabrir o que falta" }));

  it("sends the reason, keeps the closing in the list, and goes back to the status", async () => {
    const success = vi.spyOn(notify, "success");
    const reopened = { at: "2027-04-11T13:00:00Z", by_name: "João", reason: "Chegou depois." };
    const bodies = serveAct("/input-purchases/{id}/closings/{closing_id}/reopen", () =>
      saved(waiting({ version: 5, closings: [{ ...closing, reopened }] })),
    );
    serveInputPurchase(() => closed());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText(/^O que faltava deste item foi encerrado em 10\/04\/2027\./)).toBeInTheDocument();
    const dialog = await openReopen();
    expect(dialog).toHaveTextContent(
      "200 kg volta para “Falta receber”, com o custo de R$ 400,00. O encerramento continua no histórico como “Estornado”.",
    );
    await confirm(dialog);
    expect(await within(dialog).findByText("Informe o motivo do estorno.")).toBeInTheDocument();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Chegou depois.");
    await confirm(dialog);
    await waitFor(() => expect(success).toHaveBeenCalledWith("Item reaberto."));
    expect(bodies).toEqual([{ version: 4, reason: "Chegou depois." }]);
    expect(await screen.findByText(/^Estornado por João em 11\/04\/2027/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Reabrir/ })).not.toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Situação: Registrada" })).toHaveFocus(),
    );
  });

  it("reads again after a conflict, keeps the reason, and sends the new version", async () => {
    let version = 4;
    const bodies = serveAct("/input-purchases/{id}/closings/{closing_id}/reopen", () => {
      version = 6;
      return refused(409, "conflict", "O registro mudou.");
    });
    serveInputPurchase(() => closed({ version }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openReopen();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Chegou depois.");
    await confirm(dialog);
    expect(await within(dialog).findByText(CHANGED)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(async () => {
      await confirm(dialog);
      expect(bodies.at(-1)).toEqual({ version: 6, reason: "Chegou depois." });
    });
  });

  it("closes and says so when, read again, somebody already reopened it", async () => {
    const info = vi.spyOn(notify, "info");
    info.mockClear();
    const reopened = { at: "2027-04-11T13:00:00Z", by_name: "João", reason: "Chegou depois." };
    serveAct("/input-purchases/{id}/closings/{closing_id}/reopen", () =>
      refused(409, "conflict", "O registro mudou."),
    );
    serveInputPurchase(() => closed());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openReopen();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Chegou depois.");
    await confirm(dialog);
    await within(dialog).findByText(CHANGED);
    serveInputPurchase(() => waiting({ version: 5, closings: [{ ...closing, reopened }] }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith("Este item já tinha sido reaberto.");
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: /^Situação:/ })).toHaveFocus());
  });
});

describe("Who can close and reopen", () => {
  it.each<[string, Partial<InputPurchase>, ReturnType<typeof restrictedTo> | undefined]>([
    ["without the permission", {}, restrictedTo("input_purchase:read")],
    ["on a canceled purchase", { status: "canceled", delivery: null }, undefined],
  ])("has no button %s", async (_, overrides, membership) => {
    serveInputPurchase(() => closed(overrides));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership });
    const list = await screen.findByRole("list", { name: "O que não veio de Adubo Exemplo" });
    expect(list).not.toHaveTextContent("reabra antes");
    expect(screen.queryByRole("button", { name: /^(Encerrar|Reabrir) o que falta/ })).not.toBeInTheDocument();
  });
});
