import { configure, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { anInvoice, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { renderPage } from "../test/helpers";
import { RemoveInvoiceDialog } from "./remove-invoice-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Note = ReturnType<typeof anInvoice>;

const LEAVES = "Ela sai da lista e fica sem vínculo.";
const COMES_BACK =
  "Os arquivos ficam guardados até 31/12/2031. Até lá, importar ou anexar a nota de novo a traz de volta com os arquivos que já tinha";
const WITHOUT_KEY =
  "Esta nota não tem chave de acesso: se for anexada de novo, entra como outra nota, sem os arquivos de hoje. Se ainda precisa deles, baixe-os antes.";
const ENDED = `${LEAVES} O prazo de guarda desta nota terminou em 31/12/2024`;
const NO_WAY_BACK = "não pode ser desfeita";

const purchase = { id: "p1", purchased_on: "2026-10-28", status: "pending", opened_from_note: true };
const carried = anInvoice({
  id: "n1",
  direction: "received",
  number: "4821",
  issue: null,
  operation: "freight",
  operation_id: "f1",
  retained_until: "2031-12-31",
  retention_ended: false,
});
const bought = { ...carried, operation: "purchase", operation_id: "p1", purchase };
const undone = { ...bought, purchase: { ...purchase, status: "canceled" } };
const old = { ...carried, issued_on: "2019-10-14", retained_until: "2024-12-31", retention_ended: true };

function ask(invoice: Note, read: () => Response | Promise<Response> = () => Response.json({ data: invoice })) {
  server.use(http.get("/invoices/{id}", async ({ response }) => response.untyped(await read())));
  renderPage(<RemoveInvoiceDialog invoice={invoice} open onOpenChange={vi.fn()} onRemoved={vi.fn()} onRefresh={vi.fn()} />);
  return screen.getByRole("alertdialog", { name: "Remover a nota 4821?" });
}

beforeEach(() => resetNavigation());

describe("what the question says of the files (AC-36)", () => {
  it("says at once until when they are kept and how the note comes back", () => {
    const dialog = ask(carried);

    expect(dialog).toHaveAccessibleDescription(`${LEAVES} ${COMES_BACK}, sem vínculo.`);
    expect(dialog).not.toHaveTextContent(NO_WAY_BACK);
    expect(within(dialog).getByRole("button", { name: "Remover" })).toBeEnabled();
  });

  it("says that the note of a purchase in force comes back linked to it", async () => {
    const dialog = ask(bought);

    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Remover" })).toBeEnabled());
    expect(
      within(dialog).getByText(`Ela sai da lista. ${COMES_BACK}, ligada à compra, se a compra ainda valer.`),
    ).toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it.each([
    [
      "comes back linked to the one opened from it",
      { ...purchase, status: "registered" },
      `Ela sai da lista. ${COMES_BACK}, ligada à compra, se a compra ainda valer.`,
    ],
    [
      "comes back without the one linked by hand",
      { ...purchase, status: "registered", opened_from_note: false },
      `${LEAVES} ${COMES_BACK}, sem vínculo.`,
    ],
    [
      "may come back linked to one that can't be read",
      { hidden: true },
      `Ela sai da lista. ${COMES_BACK}, ligada à compra, se ela foi registrada a partir desta nota e não for cancelada.`,
    ],
  ])("says that the note of a purchase of supplies in force %s", async (_case, supplies, text) => {
    const dialog = ask({ ...bought, operation: "input_purchase", purchase: null, input_purchase: supplies } as Note);

    expect(await within(dialog).findByText(/^A compra desta nota continua valendo: o estoque/)).toBeInTheDocument();
    expect(within(dialog).getByText(text)).toBeInTheDocument();
  });

  it.each([
    ["supplies opened from the note", "input_purchase", true, true],
    ["supplies linked by hand", "input_purchase", false, false],
    ["grain linked by hand", "purchase", false, true],
  ])("says whether the note comes back linked to an undone purchase: %s", async (_case, operation, opened, linked) => {
    const reverted = { ...purchase, status: "reverted", opened_from_note: opened };
    const dialog = ask({ ...bought, operation, purchase: null, [operation]: reverted });

    expect(
      await within(dialog).findByText(
        linked
          ? `Ela sai da lista. ${COMES_BACK}, ligada à compra, se a conta dela ainda tiver baixa.`
          : `${LEAVES} ${COMES_BACK}, sem vínculo.`,
      ),
    ).toBeInTheDocument();
    expect(await within(dialog).findByText(/^A compra desta nota já foi desfeita/)).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("continua valendo");
  });

  it("says that the note of a canceled purchase comes back without it", async () => {
    const dialog = ask(undone);

    expect(await within(dialog).findByText(`${LEAVES} ${COMES_BACK}, sem vínculo.`)).toBeInTheDocument();
  });

  it("says that a CT-e, which the import refuses, comes back only by attaching it", () => {
    expect(ask({ ...carried, kind: "cte" })).toHaveAccessibleDescription(
      `${LEAVES} Os arquivos ficam guardados até 31/12/2031. Até lá, anexar a nota de novo a traz de volta com os arquivos que já tinha, sem vínculo.`,
    );
  });

  it("never promises that a note without an access key comes back", () => {
    const dialog = ask({ ...carried, kind: "other", access_key: null });

    expect(dialog).toHaveAccessibleDescription(`${LEAVES} Os arquivos ficam guardados até 31/12/2031. ${WITHOUT_KEY}`);
    expect(dialog).not.toHaveTextContent("traz de volta");
  });

  it("says only that the note leaves the list when the date isn't known", () => {
    expect(ask({ ...carried, retained_until: null, retention_ended: null })).toHaveAccessibleDescription(LEAVES);
  });
});

describe("the question once the period is over", () => {
  it.each([
    [
      "erased",
      true,
      `${ENDED}: os arquivos serão apagados em definitivo em até um dia. Esta ação não pode ser desfeita.`,
    ],
    ["kept while the automatic deletion is off", false, `${ENDED}; os arquivos continuam guardados.`],
  ])("reads the note before saying that the files are %s", async (_case, erases, text) => {
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    const dialog = ask(old, async () => {
      await held;
      return Response.json({ data: { ...old, purge_on_removal: erases } });
    });

    expect(within(dialog).getByRole("status")).toHaveTextContent("Conferindo os arquivos desta nota…");
    expect(within(dialog).getByRole("button", { name: "Remover" })).toBeDisabled();
    expect(dialog).not.toHaveTextContent(NO_WAY_BACK);
    release();

    expect(await within(dialog).findByText(text)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Remover" })).toBeEnabled();
  });

  it("tells who removes an old note without an access key to download the files first", async () => {
    const paper = { ...old, kind: "other", access_key: null };
    const dialog = ask(paper, () => Response.json({ data: { ...paper, purge_on_removal: false } }));

    expect(
      await within(dialog).findByText(`${ENDED}; os arquivos continuam guardados. ${WITHOUT_KEY}`),
    ).toBeInTheDocument();
  });

  it("still asks when the note can't be read, and tells the person to download the files first", async () => {
    const dialog = ask(old, () => Response.json(errorBody("internal", "Erro interno. Tente novamente."), { status: 500 }));

    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Remover" })).toBeEnabled());
    expect(dialog).toHaveAccessibleDescription(`${ENDED}. Se ainda precisa dos arquivos, baixe-os antes.`);
  });
});
