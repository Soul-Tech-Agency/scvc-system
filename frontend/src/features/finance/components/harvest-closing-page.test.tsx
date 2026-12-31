import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import { POSITION_HARVEST_ID, POSITION_PRODUCT_ID } from "../test/employee-payments";
import { renderPage } from "../test/helpers";
import {
  CLOSING_ID,
  MOVEMENT_ID,
  TICKET_1201,
  TICKET_1202,
  TWO_TICKETS,
  aClosing,
  aClosingProduct,
  serveClosing,
  serveClosings,
  serveReopen,
} from "../test/harvest-closings";
import { HarvestClosingPage, rejectionText } from "./harvest-closing-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/[  ]/g, " ");
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("HarvestClosingPage", () => {
  it("shows what was kept and the sobra recorded in the stock (AC-2, AC-4)", async () => {
    serveClosing(() => aClosing());
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Fechamento da safra Soja 2025/26" })).toBeInTheDocument();
    expect(screen.getByText("Fechada em 30/04/2026 por Ana Souza.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Estes números ficaram guardados em 30/04/2026 e não mudam, mesmo que a safra continue recebendo vendas e tickets da balança.",
      ),
    ).toBeInTheDocument();
    const total = screen.getByRole("heading", { name: "Resultado total" }).parentElement;
    expect(text(total)).toContain("R$ 60.598,00");
    expect(text(total)).toContain("Resultado bruto R$ 19.000,00  +  Sobra técnica R$ 41.598,00");
    expect(screen.getByText("Lançada no estoque")).toBeInTheDocument();
    expect(text(screen.getByText(/× R\$ 120,00 \/ sc/))).toBe("346,65 sc (20.799 kg) × R$ 120,00 / sc = R$ 41.598,00");
    expect(screen.getByRole("link", { name: "Ver o ajuste no estoque" })).toHaveAttribute("href", `/estoque/movimentos/${MOVEMENT_ID}`);
    const loads = screen.getByRole("table", { name: "Cargas que formaram a sobra de Soja" });
    expect(within(loads).getByRole("link", { name: "Ver o ticket 1201" })).toHaveAttribute("href", `/balanca/tickets/${TICKET_1201}`);
    expect(screen.getByText(/As cargas voltam para o estoque logo depois do ajuste/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "A entregar em contratos de venda" })).not.toBeInTheDocument();
    const trail = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(within(trail).getByRole("link", { name: "Safras" })).toHaveAttribute("href", "/estoque/safras");
    expect(within(trail).getByRole("link", { name: "Soja 2025/26" })).toHaveAttribute("href", `/estoque/safras/${POSITION_HARVEST_ID}`);
    expect(screen.queryByRole("link", { name: "Ver a posição de hoje" })).not.toBeInTheDocument();
    expect(
      screen.getByText(
        "Cargas pesadas depois do fechamento não entram aqui: elas saem do estoque mesmo sem saldo. Se o estoque da companhia ficar negativo nesta safra, registre a entrada que falta ou um ajuste de estoque, ou reabra a safra e feche de novo. Compra e ticket manual só entram com a safra reaberta.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Fechamentos desta safra" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("says the closing is outdated and what to do, to the owner and to a member (AC-34)", async () => {
    serveClosing(() => aClosing({ outdated: true }));
    serveClosings(() => [aClosing({ outdated: true })]);
    const { unmount } = renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(await screen.findByText("Desatualizado")).toBeInTheDocument();
    expect(screen.getByText("Este fechamento está desatualizado")).toBeInTheDocument();
    expect(
      screen.getByText(
        "O estoque da safra mudou depois do fechamento. Os números abaixo são os que ficaram guardados em 30/04/2026. Para guardar os números de agora, reabra a safra e feche de novo.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/^Estes números ficaram guardados/)).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
    unmount();

    renderPage(<HarvestClosingPage id={CLOSING_ID} />, { membership: restrictedTo("finance_report:read") });
    expect(await screen.findByText(/peça a um dono para reabrir a safra e feche de novo\.$/)).toBeInTheDocument();
  });

  it("shows what was left to cover with an entry", async () => {
    serveClosing(() =>
      aClosing({
        products: [
          aClosingProduct({
            missing_quantity: 20_799_000,
            surplus_quantity: 0,
            surplus_price_per_sack: null,
            surplus_value: 0,
            surplus_status: null,
            surplus_movement_id: null,
            tickets: TWO_TICKETS.map((ticket) => ({ ...ticket, refused: "lacks_entry" })),
          }),
        ],
      }),
    );
    serveClosings(() => [aClosing()]);
    const { unmount } = renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(await screen.findByRole("heading", { name: "Cargas recusadas de Soja" })).toBeInTheDocument();
    expect(text(screen.getByText(/^Falta entrada:/))).toBe("Falta entrada: 346,65 sc (20.799 kg)");
    expect(screen.getByText(/^Quando a safra foi fechada, estas cargas estavam recusadas/)).toBeInTheDocument();
    expect(
      screen.getByText(/Se a entrada for uma compra ou um ticket manual, .* um dono precisa reabrir a safra antes/),
    ).toBeInTheDocument();
    const lacking = screen.getByRole("table", { name: "Cargas que ficaram sem entrada, de Soja" });
    expect(within(lacking).getByRole("link", { name: "Ver o ticket 1202" })).toHaveAttribute(
      "href",
      expect.stringContaining(TICKET_1202),
    );
    expect(screen.queryByRole("table", { name: "Cargas lançadas de novo, de Soja" })).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Sobra técnica de Soja" })).not.toBeInTheDocument();
    expect(screen.getByText(/para atualizar os números, reabra e feche de novo\./)).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
    unmount();

    renderPage(<HarvestClosingPage id={CLOSING_ID} />, { membership: restrictedTo("finance_report:read") });
    expect(
      await screen.findByText(/para atualizar os números, peça a um dono para reabrir a safra e feche de novo\./),
    ).toBeInTheDocument();
  });

  it("shows the company's own negative left to cover with an entry, without any load", async () => {
    serveClosing(() =>
      aClosing({
        products: [
          aClosingProduct({
            company_stock: -6_000_000,
            missing_quantity: 6_000_000,
            surplus_quantity: 0,
            surplus_price_per_sack: null,
            surplus_value: 0,
            surplus_status: null,
            surplus_movement_id: null,
            tickets: [],
          }),
        ],
      }),
    );
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(await screen.findByRole("heading", { name: "Estoque negativo de Soja" })).toBeInTheDocument();
    expect(text(screen.getByText(/^Falta entrada:/))).toBe("Falta entrada: 100,00 sc (6.000 kg)");
    expect(
      screen.getByText(
        "Quando a safra foi fechada, o estoque da companhia estava negativo. O saldo volta ao certo quando a entrada que falta for registrada.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/relance cada ticket/)).not.toBeInTheDocument();
  });

  it("names a load left out apart, and never asks for its entry", async () => {
    const [posted, left] = TWO_TICKETS;
    serveClosing(() =>
      aClosing({
        products: [
          aClosingProduct({
            company_stock: 15_000_000,
            missing_quantity: 0,
            surplus_quantity: 0,
            surplus_price_per_sack: null,
            surplus_value: 0,
            surplus_status: null,
            surplus_movement_id: null,
            tickets: [posted, { ...left, refused: "left_out" }],
          }),
        ],
      }),
    );
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    const leftOut = await screen.findByRole("table", { name: "Cargas deixadas de fora, de Soja" });
    const reposted = screen.getByRole("table", { name: "Cargas lançadas de novo, de Soja" });
    expect(within(leftOut).getByRole("link", { name: "Ver o ticket 1202" })).toBeInTheDocument();
    expect(within(leftOut).queryByText("1201")).not.toBeInTheDocument();
    expect(within(reposted).queryByText("1202")).not.toBeInTheDocument();
    expect(screen.getByText("Quando a safra foi fechada, estas cargas foram deixadas de fora.")).toBeInTheDocument();
    expect(screen.queryByText(/^Falta entrada/)).not.toBeInTheDocument();
    expect(screen.queryByText(/relance cada ticket/)).not.toBeInTheDocument();
    expect(screen.queryByText("Nenhuma carga ficou sem entrada.")).not.toBeInTheDocument();
  });

  it("follows a sobra waiting for the stock until it is recorded", async () => {
    let reads = 0;
    serveClosing(() => {
      reads += 1;
      return aClosing({ products: [aClosingProduct(reads === 1 ? { surplus_status: "requested", surplus_movement_id: null } : {})] });
    });
    serveClosings(() => [aClosing()]);
    const user = userEvent.setup();
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(await screen.findByText("Aguardando o estoque")).toBeInTheDocument();
    expect(screen.getByText("O estoque está registrando a sobra. Costuma levar poucos segundos.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Mais ações do fechamento" }));
    const item = await screen.findByRole("menuitem", { name: /Reabrir safra/ });
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveTextContent("Espere o estoque responder.");
    await user.keyboard("{Escape}");

    expect(await screen.findByText("Lançada no estoque", {}, { timeout: 8_000 })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText("Sobra de Soja: lançada no estoque.")).toBeInTheDocument());
  });

  it("says why the stock refused the sobra and how to record it (AC-9)", async () => {
    serveClosing(() =>
      aClosing({
        partial: true,
        products: [aClosingProduct({ surplus_status: "rejected", surplus_movement_id: null, surplus_rejection_code: "product_not_found", sold_unpriced: 18_000_000 })],
      }),
    );
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(await screen.findByText("A sobra não foi lançada no estoque")).toBeInTheDocument();
    expect(screen.getByText("O produto Soja não existe mais no estoque.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar ajuste" })).toHaveAttribute(
      "href",
      `/estoque/movimentos/novo?tipo=adjustment&produto=${POSITION_PRODUCT_ID}&dono=companhia&safra=${POSITION_HARVEST_ID}`,
    );
    expect(screen.getByText("Parcial")).toHaveAttribute("title", "Havia compras ou vendas sem preço quando a safra foi fechada.");
    expect(text(screen.getByText(/sem preço quando a safra foi fechada/))).toBe(
      "Havia 300,00 sc sem preço quando a safra foi fechada: o resultado é parcial.",
    );
  });

  it("shows one partial line per grain even when the amounts match", async () => {
    serveClosing(() =>
      aClosing({
        partial: true,
        products: [
          aClosingProduct({ sold_unpriced: 18_000_000 }),
          aClosingProduct({ product_id: "01960000-0000-7000-8000-0000000000f9", product_name: "Milho", sold_unpriced: 18_000_000 }),
        ],
      }),
    );
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(await screen.findAllByText(/sem preço quando a safra foi fechada: o resultado é parcial/)).toHaveLength(2);
  });

  it.each([
    ["Safra 2025/26", "Fechamento da Safra 2025/26", "Reabrir a Safra 2025/26?"],
    [null, "Fechamento da safra", "Reabrir a safra?"],
  ])("says the word safra once with the harvest %s", async (harvest_name, heading, question) => {
    serveClosing(() => aClosing({ harvest_name }));
    serveClosings(() => [aClosing({ harvest_name })]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: heading })).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações do fechamento" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Reabrir safra" }));
    expect(await screen.findByRole("dialog", { name: question })).toBeInTheDocument();
  });

  it("lets the owner reopen the harvest with a reason", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    let current = aClosing();
    serveClosing(() => current);
    serveClosings(() => [current]);
    const reopen = serveReopen(() => {
      current = aClosing({
        status: "reopened",
        reopened_at: "2026-05-12T12:00:00Z",
        reopened_by_name: "Ana Souza",
        reopen_reason: "Compra registrada depois",
      });
      return current;
    });
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    await user.click(await screen.findByRole("button", { name: "Mais ações do fechamento" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reabrir safra" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir a safra Soja 2025/26?" });
    expect(within(dialog).getByText(/só o que mais tiver saído além do estoque da companhia pode virar sobra nova\.$/)).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "Compras, retiradas e tickets digitados à mão, e o estorno de uma compra ou de um movimento digitado à mão, voltam a ser aceitos. Vendas e tickets da balança continuam como antes.",
      ),
    ).toBeInTheDocument();
    const reason = within(dialog).getByLabelText("Motivo da reabertura");
    await waitFor(() => expect(reason).toHaveFocus());
    await user.click(within(dialog).getByRole("button", { name: "Reabrir safra" }));
    expect(await within(dialog).findByText("Informe o motivo da reabertura.")).toBeInTheDocument();
    await user.type(reason, "Errou ali");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir safra" }));
    expect(await within(dialog).findByText("Use pelo menos 10 caracteres.")).toBeInTheDocument();

    await user.clear(reason);
    await user.type(reason, "  Compra registrada depois ");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir safra" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(reopen.bodies[0]).toEqual({ reason: "Compra registrada depois" });
    expect(success).toHaveBeenCalledWith("Safra reaberta.");
    expect(await screen.findByText("Este fechamento foi reaberto")).toBeInTheDocument();
    expect(screen.getByText(/Reaberto em 12\/05\/2026 por Ana Souza. Motivo: Compra registrada depois./)).toBeInTheDocument();
    expect(screen.getByText("Fechamento reaberto. Você pode fechar a safra de novo.")).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Fechar safra de novo" })).toHaveAttribute(
      "href",
      `/comercial/fechamentos-de-safra/novo?safra=${POSITION_HARVEST_ID}`,
    );
    expect(screen.queryByRole("button", { name: "Mais ações do fechamento" })).not.toBeInTheDocument();
  });

  it("shows the API's refusal of a reopening in the dialog", async () => {
    const user = userEvent.setup();
    serveClosing(() => aClosing());
    serveClosings(() => [aClosing()]);
    serveReopen(() => ({
      status: 422,
      body: { error: { code: "harvest_closing_reopened", message: "Este fechamento já foi reaberto em 12/05/2026." } },
    }));
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    await user.click(await screen.findByRole("button", { name: "Mais ações do fechamento" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reabrir safra" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Motivo da reabertura"), "Erro no preço");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir safra" }));
    expect(await within(dialog).findByText("Este fechamento já foi reaberto em 12/05/2026.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("shows a reopened closing with the history and the closing in force", async () => {
    const reopened = aClosing({
      status: "reopened",
      reopened_at: "2026-05-12T12:00:00Z",
      reopened_by_name: null,
      reopen_reason: "Erro",
    });
    const inForce = aClosing({ id: "c2", closed_at: "2026-05-20T12:00:00Z", total_result: 7_000_000 });
    serveClosing(() => reopened);
    serveClosings(() => [inForce, reopened]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(await screen.findByText("Reaberto", { selector: "[data-slot=page-header-badges] *" })).toBeInTheDocument();
    expect(screen.getByText(/por Ex-membro/)).toBeInTheDocument();
    expect(await screen.findByText("Esta safra já tem outro fechamento em vigor.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o fechamento em vigor" })).toHaveAttribute("href", "/comercial/fechamentos-de-safra/c2");
    expect(screen.queryByRole("link", { name: "Fechar safra de novo" })).not.toBeInTheDocument();
    const history = screen.getByRole("table", { name: "Fechamentos da safra Soja 2025/26" });
    const rows = within(history).getAllByRole("row");
    expect(rows).toHaveLength(3);
    expect(rows[2]).toHaveAttribute("aria-current", "page");
    expect(within(rows[1] as HTMLElement).getByRole("link", { name: "Ver o fechamento de 20/05/2026" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows only what was kept of a reopened closing, with nothing to do about it", async () => {
    const none = { surplus_quantity: 0, surplus_price_per_sack: null, surplus_value: 0, surplus_status: null, surplus_movement_id: null };
    const reopened = aClosing({
      status: "reopened",
      reopened_at: "2026-05-12T12:00:00Z",
      reopened_by_name: "Ana Souza",
      reopen_reason: "Compra registrada depois",
      products: [
        aClosingProduct({
          ...none,
          missing_quantity: 20_799_000,
          tickets: TWO_TICKETS.map((ticket) => ({ ...ticket, refused: "lacks_entry" })),
        }),
        aClosingProduct({
          ...none,
          product_id: "01960000-0000-7000-8000-0000000000f9",
          product_name: "Milho",
          missing_quantity: 6_000_000,
          tickets: [],
        }),
        aClosingProduct({
          product_id: "01960000-0000-7000-8000-0000000000fa",
          product_name: "Trigo",
          surplus_status: "rejected",
          surplus_movement_id: null,
          surplus_rejection_code: "invalid",
        }),
      ],
    });
    serveClosing(() => reopened);
    serveClosings(() => [reopened]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);

    expect(await screen.findByText("Este fechamento foi reaberto")).toBeInTheDocument();
    expect(screen.getAllByText(/^Falta entrada:/).map((line) => text(line))).toEqual([
      "Falta entrada: 346,65 sc (20.799 kg)",
      "Falta entrada: 100,00 sc (6.000 kg)",
    ]);
    expect(screen.getByRole("table", { name: "Cargas que ficaram sem entrada, de Soja" })).toBeInTheDocument();
    expect(screen.getByText("Quando a safra foi fechada, o estoque da companhia estava negativo.")).toBeInTheDocument();
    expect(screen.getByText("O estoque não aceitou a quantidade da sobra.")).toBeInTheDocument();
    for (const instruction of [/registre a entrada/, /Registre a sobra à mão/, /^Cargas pesadas depois do fechamento/]) {
      expect(screen.queryByText(instruction)).not.toBeInTheDocument();
    }
    expect(screen.queryByRole("link", { name: "Registrar ajuste" })).not.toBeInTheDocument();
  });

  it("hides the reopening from a member who is not an owner", async () => {
    serveClosing(() => aClosing());
    serveClosings(() => [aClosing()]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />, { membership: restrictedTo("finance_report:read") });
    expect(await screen.findByRole("heading", { level: 1 })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais ações do fechamento" })).not.toBeInTheDocument();
    expect(
      await screen.findByText(
        "Cargas pesadas depois do fechamento não entram aqui: elas saem do estoque mesmo sem saldo. Se o estoque da companhia ficar negativo nesta safra, registre a entrada que falta ou um ajuste de estoque, ou peça a um dono para reabrir a safra e fechar de novo. Compra e ticket manual só entram com a safra reaberta.",
      ),
    ).toBeInTheDocument();
  });

  it("warns of the uncovered sales only while the harvest has no closing in force", async () => {
    const reopened = aClosing({ status: "reopened", reopened_at: "2026-05-12T12:00:00Z", reopen_reason: "Erro" });
    const label = "Faltam 500,00 sc para cobrir as vendas";
    const badge = async () => (await screen.findByText(label)).closest("[data-slot=badge]");

    serveClosing(() => aClosing());
    serveClosings(() => [aClosing()]);
    const closed = renderPage(<HarvestClosingPage id={CLOSING_ID} />);
    expect(await badge()).toHaveAttribute("data-variant", "secondary");
    closed.unmount();

    serveClosing(() => reopened);
    serveClosings(() => [reopened]);
    const open = renderPage(<HarvestClosingPage id={CLOSING_ID} />);
    expect(await badge()).toHaveAttribute("data-variant", "warning");
    open.unmount();

    serveClosings(() => [aClosing({ id: "c2" }), reopened]);
    renderPage(<HarvestClosingPage id={CLOSING_ID} />);
    await screen.findByText("Esta safra já tem outro fechamento em vigor.");
    expect(await badge()).toHaveAttribute("data-variant", "secondary");
  });

  it("shows a missing closing and refuses without the permission (AC-17)", async () => {
    serveClosing(() => ({ status: 404, body: { error: { code: "not_found", message: "Não encontrado." } } }));
    const { unmount } = renderPage(<HarvestClosingPage id={CLOSING_ID} />);
    expect(await screen.findByRole("heading", { name: "Fechamento não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para safras" })).toHaveAttribute("href", "/estoque/safras");
    unmount();

    renderPage(<HarvestClosingPage id={CLOSING_ID} />, { membership: restrictedTo("harvest_closing:create") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});

describe("rejectionText", () => {
  it("names each cause", () => {
    expect(rejectionText("invalid", "Soja", "Soja 2025/26")).toBe("O estoque não aceitou a quantidade da sobra.");
    expect(rejectionText("harvest_not_found", "Soja", "Soja 2025/26")).toBe("A safra Soja 2025/26 não existe mais no estoque.");
    expect(rejectionText("stock_locked", "Soja", "Soja 2025/26")).toBe("O estoque recusou a sobra.");
  });
});
