import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aBuildingExport, aReadyExport, anExpiredExport, exportsPage } from "../test/factories";
import { renderExportsPage, serveExports } from "../test/helpers";
import { hideTab, showTab } from "../test/tab-visibility";
import { CompanyExportsPage } from "./company-exports-page";

const STILL_BUILDING =
  "Ainda estamos montando o arquivo. Avisamos por e-mail e WhatsApp quando estiver pronto.";
const building = aBuildingExport();
const otherBuilding = aBuildingExport({
  id: "01960000-0000-7000-8000-0000000000e4",
  company_name: "Fazenda Boa Vista",
});
const nowReady = aReadyExport({ id: building.id, company_name: building.company_name });
const otherNowReady = aReadyExport({ id: otherBuilding.id, company_name: otherBuilding.company_name });

const STEP = 15_000;

async function advance(ms: number) {
  await vi.advanceTimersByTimeAsync(ms);
}

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true, now: new Date("2026-10-16T15:00:00Z") });
});

afterEach(() => {
  showTab();
  vi.useRealTimers();
});

describe("CompanyExportsPage polling, with the real 15-second window", () => {
  it("asks the list again every 15 seconds and announces the file when it becomes ready", async () => {
    const queries = serveExports([exportsPage([building]), exportsPage([building]), exportsPage([nowReady])]);
    renderExportsPage(<CompanyExportsPage />);
    expect(await screen.findByText("Preparando")).toBeInTheDocument();
    expect(queries).toHaveLength(1);

    await advance(STEP - 1_000);
    expect(queries).toHaveLength(1);
    await advance(1_500);
    await waitFor(() => expect(queries).toHaveLength(2));
    expect(screen.getByText("Preparando")).toBeInTheDocument();
    expect(screen.queryByText(/está pronto\./)).not.toBeInTheDocument();

    await advance(STEP);
    const status = await screen.findByText("O arquivo de Fazenda Santa Luzia está pronto.");
    expect(status).toHaveAttribute("role", "status");
    expect(screen.getByText("Pronto")).toBeInTheDocument();
    expect(screen.queryByText("Montando o arquivo. Isso pode levar alguns minutos.")).not.toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Baixar .zip de Fazenda Santa Luzia, 48,3 MB" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();
  });

  it("stops asking once nothing is being built, even when the tab stays open for minutes", async () => {
    const queries = serveExports([exportsPage([building]), exportsPage([nowReady])]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findByText("Preparando");

    await advance(STEP + 500);
    await screen.findByText("O arquivo de Fazenda Santa Luzia está pronto.");
    const asked = queries.length;

    await advance(5 * 60_000);

    expect(queries).toHaveLength(asked);
  });

  it("asks only once when the only file is not going to be built", async () => {
    const queries = serveExports([exportsPage([aBuildingExport({ refusal: "Nada foi apagado." })])]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findByText("Não montado");

    await advance(12 * 60_000);

    expect(queries).toHaveLength(1);
    expect(screen.queryByText(STILL_BUILDING)).not.toBeInTheDocument();
  });

  it("announces every file that became ready in the same answer", async () => {
    serveExports([
      exportsPage([building, otherBuilding]),
      exportsPage([nowReady, otherNowReady]),
    ]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findAllByText("Preparando");

    await advance(STEP + 500);

    await waitFor(() => {
      const text = screen.getAllByRole("status").map((node) => node.textContent ?? "").join("|");
      expect(text).toContain("O arquivo de Fazenda Santa Luzia está pronto.");
      expect(text).toContain("O arquivo de Fazenda Boa Vista está pronto.");
    });
  });

  it("keeps the other file building and announces only the one that became ready", async () => {
    const queries = serveExports([
      exportsPage([building, otherBuilding]),
      exportsPage([nowReady, otherBuilding]),
      exportsPage([nowReady, otherBuilding]),
    ]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findAllByText("Preparando");

    await advance(STEP + 500);
    await screen.findByText("O arquivo de Fazenda Santa Luzia está pronto.");

    expect(screen.queryByText("O arquivo de Fazenda Boa Vista está pronto.")).not.toBeInTheDocument();
    expect(screen.getAllByText("Preparando")).toHaveLength(1);
    await advance(STEP);
    await waitFor(() => expect(queries.length).toBeGreaterThanOrEqual(3));
  });

  it("stops after 10 minutes with the module's promise and Atualizar, leaving the rows as they are", async () => {
    const queries = serveExports([exportsPage([building])]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findByText("Preparando");

    for (let ask = 2; ask <= 20; ask += 1) {
      await advance(STEP);
      await waitFor(() => expect(queries).toHaveLength(ask));
    }
    expect(screen.queryByText(STILL_BUILDING)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();

    for (let ask = 21; ask <= 41; ask += 1) {
      await advance(STEP);
      await waitFor(() => expect(queries).toHaveLength(ask));
    }

    expect(await screen.findByText(STILL_BUILDING)).toHaveAttribute("role", "status");
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(screen.getByText("Preparando")).toBeInTheDocument();
    expect(screen.getByText("Montando o arquivo. Isso pode levar alguns minutos.")).toBeInTheDocument();

    await advance(10 * 60_000);

    expect(queries).toHaveLength(41);
  }, 60_000);

  it("does not claim a delivery before the 10 minutes pass", async () => {
    serveExports([exportsPage([building])]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findByText("Preparando");

    await advance(5 * 60_000);

    expect(screen.queryByText(/Avisamos por e-mail e WhatsApp/)).not.toBeInTheDocument();
    expect(screen.queryByText(/avisamos/i)).not.toBeInTheDocument();
  });

  it("pauses while the tab is hidden and asks again, right away, when it comes back", async () => {
    const queries = serveExports([exportsPage([building])]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findByText("Preparando");
    expect(queries).toHaveLength(1);

    hideTab();
    await advance(4 * STEP);
    expect(queries).toHaveLength(1);

    showTab();
    await waitFor(() => expect(queries).toHaveLength(2));
    await advance(STEP + 500);
    await waitFor(() => expect(queries).toHaveLength(3));
  });

  it("does not spend the 10 minutes while the tab is hidden", async () => {
    const queries = serveExports([exportsPage([building])]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findByText("Preparando");

    hideTab();
    await advance(20 * 60_000);
    showTab();
    await waitFor(() => expect(queries).toHaveLength(2));

    expect(screen.queryByText(STILL_BUILDING)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();
  });

  it("refreshes the list when the window regains focus even with nothing being built", async () => {
    const queries = serveExports([
      exportsPage([aReadyExport()]),
      exportsPage([anExpiredExport({ id: aReadyExport().id, company_name: "Cerealista Antiga" })]),
    ]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findByRole("link", { name: /Baixar \.zip de Cerealista Antiga/ });

    hideTab();
    showTab();

    await waitFor(() => expect(queries).toHaveLength(2));
    expect(await screen.findByText("Expirado")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Baixar/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/está pronto\./)).not.toBeInTheDocument();
  });

  it("keeps the rows, shows the error above them, and keeps asking when one poll fails", async () => {
    serveExports([
      exportsPage([building]),
      { status: 500, code: "internal", message: "Erro interno. Tente novamente." },
      exportsPage([nowReady]),
    ]);
    renderExportsPage(<CompanyExportsPage />);
    await screen.findByText("Preparando");

    await advance(STEP + 500);
    const alert = await screen.findByText("Erro interno. Tente novamente.");
    const table = screen.getByRole("table");
    expect(table).toHaveTextContent("Fazenda Santa Luzia");
    expect(alert.compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(within(alert.closest("[role='status']") as HTMLElement).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();

    await advance(STEP + 500);

    expect(await screen.findByText("O arquivo de Fazenda Santa Luzia está pronto.")).toBeInTheDocument();
    expect(screen.queryByText("Erro interno. Tente novamente.")).not.toBeInTheDocument();
  });

  it("removes the button of a ready file when its 30 days pass on the page's clock, keeping the badge until the next refresh", async () => {
    vi.setSystemTime(new Date("2026-10-16T14:58:30Z"));
    serveExports([exportsPage([aReadyExport({ expires_at: "2026-10-16T14:59:00Z" })])]);
    renderExportsPage(<CompanyExportsPage />);
    const link = await screen.findByRole("link", { name: /Baixar \.zip de Cerealista Antiga/ });
    expect(link).toBeInTheDocument();

    await advance(60_000);

    await waitFor(() => expect(screen.queryByRole("link", { name: /Baixar/ })).not.toBeInTheDocument());
    expect(screen.getByText("Pronto")).toBeInTheDocument();
    expect(screen.queryByText("Expirado")).not.toBeInTheDocument();
  });
});
