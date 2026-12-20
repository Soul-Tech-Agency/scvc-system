import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Button } from "@/components/ui/button";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aMovement, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { CoverEntryDialog } from "./cover-entry-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const REMAINING = 24_414_130;
const TITLE = "Lançar entrada de Milho";
const NOT_CHOSEN = "Este fechamento não tem saldo negativo de Milho para cobrir com entrada.";

type Sent = Record<string, unknown>;

function serve(answer: (body: Sent) => Response | null = () => null) {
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

function Harness({ onRefresh }: { onRefresh?: () => void }) {
  const [open, setOpen] = useState(false);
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
        remaining={REMAINING}
        onRefresh={() => onRefresh?.()}
      />
    </>
  );
}

async function openDialog() {
  await userEvent.click(screen.getByRole("button", { name: "Lançar entrada" }));
  return screen.findByRole("dialog", { name: TITLE });
}

const quantity = (dialog: HTMLElement) => within(dialog).getByRole("textbox", { name: "Quantidade (kg)" });
const submit = (dialog: HTMLElement) =>
  userEvent.click(within(dialog).getByRole("button", { name: "Lançar entrada" }));

describe("CoverEntryDialog, QA (#145 AC-23, harvest-closing.md N49 and N50)", () => {
  beforeEach(() => resetNavigation());

  it("has no serious accessibility violation, and Tab stays inside the dialog", async () => {
    serve();
    renderPage(<Harness />);

    const dialog = await openDialog();
    await waitFor(() => expect(quantity(dialog)).toHaveFocus());
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    for (let step = 0; step < 8; step += 1) await userEvent.tab();
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
  });

  it("returns the focus to the button that opened it on Cancelar and on Esc", async () => {
    serve();
    renderPage(<Harness />);

    let dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Lançar entrada" })).toHaveFocus());

    dialog = await openDialog();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Lançar entrada" })).toHaveFocus());
  });

  it("posts the typed kilos as grams on the company's stock with the closing id, and collapses the reason's line breaks", async () => {
    const sent = serve();
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<Harness />);

    const dialog = await openDialog();
    await userEvent.clear(quantity(dialog));
    await userEvent.type(quantity(dialog), "1000,5");
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.clear(reason);
    await userEvent.type(reason, "  Faltou  a nota  do silo ");
    await submit(dialog);

    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      kind: "adjustment",
      direction: "increase",
      reason: "Faltou a nota do silo",
      lines: [{ product_id: "m1", owner_id: null, harvest_id: "hm", quantity: 1_000_500 }],
      covers_closing_id: "cl1",
    });
  });

  it("puts Usar o que falta back as the cap after the quantity was changed", async () => {
    serve();
    renderPage(<Harness />);

    const dialog = await openDialog();
    await userEvent.clear(quantity(dialog));
    await userEvent.type(quantity(dialog), "10");
    await userEvent.click(within(dialog).getByRole("button", { name: "Usar o que falta" }));

    expect(quantity(dialog)).toHaveValue("24414,13");
  });

  it("offers the link Ver o ajuste to a member who may read movements and goes to it", async () => {
    serve();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<Harness />);

    const dialog = await openDialog();
    await submit(dialog);

    await waitFor(() => expect(success).toHaveBeenCalled());
    const options = success.mock.calls[0]?.[1] as { action?: { label: string; onClick: () => void } };
    expect(options.action?.label).toBe("Ver o ajuste");
    options.action?.onClick();
    expect(router.push).toHaveBeenCalledWith("/estoque/movimentos/adj1");
  });

  it("offers no link to the adjustment to a member who may not read movements", async () => {
    serve();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<Harness />, { membership: restrictedTo("movement:create", "stock_balance:read") });

    const dialog = await openDialog();
    await submit(dialog);

    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(success.mock.calls[0]?.[1]).toEqual({});
  });

  it("disables both buttons and ignores Esc while the entry is being posted", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/movements", async () => {
        await gate;
        return HttpResponse.json({ negative_balances: [], data: aMovement({ id: "adj1" }) }, { status: 201 });
      }),
    );
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<Harness />);

    const dialog = await openDialog();
    await submit(dialog);

    const pending = await within(dialog).findByRole("button", { name: "Lançando…" });
    expect(pending).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: TITLE })).toBeInTheDocument();

    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("shows negative_cover_not_chosen as the API sends it, with Atualizar", async () => {
    serve(refuse("negative_cover_not_chosen", NOT_CHOSEN, "covers_closing_id"));
    const onRefresh = vi.fn();
    renderPage(<Harness onRefresh={onRefresh} />);

    const dialog = await openDialog();
    await submit(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(NOT_CHOSEN);
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    expect(onRefresh).toHaveBeenCalled();
  });

  it("puts an invalid quantity from the API under Quantidade", async () => {
    serve(refuse("invalid", "A quantidade é inválida.", "lines.0.quantity"));
    renderPage(<Harness />);

    const dialog = await openDialog();
    await submit(dialog);

    expect(await within(dialog).findByText("A quantidade é inválida.")).toBeInTheDocument();
    expect(quantity(dialog)).toHaveAttribute("aria-invalid", "true");
  });

  it("shows the connection text on a network failure and keeps what was typed", async () => {
    server.use(http.post("/movements", () => HttpResponse.error()));
    renderPage(<Harness />);

    const dialog = await openDialog();
    await userEvent.clear(quantity(dialog));
    await userEvent.type(quantity(dialog), "100");
    await submit(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Sem conexão com o servidor. Confira a internet e tente de novo.");
    expect(quantity(dialog)).toHaveValue("100");
    expect(screen.getByRole("dialog", { name: TITLE })).toBeInTheDocument();
  });

  it("shows a server error in the dialog and keeps the reason typed", async () => {
    serve(refuse("internal_error", "Erro inesperado. Tente de novo.", "", 500));
    renderPage(<Harness />);

    const dialog = await openDialog();
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.clear(reason);
    await userEvent.type(reason, "Meu motivo");
    await submit(dialog);

    expect(await within(dialog).findByRole("alert")).toBeInTheDocument();
    expect(reason).toHaveValue("Meu motivo");
  });

  it("closes the dialog and reads the closing again on a 404", async () => {
    serve(refuse("not_found", "Registro não encontrado.", "", 404));
    const onRefresh = vi.fn();
    renderPage(<Harness onRefresh={onRefresh} />);

    const dialog = await openDialog();
    await submit(dialog);

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(onRefresh).toHaveBeenCalled();
  });
});
