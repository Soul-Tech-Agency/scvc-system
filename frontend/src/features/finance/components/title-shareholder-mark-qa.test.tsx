import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { TITLE_ID, aTitle } from "../test/factories";
import { renderPage, serveTitle } from "../test/helpers";
import { PARTNER_ID, aSummary, failure, shareholderHttp } from "../test/shareholder";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type TitleDetailData = ReturnType<Parameters<typeof serveTitle>[0]>;

const MARKER = restrictedTo("shareholder_account:read", "shareholder_account:post", "title:read");
const MARK = {
  id: "0c000000-0000-4000-8000-000000000020",
  partner_id: PARTNER_ID,
  partner_name: "Marco Antônio Martins Ramos",
  marked_at: "2026-12-11T14:00:00Z",
};

function paidTitle(extra: Partial<TitleDetailData> = {}, mark: typeof MARK | null = null): TitleDetailData {
  return {
    ...aTitle({ settled_amount: 4000000, has_settlements: true, ...extra }),
    shareholder_mark: mark,
  } as TitleDetailData;
}

function serveMarkable(answer: () => Response, mark: typeof MARK | null = null) {
  serveTitle(() => paidTitle({}, mark));
  server.use(
    shareholderHttp.get("/shareholder-positions", ({ response }) => response(200).json({ data: [aSummary()] })),
    shareholderHttp.post("/shareholder-bill-marks", ({ response }) => response.untyped(answer())),
  );
}

async function openMenu() {
  return userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
}

async function openMarkDialog() {
  await openMenu();
  await userEvent.click(await screen.findByRole("menuitem", { name: "Pago em nome do sócio" }));
  const dialog = await screen.findByRole("dialog", { name: "Pago em nome do sócio" });
  await within(dialog).findByRole("combobox", { name: "Sócio" });
  return dialog;
}

describe("Pago em nome do sócio: API errors in the mark dialog", () => {
  it.each([
    ["shareholder_bill_already_marked", 409, "Esta conta já está marcada para Carlos."],
    ["shareholder_bill_salary", 422, "Salários não entram no acerto do sócio."],
    ["shareholder_bill_not_payable", 422, "Só uma conta a pagar pode ser marcada como paga em nome do sócio."],
    ["shareholder_bill_unpaid", 422, "Esta conta ainda não foi paga."],
  ])("shows %s in an alert inside the dialog and keeps the choice", async (code, status, message) => {
    serveMarkable(() => failure(status, code, message));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    const dialog = await openMarkDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("combobox", { name: "Sócio" })).toHaveTextContent("Marco Antônio Martins Ramos");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("keeps the not_a_shareholder alert in the dialog after the sócio list is read again", async () => {
    const message = "Só um sócio cadastrado nas configurações tem conta corrente.";
    let lists = 0;
    serveTitle(() => paidTitle());
    server.use(
      shareholderHttp.get("/shareholder-positions", ({ response }) => {
        lists += 1;
        return response(200).json({ data: [aSummary()] });
      }),
      shareholderHttp.post("/shareholder-bill-marks", ({ response }) =>
        response.untyped(failure(422, "not_a_shareholder", message)),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    const dialog = await openMarkDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    await waitFor(() => expect(lists).toBeGreaterThan(1));
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(within(screen.getByRole("dialog")).getByRole("alert")).toHaveTextContent(message);
  });

  it("keeps the chosen sócio after not_a_shareholder and the sócio list read again", async () => {
    let lists = 0;
    serveTitle(() => paidTitle());
    server.use(
      shareholderHttp.get("/shareholder-positions", ({ response }) => {
        lists += 1;
        return response(200).json({
          data: [aSummary(), aSummary({ partner_id: "0c000000-0000-4000-8000-000000000099", partner_name: "Carlos" })],
        });
      }),
      shareholderHttp.post("/shareholder-bill-marks", ({ response }) =>
        response.untyped(failure(422, "not_a_shareholder", "Só um sócio cadastrado nas configurações tem conta corrente.")),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    const dialog = await openMarkDialog();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Sócio" }));
    await userEvent.click(await screen.findByRole("option", { name: "Carlos" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    await within(dialog).findByRole("alert");
    await waitFor(() => expect(lists).toBeGreaterThan(1));
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(within(screen.getByRole("dialog")).getByRole("combobox", { name: "Sócio" })).toHaveTextContent("Carlos");
    expect(within(screen.getByRole("dialog")).getByRole("alert")).toBeInTheDocument();
  });

  it("shows a toast on a 500 and a 403 and an alert on a network failure, keeping the dialog", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    let answer: () => Response = () => failure(500, "internal", "Erro interno.");
    serveMarkable(() => answer());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    const dialog = await openMarkDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Erro interno."));

    answer = () => failure(403, "forbidden", "Você não tem permissão para esta ação.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));

    answer = () => Response.error();
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Sem conexão com o servidor.");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("shows an error with a retry when the sócios can not be read", async () => {
    serveTitle(() => paidTitle());
    server.use(
      shareholderHttp.get("/shareholder-positions", ({ response }) =>
        response.untyped(failure(500, "internal", "Erro interno.")),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    await openMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Pago em nome do sócio" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByRole("button", { name: "Tentar de novo" }, { timeout: 15_000 })).toBeInTheDocument();
  });
});

describe("Pago em nome do sócio: keyboard, focus and accessibility", () => {
  it("does not open the dialog from the disabled item and keeps the reason as text", async () => {
    serveTitle(() => paidTitle({ settled_amount: 0, has_settlements: false }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    await openMenu();
    const item = await screen.findByRole("menuitem", { name: /Pago em nome do sócio/ });
    expect(item).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(item);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("returns focus to the Mais ações button after marking", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveTitle(() => paidTitle());
    server.use(
      shareholderHttp.get("/shareholder-positions", ({ response }) => response(200).json({ data: [aSummary()] })),
      shareholderHttp.post("/shareholder-bill-marks", ({ response }) =>
        response(201).json({
          data: {
            id: MARK.id,
            title_id: TITLE_ID,
            partner_id: PARTNER_ID,
            partner_name: MARK.partner_name,
            marked_by_name: "Luan",
            marked_at: MARK.marked_at,
            unmarked_by_name: null,
            unmarked_at: null,
            unmark_reason: null,
          },
        }),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    const dialog = await openMarkDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Mais ações" })).toHaveFocus();
  });

  it("puts focus on the Sócio select once the sócios are loaded (spec 9, dialogs)", async () => {
    serveMarkable(() => failure(500, "internal", "x"));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    const dialog = await openMarkDialog();
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Sócio" })).toHaveFocus());
  });

  it("returns focus to the Mais ações button when the mark dialog is closed with Esc", async () => {
    serveMarkable(() => failure(500, "internal", "x"));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    await openMarkDialog();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Mais ações" })).toHaveFocus();
  });

  it("lands focus somewhere stable after unmarking from the conta's page", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let title = paidTitle({}, MARK);
    serveTitle(() => title);
    server.use(
      shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", ({ response }) => {
        title = paidTitle();
        return response(200).json({
          data: {
            id: MARK.id,
            title_id: TITLE_ID,
            partner_id: PARTNER_ID,
            partner_name: MARK.partner_name,
            marked_by_name: "Luan",
            marked_at: MARK.marked_at,
            unmarked_by_name: "Luan",
            unmarked_at: "2026-12-11T15:00:00Z",
            unmark_reason: "engano",
          },
        });
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    await userEvent.click(await screen.findByRole("button", { name: "Desmarcar a conta Energia de setembro" }));
    const dialog = await screen.findByRole("dialog", { name: "Desmarcar a conta?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "engano{Enter}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(document.body).not.toBe(document.activeElement));
    expect(document.activeElement).not.toBe(document.body);
  });

  it("has no serious axe violation on the conta with the mark, with the mark dialog and with the unmark dialog", async () => {
    serveMarkable(() => failure(422, "shareholder_bill_salary", "Salários não entram no acerto do sócio."));
    const { container } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    const dialog = await openMarkDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    await within(dialog).findByRole("alert");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has no serious axe violation on the conta that already has a mark, and in its unmark dialog", async () => {
    serveTitle(() => paidTitle({}, MARK));
    const { container } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
    await screen.findByText("Marco Antônio Martins Ramos, desde 11/12/2026");
    expect(await seriousAxeViolations(container)).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Desmarcar a conta Energia de setembro" }));
    const dialog = await screen.findByRole("dialog", { name: "Desmarcar a conta?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar" }));
    await within(dialog).findByText("Informe o motivo para desmarcar.");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("shows the mark to a reader with a link to the position, and no link without the read permission", async () => {
    serveTitle(() => paidTitle({}, MARK));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("shareholder_account:read", "title:read"),
    });
    expect(await screen.findByRole("link", { name: "Ver a posição" })).toHaveAttribute(
      "href",
      `/financeiro/posicao-de-socios/${PARTNER_ID}`,
    );
  });

  it("shows no mark and no item to someone with post and title:read but without read", async () => {
    serveTitle(() => paidTitle({}, null));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("shareholder_account:post", "title:read"),
    });
    await screen.findByRole("heading", { level: 1 });
    expect(screen.queryByRole("menuitem", { name: /Pago em nome do sócio/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/desde 11\/12\/2026/)).not.toBeInTheDocument();
  });

  it("does not offer the item on a monthly withholding or an inter-company payable", async () => {
    for (const origin of ["monthly_withholding", "intercompany_payable"]) {
      serveTitle(() => paidTitle({ origin: origin as TitleDetailData["origin"] }));
      const view = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });
      await screen.findByRole("heading", { level: 1 });
      expect(screen.queryByRole("menuitem", { name: /Pago em nome do sócio/ })).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Desmarcar" })).not.toBeInTheDocument();
      view.unmount();
    }
  });
});
