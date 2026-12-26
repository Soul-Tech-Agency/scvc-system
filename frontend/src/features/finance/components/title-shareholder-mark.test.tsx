import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { TITLE_ID, aTitle } from "../test/factories";
import { farmCompany, renderPage, serveTitle } from "../test/helpers";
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

async function openMenu() {
  await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
}

describe("Pago em nome do sócio on the conta (AC-26a)", () => {
  it("marks a paid conta for the only sócio, preselected", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let title = paidTitle();
    serveTitle(() => title);
    let sent: unknown = null;
    server.use(
      shareholderHttp.get("/shareholder-positions", ({ response }) => response(200).json({ data: [aSummary()] })),
      shareholderHttp.post("/shareholder-bill-marks", async ({ request, response }) => {
        sent = await request.json();
        title = paidTitle({}, MARK);
        return response(201).json({
          data: {
            id: MARK.id,
            title_id: TITLE_ID,
            partner_id: PARTNER_ID,
            partner_name: MARK.partner_name,
            marked_by_name: "Lauro",
            marked_at: MARK.marked_at,
            unmarked_by_name: null,
            unmarked_at: null,
            unmark_reason: null,
          },
        });
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });

    await openMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Pago em nome do sócio" }));
    const dialog = await screen.findByRole("dialog", { name: "Pago em nome do sócio" });
    expect(within(dialog).getByText("Energia de setembro · CPFL")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "A Cerealista pagou esta conta por conta de um sócio. Ela entra como dívida dele na posição. A conta e os relatórios não mudam.",
      ),
    ).toBeInTheDocument();
    expect(await within(dialog).findByRole("combobox", { name: "Sócio" })).toHaveTextContent(
      "Marco Antônio Martins Ramos",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));

    await waitFor(() =>
      expect(notify.success).toHaveBeenCalledWith("Conta marcada como paga em nome de Marco Antônio Martins Ramos."),
    );
    expect(sent).toEqual({ title_id: TITLE_ID, partner_id: PARTNER_ID });
    expect(await screen.findByText("Marco Antônio Martins Ramos, desde 11/12/2026")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a posição" })).toHaveAttribute(
      "href",
      `/financeiro/posicao-de-socios/${PARTNER_ID}`,
    );
  });

  it("asks to choose when there are several sócios and shows the API's refusal in the dialog", async () => {
    serveTitle(() => paidTitle());
    server.use(
      shareholderHttp.get("/shareholder-positions", ({ response }) =>
        response(200).json({ data: [aSummary(), aSummary({ partner_id: "0c000000-0000-4000-8000-000000000002", partner_name: "Carlos" })] }),
      ),
      shareholderHttp.post("/shareholder-bill-marks", ({ response }) =>
        response.untyped(failure(422, "shareholder_bill_own_payable", "Esta conta é a pagar ao próprio sócio: ela já entra na posição.")),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    await openMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Pago em nome do sócio" }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByRole("combobox", { name: "Sócio" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    expect(await within(dialog).findByText("Escolha o sócio.")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("combobox", { name: "Sócio" }));
    await userEvent.click(await screen.findByRole("option", { name: "Carlos" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Esta conta é a pagar ao próprio sócio: ela já entra na posição.",
    );
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("closes with a toast when the conta is gone", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveTitle(() => paidTitle());
    server.use(
      shareholderHttp.get("/shareholder-positions", ({ response }) => response(200).json({ data: [aSummary()] })),
      shareholderHttp.post("/shareholder-bill-marks", ({ response }) =>
        response.untyped(failure(404, "not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await openMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Pago em nome do sócio" }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByRole("combobox", { name: "Sócio" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Essa conta não existe mais."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("explains that an unpaid conta must be settled first", async () => {
    serveTitle(() => paidTitle({ settled_amount: 0, has_settlements: false }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await openMenu();
    const item = await screen.findByRole("menuitem", { name: /Pago em nome do sócio/ });
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveAccessibleDescription("Dê baixa na conta antes de marcar.");
  });

  it("hides the item on a salary, a conta a receber, a farm, and without every needed permission", async () => {
    serveTitle(() => paidTitle({ origin: "employee_payment" }));
    const salary = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await openMenu();
    await screen.findByRole("menuitem", { name: "Ver histórico" });
    expect(screen.queryByRole("menuitem", { name: /Pago em nome do sócio/ })).not.toBeInTheDocument();
    salary.unmount();

    serveTitle(() => paidTitle());
    const reader = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("shareholder_account:read", "title:read", "title:delete"),
    });
    await openMenu();
    await screen.findByRole("menuitem", { name: /Remover/ });
    expect(screen.queryByRole("menuitem", { name: /Pago em nome do sócio/ })).not.toBeInTheDocument();
    reader.unmount();

    serveTitle(() => paidTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { company: farmCompany });
    await openMenu();
    await screen.findByRole("menuitem", { name: "Ver histórico" });
    expect(screen.queryByRole("menuitem", { name: /Pago em nome do sócio/ })).not.toBeInTheDocument();
  });

  it("shows the mark and unmarks it with a reason from the conta's page", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let title = paidTitle({}, MARK);
    serveTitle(() => title);
    let sent: unknown = null;
    server.use(
      shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", async ({ params, request, response }) => {
        sent = { id: params.id, body: await request.json() };
        title = paidTitle();
        return response(200).json({
          data: {
            id: MARK.id,
            title_id: TITLE_ID,
            partner_id: PARTNER_ID,
            partner_name: MARK.partner_name,
            marked_by_name: "Lauro",
            marked_at: MARK.marked_at,
            unmarked_by_name: "Lauro",
            unmarked_at: "2026-12-11T15:00:00Z",
            unmark_reason: "engano",
          },
        });
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: MARKER });

    expect(await screen.findByText("Marco Antônio Martins Ramos, desde 11/12/2026")).toBeInTheDocument();
    await openMenu();
    expect(await screen.findByRole("menuitem", { name: "Desmarcar" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Desmarcar a conta Energia de setembro" }));
    const dialog = await screen.findByRole("dialog", { name: "Desmarcar a conta?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "engano{Enter}");

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Conta desmarcada."));
    expect(sent).toEqual({ id: MARK.id, body: { reason: "engano" } });
    await waitFor(() =>
      expect(screen.queryByText("Marco Antônio Martins Ramos, desde 11/12/2026")).not.toBeInTheDocument(),
    );
  });

  it("shows the mark as text with no actions for a reader without post", async () => {
    serveTitle(() => paidTitle({}, MARK));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("shareholder_account:read", "title:read"),
    });
    expect(await screen.findByText("Marco Antônio Martins Ramos, desde 11/12/2026")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Desmarcar/ })).not.toBeInTheDocument();
  });

  it("shows no mark row to a member with only title:read, even if the API sends a mark", async () => {
    serveTitle(() => paidTitle({}, MARK));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByRole("heading", { level: 1, name: "Energia de setembro" })).toBeInTheDocument();
    expect(screen.queryByText("Marco Antônio Martins Ramos, desde 11/12/2026")).not.toBeInTheDocument();
    expect(screen.queryByText("Pago em nome do sócio")).not.toBeInTheDocument();
  });
});
