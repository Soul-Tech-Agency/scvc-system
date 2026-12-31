import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { LOST_ANSWER_MESSAGE } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { InputPurchase } from "../api/input-purchases";
import { INPUT_PURCHASE_ID, anInputPurchase, anInputPurchaseItem, someSettings } from "../test/factories";
import { renderPage, serveInputPurchase, serveSettings } from "../test/helpers";
import { InputPurchasePage } from "./input-purchase-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const RECEIVER = restrictedTo("input_receipt:create");
const ADUBO = "Chegou agora, Adubo Exemplo";
const OLEO = "Chegou agora, Óleo Exemplo";

const adubo = anInputPurchaseItem({
  line: 1,
  product_id: "01960000-0000-7000-8000-0000000003a1",
  product_name: "Adubo Exemplo",
  product_unit: "kilogram",
  quantity: 3_000_000,
  received_quantity: 1_000_000,
  missing_quantity: 2_000_000,
});
const oleo = anInputPurchaseItem({
  line: 2,
  product_id: "01960000-0000-7000-8000-0000000003a2",
  product_name: "Óleo Exemplo",
  quantity: 20_000,
  received_quantity: 0,
  missing_quantity: 20_000,
});

function waiting(overrides: Partial<InputPurchase> = {}): InputPurchase {
  return anInputPurchase({
    awaits_delivery: true,
    delivery: "partial",
    version: 3,
    items: [adubo, oleo],
    receipts: [
      {
        id: "receipt-1",
        received_on: "2026-11-05",
        received_by_name: "Maria",
        created_at: "2026-11-05T13:00:00Z",
        excess_reason: null,
        items: [{ line: 1, quantity: 1_000_000, excess: 0, cost: null }],
      },
    ],
    ...overrides,
  });
}

type Sent = { key: string | null; body: unknown };

function serveReceive(answer: (attempt: number) => Response) {
  const sent: Sent[] = [];
  server.use(
    http.post("/input-purchases/{id}/receipts", async ({ request, response }) => {
      sent.push({ key: request.headers.get("Idempotency-Key"), body: await request.json() });
      return response.untyped(answer(sent.length));
    }),
  );
  return sent;
}

const saved = (status = 201) => Response.json({ data: waiting({ version: 4 }) }, { status });
const refusedWith = (status: number, code: string, message: string, field?: string) =>
  Response.json(errorBody(code, message, field), { status });

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: "Receber" }));
  return screen.findByRole("dialog", { name: "Receber" });
}

const field = (dialog: HTMLElement, name: string) => within(dialog).getByRole("textbox", { name });
const submit = (dialog: HTMLElement) =>
  userEvent.click(within(dialog).getByRole("button", { name: "Registrar recebimento" }));

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  serveSettings(someSettings({ input_receipts_active: true }));
  serveInputPurchase(() => waiting());
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
    ),
  );
});

describe("Receber", () => {
  it("fills what is missing, sends it with the purchase's version, and goes back to the status", async () => {
    const success = vi.spyOn(notify, "success");
    const sent = serveReceive(() => saved());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership: RECEIVER });
    const dialog = await openDialog();
    const item = within(dialog).getByRole("group", { name: "Adubo Exemplo" });
    expect(item).toHaveTextContent("Comprado 3.000 kg · Recebido 1.000 kg");
    expect(item).toHaveTextContent("Já recebido: 05/11/2026 · 1.000 kg · Maria");
    expect(field(dialog, ADUBO)).toHaveAccessibleDescription(/^Falta 2\.000\skg$/);
    expect(field(dialog, ADUBO)).toHaveValue("");
    expect(dialog).not.toHaveTextContent("R$");
    expect(await seriousAxeViolations(dialog)).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Chegou tudo o que falta" }));
    expect(within(dialog).getByText("Quantidades preenchidas.")).toBeInTheDocument();
    expect(field(dialog, OLEO)).toHaveValue("20");
    await submit(dialog);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Recebimento registrado."));
    expect(sent).toHaveLength(1);
    expect(sent[0].key).toMatch(/^[0-9a-f-]{36}$/);
    expect(sent[0].body).toEqual({
      version: 3,
      received_on: todayInBrasilia(),
      items: [
        { line: 1, quantity: 2_000_000 },
        { line: 2, quantity: 20_000 },
      ],
    });
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Situação: Registrada" })).toHaveFocus(),
    );
  });

  it("asks for one quantity at least, and doesn't send what was left empty", async () => {
    const sent = serveReceive(() => saved());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    await submit(dialog);
    expect(await within(dialog).findByText("Informe a quantidade de pelo menos um item.")).toBeInTheDocument();
    await userEvent.type(field(dialog, OLEO), "0");
    expect(await within(dialog).findByText("A quantidade deve ser maior que zero.")).toBeInTheDocument();
    expect(within(dialog).queryByText("Informe a quantidade de pelo menos um item.")).not.toBeInTheDocument();
    await userEvent.clear(field(dialog, OLEO));
    await userEvent.type(field(dialog, OLEO), "12,5");
    await submit(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ items: [{ line: 2, quantity: 12_500 }] });
  });

  it("warns of what came beyond before saving, and asks why", async () => {
    const sent = serveReceive(() => saved());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    expect(within(dialog).queryByRole("textbox", { name: "Motivo" })).not.toBeInTheDocument();
    await userEvent.type(field(dialog, ADUBO), "2050");
    await userEvent.tab();
    expect(await within(dialog).findByText(/^A mais do que foi comprado/)).toHaveTextContent(
      "A mais do que foi comprado: 50 kg. Entra no estoque sem custo, porque não foi cobrado. Se a quantidade da compra foi digitada errada, estorne a compra e registre de novo.",
    );
    await submit(dialog);
    expect(await within(dialog).findByText("Informe o motivo do que veio a mais.")).toBeInTheDocument();
    expect(sent).toHaveLength(0);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Um saco a mais.");
    await submit(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({
      excess_reason: "Um saco a mais.",
      items: [{ line: 1, quantity: 2_050_000 }],
    });
  });

  it("sends the same key and version again after a lost answer", async () => {
    const info = vi.spyOn(notify, "info");
    const sent = serveReceive((attempt) => (attempt === 1 ? HttpResponse.error() : saved(200)));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    await userEvent.type(field(dialog, OLEO), "20");
    await submit(dialog);
    expect(await within(dialog).findByText(LOST_ANSWER_MESSAGE)).toBeInTheDocument();
    serveInputPurchase(() => waiting({ version: 4 }));
    await submit(dialog);
    await waitFor(() =>
      expect(info).toHaveBeenCalledWith("Este registro já tinha sido salvo. Nada foi duplicado."),
    );
    expect(sent[1]).toEqual(sent[0]);
    expect(sent[1].body).toMatchObject({ version: 3 });
  });

  it("reads again after a conflict, keeps what was typed, and counts what is missing anew", async () => {
    const sent = serveReceive((attempt) =>
      attempt === 1 ? refusedWith(409, "conflict", "O registro foi alterado.") : saved(),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    await userEvent.type(field(dialog, OLEO), "20");
    await submit(dialog);
    expect(
      await within(dialog).findByText("Esta compra mudou desde que você abriu. Atualize e tente de novo."),
    ).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveFocus());
    serveInputPurchase(() =>
      waiting({ version: 4, items: [adubo, { ...oleo, received_quantity: 5_000, missing_quantity: 15_000 }] }),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(await within(dialog).findByText(/^A mais do que foi comprado: 5\sL\./)).toBeInTheDocument();
    expect(field(dialog, OLEO)).toHaveValue("20");
    await userEvent.clear(field(dialog, OLEO));
    await userEvent.type(field(dialog, OLEO), "15");
    await submit(dialog);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1].body).toMatchObject({ version: 4, items: [{ line: 2, quantity: 15_000 }] });
    expect(sent[1].key).not.toBe(sent[0].key);
  });

  it("closes when the purchase can't be received any more", async () => {
    serveReceive(() => refusedWith(422, "input_purchase_not_waiting", "Esta compra foi estornada."));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    await userEvent.type(field(dialog, OLEO), "20");
    await submit(dialog);
    expect(await within(dialog).findByText("Esta compra foi estornada.")).toBeInTheDocument();
    serveInputPurchase(() => waiting({ status: "canceled", delivery: null, version: 4 }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Cancelada" })).toBeInTheDocument();
  });

  it.each([
    ["period_closed", "O mês 11/2026 está fechado.", undefined, "Data do recebimento"],
    ["invalid", "A data não pode ser no futuro.", "received_on", "Data do recebimento"],
    ["invalid", "Um item do recebimento não existe nesta compra.", "items", ADUBO],
  ])("shows %s under its field: %s", async (code, message, errorField, name) => {
    serveReceive(() => refusedWith(422, code, message, errorField));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    await userEvent.type(field(dialog, OLEO), "20");
    await submit(dialog);
    await waitFor(() => expect(field(dialog, name)).toHaveAccessibleDescription(expect.stringContaining(message)));
    expect(field(dialog, OLEO)).toHaveValue("20");
  });

  it("warns of a date before the purchase and refuses a future one", async () => {
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    const date = field(dialog, "Data do recebimento");
    await userEvent.clear(date);
    await userEvent.type(date, "01/10/2026");
    expect(await within(dialog).findByText("A data é antes da compra (14/10/2026). Confira.")).toBeInTheDocument();
    await userEvent.clear(date);
    await userEvent.type(date, "01/01/2099");
    await submit(dialog);
    expect(await within(dialog).findByText("A data não pode ser no futuro.")).toBeInTheDocument();
    expect(within(dialog).queryByText(/^A data é antes da compra/)).not.toBeInTheDocument();
  });

  it("goes to the next field on Enter and never sends a half-typed load", async () => {
    const sent = serveReceive(() => saved());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    await userEvent.type(field(dialog, ADUBO), "100{Enter}");
    expect(field(dialog, OLEO)).toHaveFocus();
    expect(sent).toHaveLength(0);
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
  });

  it("explains a closed item, without a field for it, until it is reopened", async () => {
    const closing = {
      id: "closing-1",
      line: 2,
      quantity: 20_000,
      cost: null,
      reason: "Não vem mais.",
      closed_by_name: "Maria",
      closed_at: "2026-11-10T13:00:00Z",
    };
    serveInputPurchase(() => waiting({ closings: [closing] }));
    const { unmount } = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    let dialog = await openDialog();
    expect(
      within(dialog).getByText(
        "O que faltava deste item foi encerrado em 10/11/2026. Se ele chegou, reabra antes, para entrar com o custo.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).queryByRole("textbox", { name: OLEO })).not.toBeInTheDocument();
    unmount();

    const reopened = { at: "2026-11-11T13:00:00Z", by_name: "Maria", reason: "Chegou." };
    serveInputPurchase(() => waiting({ closings: [{ ...closing, reopened }] }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    dialog = await openDialog();
    expect(field(dialog, OLEO)).toBeInTheDocument();
  });
});

describe("The button Receber", () => {
  it.each<[string, Partial<InputPurchase>, ReturnType<typeof restrictedTo> | undefined]>([
    ["without the permission", {}, restrictedTo("input_purchase:read")],
    ["on a purchase that entered at its register", { awaits_delivery: false }, undefined],
    ["on a canceled purchase", { status: "canceled", delivery: null }, undefined],
    [
      "while the undo of the purchase isn't finished",
      { undone: { at: "2026-11-11T13:00:00Z", by_name: "Maria", reason: "Nota errada." } },
      undefined,
    ],
  ])("isn't there %s", async (_, overrides, membership) => {
    serveInputPurchase(() => waiting(overrides));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership });
    expect(await screen.findByRole("heading", { level: 2, name: /^Situação:/ })).toBeInTheDocument();
    if (overrides.awaits_delivery !== false) await screen.findByRole("region", { name: "Entrega" });
    expect(screen.queryByRole("button", { name: "Receber" })).not.toBeInTheDocument();
  });

  it("is there with the switch turned off again", async () => {
    serveSettings(someSettings({ input_receipts_active: false }));
    serveInputPurchase(() => waiting());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByRole("button", { name: "Receber" })).toBeInTheDocument();
  });

  it("stays when nothing is missing, and shows a removed product without a link", async () => {
    serveInputPurchase(() =>
      waiting({ delivery: "received", items: [{ ...adubo, missing_quantity: 0, product_removed: true }, oleo] }),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByRole("button", { name: "Receber" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Adubo Exemplo" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Óleo Exemplo" })).toBeInTheDocument();
  });
});
