import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { API_URL } from "@/test/msw/http";
import { setViewportWidth } from "@/test/match-media";

import { aBuildingExport, aReadyExport, anExpiredExport, exportsPage } from "../test/factories";
import { renderExportsPage, serveExports } from "../test/helpers";
import { CompanyExportsPage } from "./company-exports-page";

const ready = aReadyExport();
const building = aBuildingExport();
const expired = anExpiredExport();

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("CompanyExportsPage", () => {
  it("shows the real title, the legal notice, and 3 skeleton rows while loading", async () => {
    serveExports([exportsPage([ready])]);
    renderExportsPage(<CompanyExportsPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Depois que uma companhia é apagada, o SCVC Sistemas não guarda mais os dados dela. O arquivo .zip é a sua cópia: baixe e guarde.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Guarde os XMLs das notas fiscais por 5 anos. É uma obrigação legal da empresa."),
    ).toBeInTheDocument();
    const trail = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(within(trail).getByRole("link", { name: "Companhias" })).toHaveAttribute("href", "/companhias");
    expect(screen.getAllByTestId("loading-row")).toHaveLength(3);

    expect(await screen.findByRole("table", { name: "Arquivos de dados das companhias apagadas" })).toBeInTheDocument();
  });

  it("lists each export with its situation, size, and dates, newest first as the API sends them", async () => {
    const queries = serveExports([exportsPage([ready, building, expired])]);
    renderExportsPage(<CompanyExportsPage />);

    const table = await screen.findByRole("table", { name: "Arquivos de dados das companhias apagadas" });
    const headers = within(table).getAllByRole("columnheader").map((cell) => cell.textContent);
    expect(headers).toEqual(["Companhia", "Situação", "Tamanho", "Pronto em", "Disponível até", "Ações"]);
    const [, readyRow, buildingRow, expiredRow] = within(table).getAllByRole("row");

    expect(readyRow).toHaveTextContent("Cerealista Antiga");
    expect(within(readyRow).getByText("Pronto")).toBeInTheDocument();
    expect(readyRow).toHaveTextContent("48,3 MB");
    expect(readyRow).toHaveTextContent("15/10/2026 15:02");
    expect(readyRow).toHaveTextContent("14/11/2026");
    expect(
      within(readyRow).getByRole("link", { name: "Baixar .zip de Cerealista Antiga, 48,3 MB" }),
    ).toHaveAttribute("href", `${API_URL}/company-exports/${ready.id}/download`);
    expect(within(readyRow).getByText("Baixar .zip")).toBeVisible();

    expect(within(buildingRow).getByText("Preparando")).toBeInTheDocument();
    expect(buildingRow).toHaveTextContent("Montando o arquivo. Isso pode levar alguns minutos.");
    expect(within(buildingRow).getAllByText("—")).toHaveLength(3);
    expect(within(buildingRow).queryByRole("link")).not.toBeInTheDocument();

    expect(within(expiredRow).getByText("Expirado")).toBeInTheDocument();
    expect(expiredRow).toHaveTextContent("O arquivo foi apagado em 09/09/2026.");
    expect(expiredRow).toHaveTextContent("10/08/2026 15:00");
    expect(within(expiredRow).getAllByText("—")).toHaveLength(1);
    expect(within(expiredRow).queryByRole("link")).not.toBeInTheDocument();

    expect(queries[0].get("page")).toBe("1");
    expect(queries[0].get("per_page")).toBe("100");
  });

  it("does not offer a ready file whose 30 days have passed on the page's clock", async () => {
    serveExports([exportsPage([aReadyExport({ expires_at: "2026-10-16T14:59:00Z" })])]);
    renderExportsPage(<CompanyExportsPage />);

    const table = await screen.findByRole("table");
    expect(within(table).getByText("Pronto")).toBeInTheDocument();
    expect(within(table).queryByRole("link")).not.toBeInTheDocument();
  });

  it("names the download by its visible text and the company, leaving out a size it does not know", async () => {
    serveExports([exportsPage([aReadyExport({ size_bytes: null })])]);
    renderExportsPage(<CompanyExportsPage />);

    const link = await screen.findByRole("link", { name: "Baixar .zip de Cerealista Antiga" });
    expect(link).toHaveTextContent(/^Baixar \.zip/);
  });

  it("shows the empty state with the way back to the companies", async () => {
    serveExports([exportsPage([])]);
    renderExportsPage(<CompanyExportsPage />);

    expect(await screen.findByRole("heading", { name: "Nenhum arquivo de dados" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Quando você pedir para apagar uma companhia, o arquivo com os dados dela aparece aqui.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar às companhias" })).toHaveAttribute("href", "/companhias");
  });

  it("shows the API's message with a retry when the list fails, and loads it on retry", async () => {
    serveExports([
      { status: 500, code: "internal", message: "Erro interno. Tente novamente." },
      exportsPage([ready]),
    ]);
    renderExportsPage(<CompanyExportsPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("table")).toHaveTextContent("Cerealista Antiga");
    expect(screen.queryByText("Erro interno. Tente novamente.")).not.toBeInTheDocument();
  });

  it("keeps the rows and shows the network message when a refresh cannot reach the server", async () => {
    serveExports([exportsPage([ready]), "network"]);
    const { queryClient } = renderExportsPage(<CompanyExportsPage />);
    await screen.findByRole("table");

    await queryClient.refetchQueries();

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    expect(screen.getByRole("table")).toHaveTextContent("Cerealista Antiga");
  });

  it("announces politely when a file being built becomes ready", async () => {
    serveExports([
      exportsPage([building]),
      exportsPage([aReadyExport({ id: building.id, company_name: building.company_name })]),
    ]);
    const { queryClient } = renderExportsPage(<CompanyExportsPage />);
    expect(await screen.findByText("Preparando")).toBeInTheDocument();

    await queryClient.refetchQueries();

    const status = await screen.findByText("O arquivo de Fazenda Santa Luzia está pronto.");
    expect(status).toHaveAttribute("role", "status");
    expect(
      screen.getByRole("link", { name: "Baixar .zip de Fazenda Santa Luzia, 48,3 MB" }),
    ).toBeInTheDocument();
  });

  it("does not announce a file that was already ready", async () => {
    serveExports([exportsPage([ready]), exportsPage([ready, building])]);
    const { queryClient } = renderExportsPage(<CompanyExportsPage />);
    await screen.findByText("Pronto");

    await queryClient.refetchQueries();

    expect(await screen.findByText("Preparando")).toBeInTheDocument();
    expect(screen.queryByText(/está pronto\./)).not.toBeInTheDocument();
  });

  it("shows list items on a phone, with the download at full width", async () => {
    setViewportWidth(360);
    serveExports([exportsPage([ready, building, expired])]);
    renderExportsPage(<CompanyExportsPage />);

    const list = await screen.findByRole("list", { name: "Arquivos de dados das companhias apagadas" });
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    const [readyItem, buildingItem, expiredItem] = within(list).getAllByRole("listitem");

    expect(readyItem).toHaveTextContent("Cerealista Antiga");
    expect(readyItem).toHaveTextContent("Pronto·48,3 MB");
    expect(readyItem).toHaveTextContent("Pronto em 15/10/2026 15:02");
    expect(readyItem).toHaveTextContent("Disponível até 14/11/2026");
    const link = within(readyItem).getByRole("link", { name: "Baixar .zip de Cerealista Antiga, 48,3 MB" });
    expect(link).toHaveClass("w-full", "h-11");

    expect(buildingItem).toHaveTextContent("Montando o arquivo. Isso pode levar alguns minutos.");
    expect(buildingItem).not.toHaveTextContent("Pronto em");
    expect(within(buildingItem).queryByRole("link")).not.toBeInTheDocument();

    expect(expiredItem).toHaveTextContent("O arquivo foi apagado em 09/09/2026.");
    expect(within(expiredItem).queryByRole("link")).not.toBeInTheDocument();
  });

  it("keeps the page in the URL and shows the pager only past 100 exports", async () => {
    const queries = serveExports([exportsPage([expired], { page: 2, total: 101 })]);
    renderExportsPage(<CompanyExportsPage />, { searchParams: "?pagina=2" });

    await screen.findByRole("table");
    await waitFor(() => expect(queries.at(-1)?.get("page")).toBe("2"));
    expect(screen.getByText("101–101 de 101")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ir para a página anterior" })).toBeInTheDocument();
  });

  it("hides the pager when every export fits in one page", async () => {
    serveExports([exportsPage([ready, building, expired])]);
    renderExportsPage(<CompanyExportsPage />);

    await screen.findByRole("table");
    expect(screen.queryByText("1–3 de 3")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ir para a próxima página" })).not.toBeInTheDocument();
  });
});
