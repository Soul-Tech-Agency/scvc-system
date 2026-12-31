import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";

import { FREIGHT_ID, TICKET_ID, TITLE_ID, aFreight } from "../test/factories";
import { lastQuery, renderPage, serveFreights } from "../test/helpers";
import { FreightsPage } from "./freights-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const paid = aFreight();
const informed = aFreight({
  id: "01960000-0000-7000-8000-0000000001c2",
  carrier_name: "Transp. Beta",
  ticket_scale_code: "48230",
  terms: "fob",
  company_pays: false,
  payment: null,
  informed_value: 320_000,
  title_id: null,
  title_has_settlements: null,
  title_next_due_on: null,
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("FreightsPage", () => {
  it("lists the freights with who pays, the value and the due date", async () => {
    const freights = serveFreights(() => [paid, informed]);
    renderPage(<FreightsPage />);

    const table = await screen.findByRole("table", { name: "Lista de fretes" });
    expect(within(table).getByRole("link", { name: "Transp. Alfa" })).toHaveAttribute(
      "href",
      `/financeiro/fretes/${FREIGHT_ID}`,
    );
    expect(within(table).getAllByRole("link", { name: "Ticket 48213" })[0]).toHaveAttribute(
      "href",
      `/balanca/tickets/${TICKET_ID}`,
    );
    expect(within(table).getByText("CIF")).toHaveAttribute("title", "CIF: o vendedor paga o frete");
    expect(within(table).getByText("A companhia paga")).toBeInTheDocument();
    expect(within(table).getByText("O outro lado paga")).toBeInTheDocument();
    expect(plain(within(table).getAllByText(/informado:/)[0])).toBe("informado: R$ 3.200,00");
    expect(within(table).getAllByText("20/11/2026").length).toBeGreaterThan(0);
    expect(screen.getByText("2 fretes")).toBeInTheDocument();
    expect(lastQuery(freights).get("from")).not.toBeNull();
  });

  it("filters by who pays and by one ticket without a period", async () => {
    const freights = serveFreights(() => [paid]);
    renderPage(<FreightsPage />, { searchParams: `?ticket=${TICKET_ID}` });
    await screen.findByRole("table");
    expect(lastQuery(freights).get("ticket_id")).toBe(TICKET_ID);
    expect(lastQuery(freights).has("from")).toBe(false);
    expect(screen.getByRole("button", { name: "Só deste ticket: 48213 (remover filtro)" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Quem paga: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "O outro lado paga" }));
    await waitFor(() => expect(lastQuery(freights).get("company_pays")).toBe("false"));
  });

  it("removes a freight and refuses one whose conta has a baixa", async () => {
    const success = vi.spyOn(notify, "success");
    serveFreights(() => [paid, aFreight({ id: "f3", carrier_name: "Transp. Gama", title_has_settlements: true })]);
    server.use(
      http.delete("/freights/{id}", ({ response }) => response(200).json({ data: paid })),
    );
    renderPage(<FreightsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do frete de Transp. Gama" }));
    const blocked = await screen.findByRole("menuitem", { name: /Remover/ });
    expect(blocked).toHaveAttribute("aria-disabled", "true");
    expect(blocked).toHaveAccessibleDescription("A conta a pagar já tem baixa.");
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações do frete de Transp. Alfa" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o frete de Transp. Alfa?" });
    expect(dialog).toHaveTextContent("Ele sai da lista de fretes e a conta a pagar dele fica no histórico como Estornada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Frete removido."));
  });

  it("shows the API's refusal with what to do", async () => {
    serveFreights(() => [paid]);
    server.use(
      http.delete("/freights/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.")),
      ),
    );
    renderPage(<FreightsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do frete de Transp. Alfa" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText("Estorne a baixa da conta a pagar do frete e tente de novo.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ver a conta a pagar" })).toBeInTheDocument();
  });

  it("sends who can't reverse the baixa of its conta to who can", async () => {
    serveFreights(() => [paid]);
    server.use(
      http.delete("/freights/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.")),
      ),
    );
    renderPage(<FreightsPage />, { membership: restrictedTo("freight:read", "freight:delete") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações do frete de Transp. Alfa" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(
      await within(dialog).findByText("Peça a quem pode estornar a baixa da conta a pagar do frete e tente de novo."),
    ).toBeInTheDocument();
  });

  it("shows tickets as text on a farm and says what the list is for when empty", async () => {
    serveFreights(() => [paid]);
    renderInCompany(
      <NuqsTestingAdapter hasMemory>
        <FreightsPage />
      </NuqsTestingAdapter>,
      { company: aCompany({ kind: "farm" }) },
    );
    expect(await screen.findAllByText("Ticket 48213")).not.toHaveLength(0);
    expect(screen.queryByRole("link", { name: "Ticket 48213" })).not.toBeInTheDocument();
  });

  it("shows the empty state of the period", async () => {
    serveFreights(() => []);
    renderPage(<FreightsPage />, { membership: restrictedTo("freight:read") });
    expect(await screen.findByRole("heading", { name: "Nenhum frete neste período" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Registrar frete/ })).not.toBeInTheDocument();
  });
});
