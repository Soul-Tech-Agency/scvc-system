import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aBuildingExport, aReadyExport, exportsPage } from "../test/factories";
import { renderExportsPage, serveExports } from "../test/helpers";
import { CompanyExportsPage } from "./company-exports-page";

vi.mock("@/lib/wait-window", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/wait-window")>()),
  LONG_JOB_WINDOW: { intervalMs: 40, maxTries: 2 },
}));

const STILL_BUILDING =
  "Ainda estamos montando o arquivo. Avisamos por e-mail e WhatsApp quando estiver pronto.";
const building = aBuildingExport();
const THIRTY_DAYS_MS = 30 * 24 * 60 * 60 * 1000;
const nowReady = aReadyExport({
  id: building.id,
  company_name: building.company_name,
  expires_at: new Date(Date.now() + THIRTY_DAYS_MS).toISOString(),
});

describe("CompanyExportsPage while a file is being built", () => {
  it("asks again until the window ends, then offers Atualizar with the module's promise", async () => {
    const queries = serveExports([exportsPage([building])]);
    renderExportsPage(<CompanyExportsPage />);

    expect(await screen.findByText("Preparando")).toBeInTheDocument();
    expect(screen.queryByText(STILL_BUILDING)).not.toBeInTheDocument();

    expect(await screen.findByText(STILL_BUILDING)).toHaveAttribute("role", "status");
    expect(queries).toHaveLength(3);
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(screen.getByText("Preparando")).toBeInTheDocument();
  });

  it("asks the list once more on Atualizar and keeps the focus while the file is still being built", async () => {
    const queries = serveExports([exportsPage([building])]);
    renderExportsPage(<CompanyExportsPage />);
    const refresh = await screen.findByRole("button", { name: "Atualizar" });

    await userEvent.click(refresh);

    await waitFor(() => expect(queries).toHaveLength(4));
    await new Promise((resolve) => setTimeout(resolve, 150));
    expect(queries).toHaveLength(4);
    expect(screen.getByText(STILL_BUILDING)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar" })).toHaveFocus();
  });

  it("shows the file, announces it, and moves the focus to the title when Atualizar finds it ready", async () => {
    serveExports([
      exportsPage([building]),
      exportsPage([building]),
      exportsPage([building]),
      exportsPage([nowReady]),
    ]);
    renderExportsPage(<CompanyExportsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Atualizar" }));

    expect(await screen.findByText("O arquivo de Fazenda Santa Luzia está pronto.")).toHaveAttribute(
      "role",
      "status",
    );
    expect(screen.queryByText(STILL_BUILDING)).not.toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Baixar .zip de Fazenda Santa Luzia, 48,3 MB" }),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Dados exportados" })).toHaveFocus(),
    );
  });
});
