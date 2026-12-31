import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  APPLICATION_ID,
  DISPERSE_ID,
  MOVEMENT_ID,
  PLANTING_ID,
  anApplication,
  anItem,
  renderPage,
  serveApplication,
  withStatus,
} from "../test/helpers";
import { ApplicationPage } from "./application-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const posted = anApplication();
const rejected = withStatus(
  anApplication({
    stock_rejection: "insufficient_stock",
    rejected_product_id: DISPERSE_ID,
    rejected_product_name: "Disperse",
    items: [anItem({ cost: null, movement_id: null })],
  }),
  "rejected",
);

describe("ApplicationPage", () => {
  it("shows a posted application: the status, the details, the products and how to fix it", async () => {
    serveApplication(() => ({ ...posted, machine_name: "Trator azul" }));
    renderPage(<ApplicationPage id={APPLICATION_ID} />);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Aplicação de 10/11/2025 no Talhão A" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Trator azul")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Situação: Lançada no estoque" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Os produtos saíram do estoque da fazenda em 10/11/2025 e custaram R$ 500,00. Esse custo conta no Talhão A em Soja 2025/26.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Talhão A · Paraúna" })).toHaveAttribute("href", `/lavoura/plantios/${PLANTING_ID}`);
    expect(screen.getByText("10/11/2025 a 11/11/2025")).toBeInTheDocument();
    expect(screen.getByText("10,00 (cada uma cobre 24,20 ha)")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Produtos da aplicação" });
    expect(within(table).getByText("100 ml por alq. paulista")).toBeInTheDocument();
    expect(within(table).getByText("1 L")).toBeInTheDocument();
    expect(within(table).getByText("10 L")).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: "Ver o movimento" })).toHaveAttribute(
      "href",
      `/estoque/movimentos/${MOVEMENT_ID}`,
    );
    expect(screen.getByRole("button", { name: "Cancelar aplicação" })).toBeInTheDocument();
    expect(screen.getByText(/Uma aplicação não muda depois de registrada/)).toBeInTheDocument();
  });

  it("marks a product without cost in the stock", async () => {
    serveApplication(() => anApplication({ cost: 0, items: [anItem({ cost: 0 })] }));
    renderPage(<ApplicationPage id={APPLICATION_ID} />);
    expect((await screen.findAllByText("Sem custo no estoque")).length).toBeGreaterThan(0);
  });

  it("explains a refusal and lança de novo, then waits for the stock", async () => {
    const success = vi.spyOn(notify, "success");
    let current = rejected;
    serveApplication(() => current);
    server.use(
      http.post("/field-applications/{id}/resend", ({ response }) => {
        current = withStatus({ ...rejected, stock_rejection: null }, "requested");
        return response(200).json({ data: current });
      }),
    );
    renderPage(<ApplicationPage id={APPLICATION_ID} />);

    expect(await screen.findByRole("heading", { name: "Situação: Recusada pelo estoque" })).toBeInTheDocument();
    expect(screen.getByText("Saldo insuficiente de Disperse no estoque.")).toBeInTheDocument();
    expect(screen.getByText("Registre a entrada do produto no estoque e lance de novo.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver movimentos do produto" })).toHaveAttribute(
      "href",
      `/estoque/movimentos?produto=${DISPERSE_ID}&safra=todas`,
    );
    expect(screen.getAllByText("ainda sem custo").length).toBeGreaterThan(0);
    await userEvent.click(screen.getByRole("button", { name: "Lançar de novo" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Aplicação enviada de novo ao estoque."));
    expect(await screen.findByRole("heading", { name: "Situação: Aguardando o estoque" })).toBeInTheDocument();
  });

  it("says which month is closed and who reopens it, in the refusal and in the refused cancelation", async () => {
    serveApplication(() => ({ ...rejected, stock_rejection: "period_closed" }));
    const refused = renderPage(<ApplicationPage id={APPLICATION_ID} />);
    expect(
      await screen.findByText("O mês 11/2025 estava fechado. Se ainda estiver, um dono precisa reabrir o mês antes. Depois, lance de novo."),
    ).toBeInTheDocument();
    refused.unmount();

    serveApplication(() => anApplication({ stock_rejection: "period_closed" }));
    renderPage(<ApplicationPage id={APPLICATION_ID} />);
    expect(
      await screen.findByText(
        "O mês 11/2025 estava fechado. Se ainda estiver, um dono precisa reabrir o mês antes. A aplicação continua lançada. Tente cancelar de novo.",
      ),
    ).toBeInTheDocument();
  });

  it("sends who can't post in the stock to someone who can", async () => {
    serveApplication(() => rejected);
    renderPage(<ApplicationPage id={APPLICATION_ID} />, {
      membership: restrictedTo("field_application:read", "field_application:create"),
    });
    expect(await screen.findByText("Peça a quem lança no estoque a entrada do produto; depois lance de novo.")).toBeInTheDocument();
    expect(screen.queryByText(/Registre a entrada do produto/)).not.toBeInTheDocument();
  });

  it("keeps the refusal on the page when the balance is still short", async () => {
    serveApplication(() => rejected);
    server.use(
      http.post("/field-applications/{id}/resend", ({ response }) =>
        response(422).json({
          error: { code: "insufficient_stock", message: "Saldo insuficiente de Disperse no estoque.", field: null },
        }),
      ),
    );
    renderPage(<ApplicationPage id={APPLICATION_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Lançar de novo" }));
    expect(await screen.findByRole("heading", { name: "Situação: Recusada pelo estoque" })).toBeInTheDocument();
    expect(screen.getByText("Saldo insuficiente de Disperse no estoque.")).toBeInTheDocument();
  });

  it("cancels a refused one at once", async () => {
    const success = vi.spyOn(notify, "success");
    let current = rejected;
    serveApplication(() => current);
    server.use(
      http.post("/field-applications/{id}/cancel", ({ response }) => {
        current = withStatus(rejected, "canceled");
        return response(200).json({ data: current });
      }),
    );
    renderPage(<ApplicationPage id={APPLICATION_ID} />);

    await userEvent.click((await screen.findAllByRole("button", { name: "Cancelar aplicação" }))[0] ?? document.body);
    const dialog = await screen.findByRole("alertdialog", { name: "Cancelar a aplicação de 10/11/2025 no Talhão A?" });
    expect(within(dialog).getByText(/Nada saiu do estoque/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar aplicação" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Aplicação cancelada."));
    expect(await screen.findByRole("heading", { name: "Situação: Cancelada" })).toBeInTheDocument();
    expect(screen.getByText(/Ela foi cancelada antes de sair do estoque/)).toBeInTheDocument();
  });

  it("keeps the dialog open with the reason when the stock has not answered yet", async () => {
    serveApplication(() => posted);
    server.use(
      http.post("/field-applications/{id}/cancel", ({ response }) =>
        response(422).json({
          error: {
            code: "application_awaiting_stock",
            message: "Aguarde o estoque responder antes de cancelar a aplicação.",
            field: null,
          },
        }),
      ),
    );
    renderPage(<ApplicationPage id={APPLICATION_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar aplicação" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar aplicação" }));
    expect(
      await within(dialog).findByText("Aguarde o estoque responder antes de cancelar a aplicação."),
    ).toBeInTheDocument();
  });

  it("says why the stock refused the cancellation", async () => {
    serveApplication(() => anApplication({ stock_rejection: "movement_not_found" }));
    renderPage(<ApplicationPage id={APPLICATION_ID} />);
    expect(await screen.findByRole("heading", { name: "Situação: O estoque não desfez a saída" })).toBeInTheDocument();
    expect(
      screen.getByText(/O estoque não encontrou as saídas desta aplicação. O cancelamento não foi feito./),
    ).toBeInTheDocument();
  });

  it("tells a canceled application with exits went back to the stock", async () => {
    serveApplication(() => withStatus(posted, "canceled"));
    renderPage(<ApplicationPage id={APPLICATION_ID} />);
    expect(await screen.findByText(/Os produtos voltaram ao estoque da fazenda/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancelar aplicação" })).not.toBeInTheDocument();
  });

  it("hides the actions without their permissions", async () => {
    serveApplication(() => rejected);
    renderPage(<ApplicationPage id={APPLICATION_ID} />, { membership: restrictedTo("field_application:read") });
    expect(await screen.findByText("Saldo insuficiente de Disperse no estoque.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Lançar de novo" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancelar aplicação" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Talhão A · Paraúna" })).not.toBeInTheDocument();
  });

  it("shows the not-found state", async () => {
    server.use(
      http.get("/field-applications/{id}", ({ response }) =>
        response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
      ),
    );
    renderPage(<ApplicationPage id={APPLICATION_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para aplicações" })).toHaveAttribute("href", "/lavoura/aplicacoes");
  });
});
