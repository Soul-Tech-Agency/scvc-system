import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Button } from "@/components/ui/button";
import { companyKeys } from "@/lib/account/keys";
import { notify } from "@/lib/notify";
import { aMovement, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { CoverEntryDialog } from "./cover-entry-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const REMAINING = 24_414_130;
const TITLE = "Lançar entrada de Milho";
const EXCEEDS =
  "A entrada de 500,00 sc passa do que falta cobrir do saldo negativo de Milho na safra Milho safrinha 2026: 406,90 sc. Lance no máximo 406,90 sc.";
const EXCEEDS_WITHOUT_NUMBERS =
  "A entrada de 406,90 sc passa do que falta cobrir do saldo negativo de Milho na safra Milho safrinha 2026.";
const SETTLED =
  "O saldo negativo de Milho na safra Milho safrinha 2026 já foi coberto. Não há mais entrada a lançar por este fechamento.";

type Sent = Record<string, unknown>;

function serveCover(answer: (body: Sent) => Response | null = () => null) {
  const sent: Sent[] = [];
  server.use(
    http.post("/movements", async ({ request, response }) => {
      const body = (await request.json()) as Sent;
      sent.push(body);
      return answer(body) ?? response(201).json({ negative_balances: [], data: aMovement({ id: "adj1" }) });
    }),
  );
  return sent;
}

function refuse(code: string, message: string, field: string, status = 422) {
  return () => Response.json(errorBody(code, message, field), { status });
}

function Harness({
  initial = REMAINING,
  refreshed = REMAINING,
  onRefresh,
}: {
  initial?: number;
  refreshed?: number;
  onRefresh?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [remaining, setRemaining] = useState(initial);
  return (
    <>
      <Button type="button" onClick={() => setOpen(true)}>
        Lançar entrada
      </Button>
      <CoverEntryDialog
        open={open}
        onOpenChange={setOpen}
        closingId="cl1"
        productId="m1"
        productName="Milho"
        harvestId="hm"
        harvestName="Milho safrinha 2026"
        remaining={remaining}
        onRefresh={() => {
          setRemaining(refreshed);
          onRefresh?.();
        }}
      />
    </>
  );
}

async function openDialog() {
  await userEvent.click(screen.getByRole("button", { name: "Lançar entrada" }));
  return screen.findByRole("dialog", { name: TITLE });
}

function quantity(dialog: HTMLElement) {
  return within(dialog).getByRole("textbox", { name: "Quantidade (kg)" });
}

async function typeQuantity(dialog: HTMLElement, text: string) {
  await userEvent.clear(quantity(dialog));
  await userEvent.type(quantity(dialog), text);
}

function submit(dialog: HTMLElement) {
  return userEvent.click(within(dialog).getByRole("button", { name: "Lançar entrada" }));
}

describe("CoverEntryDialog — the missing entry into a closed harvest, capped (#145 AC-23, ADR 0052 A7)", () => {
  beforeEach(() => resetNavigation());

  it("prefills what is left to cover, posts the capped increase adjustment, and toasts that it was covered", async () => {
    const sent = serveCover();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const onRefresh = vi.fn();
    renderPage(<Harness onRefresh={onRefresh} />);

    const dialog = await openDialog();
    expect(dialog).toHaveAccessibleDescription(
      expect.stringContaining("Safra Milho safrinha 2026. Entrada no estoque da companhia."),
    );
    expect(within(dialog).getByText(/Falta cobrir 24\.414,13\s+kg \(406,90\s+sc\)\./)).toBeInTheDocument();
    expect(within(dialog).getByText(/= 406,90\s+sc\. Pode lançar até 24\.414,13\s+kg\./)).toBeInTheDocument();
    await waitFor(() => expect(quantity(dialog)).toHaveFocus());
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue(
      "Entrada que faltou na safra Milho safrinha 2026",
    );
    expect(within(dialog).getByText("47/200")).toBeInTheDocument();

    await submit(dialog);

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent).toEqual([
      {
        kind: "adjustment",
        direction: "increase",
        reason: "Entrada que faltou na safra Milho safrinha 2026",
        lines: [{ product_id: "m1", owner_id: null, harvest_id: "hm", quantity: REMAINING }],
        covers_closing_id: "cl1",
      },
    ]);
    expect(success).toHaveBeenCalledWith(
      "Entrada lançada. O saldo negativo foi coberto.",
      expect.objectContaining({ action: expect.objectContaining({ label: "Ver o ajuste" }) }),
    );
    expect(screen.getByRole("status")).toHaveTextContent("Entrada lançada. O saldo negativo foi coberto.");
    expect(onRefresh).toHaveBeenCalled();
  });

  it("says what is still left after a partial entry", async () => {
    serveCover();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<Harness />);

    const dialog = await openDialog();
    await typeQuantity(dialog, "12000");
    await submit(dialog);

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Entrada lançada. Falta cobrir 206,90 sc.", expect.anything()),
    );
  });

  it("blocks a quantity above the cap before sending, with the API's text", async () => {
    const sent = serveCover();
    renderPage(<Harness />);

    const dialog = await openDialog();
    await typeQuantity(dialog, "30000");
    await submit(dialog);

    expect(await within(dialog).findByText(EXCEEDS)).toBeInTheDocument();
    expect(quantity(dialog)).toHaveAttribute("aria-invalid", "true");
    expect(sent).toHaveLength(0);

    await userEvent.click(within(dialog).getByRole("button", { name: "Usar o que falta" }));
    await waitFor(() => expect(within(dialog).queryByText(EXCEEDS)).toBeNull());
  });

  it("prefills and posts a remaining with gram precision exactly", async () => {
    const sent = serveCover();
    renderPage(<Harness initial={24_414_001} />);

    const dialog = await openDialog();
    expect(within(dialog).getByText(/Pode lançar até 24\.414,001\s+kg\./)).toBeInTheDocument();
    await userEvent.clear(quantity(dialog));
    await userEvent.click(within(dialog).getByRole("button", { name: "Usar o que falta" }));
    await submit(dialog);

    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ lines: [{ quantity: 24_414_001 }] });
  });

  it("writes a leftover under 0,005 sc in kg", async () => {
    serveCover();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<Harness />);

    const dialog = await openDialog();
    await typeQuantity(dialog, "24414");
    await submit(dialog);

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Entrada lançada. Falta cobrir 0,13\u00a0kg.", expect.anything()),
    );
  });

  it("clears the refusal and resets the fields when the dialog opens again", async () => {
    serveCover(refuse("negative_cover_not_chosen", "Este fechamento não tem saldo negativo de Milho para cobrir com entrada.", "covers_closing_id"));
    renderPage(<Harness />);

    let dialog = await openDialog();
    await typeQuantity(dialog, "100");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), " extra");
    await submit(dialog);
    await within(dialog).findByRole("alert");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    dialog = await openDialog();
    expect(within(dialog).queryByRole("alert")).toBeNull();
    await waitFor(() => expect(within(dialog).getByText(/= 406,90\s+sc\./)).toBeInTheDocument());
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue(
      "Entrada que faltou na safra Milho safrinha 2026",
    );
  });

  it("asks for a quantity above zero and a reason", async () => {
    const sent = serveCover();
    renderPage(<Harness />);

    const dialog = await openDialog();
    await userEvent.clear(quantity(dialog));
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Motivo" }));
    await submit(dialog);

    expect(await within(dialog).findByText("Informe a quantidade.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o motivo.")).toBeInTheDocument();
    await userEvent.type(quantity(dialog), "0");
    await submit(dialog);
    expect(await within(dialog).findByText("Informe um valor maior que zero.")).toBeInTheDocument();
    expect(sent).toHaveLength(0);
  });

  it("shows negative_cover_exceeds as the API sends it, and Atualizar puts the new cap in the field", async () => {
    serveCover(refuse("negative_cover_exceeds", EXCEEDS, "lines.0.quantity"));
    renderPage(<Harness refreshed={10_000_000} />);

    const dialog = await openDialog();
    await submit(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(EXCEEDS);
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

    expect(await within(dialog).findByText(/Pode lançar até 10\.000\s+kg\./)).toBeInTheDocument();
    expect(within(dialog).queryByRole("alert")).toBeNull();
  });

  it("shows the refusal without numbers for a member without stock_balance:read, as the API sends it", async () => {
    serveCover(refuse("negative_cover_exceeds", EXCEEDS_WITHOUT_NUMBERS, "lines.0.quantity"));
    renderPage(<Harness />, { membership: restrictedTo("movement:create") });

    const dialog = await openDialog();
    await submit(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(EXCEEDS_WITHOUT_NUMBERS);
  });

  it("shows negative_cover_settled as information, and Atualizar closes the dialog and reads again", async () => {
    serveCover(refuse("negative_cover_settled", SETTLED, "covers_closing_id"));
    const onRefresh = vi.fn();
    renderPage(<Harness onRefresh={onRefresh} />);

    const dialog = await openDialog();
    await submit(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(SETTLED);
    expect(alert).toHaveClass("border-info");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(onRefresh).toHaveBeenCalled();
  });

  it("puts an invalid reason under Motivo", async () => {
    serveCover(refuse("invalid", "O motivo não pode ter caracteres de controle.", "reason"));
    renderPage(<Harness />);

    const dialog = await openDialog();
    await submit(dialog);

    expect(await within(dialog).findByText("O motivo não pode ter caracteres de controle.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveAttribute("aria-invalid", "true");
  });

  it("shows a closed month or another refusal in the dialog, and keeps what was typed", async () => {
    serveCover(refuse("period_closed", "O mês 12/2026 está fechado.", "occurred_at"));
    renderPage(<Harness />);

    const dialog = await openDialog();
    await typeQuantity(dialog, "100");
    await submit(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("O mês 12/2026 está fechado.");
    expect(within(alert).queryByRole("button", { name: "Atualizar" })).toBeNull();
    expect(quantity(dialog)).toHaveValue("100");
  });

  it("toasts a 403 and refreshes the permissions", async () => {
    serveCover(refuse("forbidden", "Você não tem permissão para esta ação.", "", 403));
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const { queryClient } = renderPage(<Harness />);
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    const dialog = await openDialog();
    await submit(dialog);

    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(invalidate).toHaveBeenCalledWith({ queryKey: companyKeys.all });
  });
});
