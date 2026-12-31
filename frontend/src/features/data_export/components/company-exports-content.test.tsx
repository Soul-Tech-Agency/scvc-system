import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";

import { aBuildingExport, aReadyExport, anExpiredExport, exportsPage } from "../test/factories";
import { renderExportsPage, serveExports } from "../test/helpers";
import { CompanyExportsPage } from "./company-exports-page";

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

const REFUSAL =
  "Esta companhia tem dados demais para um arquivo só, por isso ele não foi montado. Nada foi apagado. Fale com o suporte.";

async function rowOf(name: string) {
  const table = await screen.findByRole("table", { name: "Arquivos de dados das companhias apagadas" });
  const row = within(table)
    .getAllByRole("row")
    .find((candidate) => candidate.textContent?.includes(name));
  if (!row) throw new Error(`no row for ${name}`);
  return row;
}

describe("CompanyExportsPage structure", () => {
  it("ends the breadcrumb on the page itself and links its first step to the companies", async () => {
    serveExports([exportsPage([aReadyExport()])]);
    renderExportsPage(<CompanyExportsPage />);

    const trail = await screen.findByRole("navigation", { name: "Trilha de navegação" });
    expect(within(trail).getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Companhias",
      "Dados exportados",
    ]);
    expect(within(trail).getByText("Dados exportados")).toHaveAttribute("aria-current", "page");
    expect(within(trail).getByRole("link", { name: "Companhias" })).toHaveAttribute("href", "/companhias");
  });

  it("gives each situation a word and a decorative icon, never the color alone", async () => {
    serveExports([exportsPage([aReadyExport(), aBuildingExport(), anExpiredExport()])]);
    renderExportsPage(<CompanyExportsPage />);

    const table = await screen.findByRole("table");
    for (const word of ["Pronto", "Preparando", "Expirado"]) {
      const badge = within(table).getByText(word);
      const icon = badge.querySelector("svg");
      expect(icon).not.toBeNull();
      expect(icon).toHaveAttribute("aria-hidden", "true");
    }
  });

  it("gives the download column a hidden header and the table a hidden caption", async () => {
    serveExports([exportsPage([aReadyExport()])]);
    renderExportsPage(<CompanyExportsPage />);

    const table = await screen.findByRole("table", { name: "Arquivos de dados das companhias apagadas" });
    const header = within(table).getByRole("columnheader", { name: "Ações" });
    expect(header.querySelector(".sr-only")).not.toBeNull();
    expect(table.querySelector("caption")).toHaveClass("sr-only");
  });
});

describe("CompanyExportsPage dates, in Brasília time", () => {
  it("shows the day and hour of Brasília when the instant is already the next day in UTC", async () => {
    serveExports([
      exportsPage([
        aReadyExport({ ready_at: "2026-10-16T02:30:00Z", expires_at: "2026-11-15T02:30:00Z" }),
        anExpiredExport({ ready_at: "2026-08-10T02:05:00Z", expires_at: "2026-09-10T02:05:00Z" }),
      ]),
    ]);
    renderExportsPage(<CompanyExportsPage />);

    const readyRow = await rowOf("Cerealista Antiga");
    expect(readyRow).toHaveTextContent("15/10/2026 23:30");
    expect(readyRow).toHaveTextContent("14/11/2026");
    expect(readyRow).not.toHaveTextContent("16/10/2026");
    const expiredRow = await rowOf("Fazenda Velha");
    expect(expiredRow).toHaveTextContent("09/08/2026 23:05");
    expect(expiredRow).toHaveTextContent("O arquivo foi apagado em 09/09/2026.");
  });

  it("keeps the same day in the phone's list items", async () => {
    setViewportWidth(360);
    serveExports([
      exportsPage([
        aReadyExport({ ready_at: "2026-10-16T02:30:00Z", expires_at: "2026-11-15T02:30:00Z" }),
        anExpiredExport({ expires_at: "2026-09-10T02:05:00Z" }),
      ]),
    ]);
    renderExportsPage(<CompanyExportsPage />);

    const list = await screen.findByRole("list", { name: "Arquivos de dados das companhias apagadas" });
    const [readyItem, expiredItem] = within(list).getAllByRole("listitem");
    expect(readyItem).toHaveTextContent("Pronto em 15/10/2026 23:30");
    expect(readyItem).toHaveTextContent("Disponível até 14/11/2026");
    expect(expiredItem).toHaveTextContent("O arquivo foi apagado em 09/09/2026.");
    expect(expiredItem).toHaveTextContent("Disponível até 09/09/2026");
  });

  it("marks each date as a time element with the instant the API sent", async () => {
    serveExports([exportsPage([aReadyExport()])]);
    renderExportsPage(<CompanyExportsPage />);

    const row = await rowOf("Cerealista Antiga");
    const times = row.querySelectorAll("time");
    expect([...times].map((node) => node.getAttribute("datetime"))).toEqual([
      "2026-10-15T18:02:00Z",
      "2026-11-14T18:02:00Z",
    ]);
  });
});

describe("CompanyExportsPage file sizes", () => {
  it.each([
    [310 * 1024, "310 KB"],
    [1_258_291, "1,2 MB"],
    [50_646_221, "48,3 MB"],
    [1_073_741_824, "1.024,0 MB"],
  ])("shows %d bytes as %s", async (bytes, text) => {
    serveExports([exportsPage([aReadyExport({ size_bytes: bytes })])]);
    renderExportsPage(<CompanyExportsPage />);

    const row = await rowOf("Cerealista Antiga");
    expect(row).toHaveTextContent(text);
    expect(
      within(row).getByRole("link", { name: `Baixar .zip de Cerealista Antiga, ${text}` }),
    ).toBeInTheDocument();
  });

  it("never shows a size of 1.024 KB for a file just under 1 MB (known defect in formatFileSize, spec 7.11)", async () => {
    serveExports([exportsPage([aReadyExport({ size_bytes: 1_048_575 })])]);
    renderExportsPage(<CompanyExportsPage />);

    const row = await rowOf("Cerealista Antiga");
    expect(row).not.toHaveTextContent("1.024 KB");
  });
});

describe("CompanyExportsPage odd rows", () => {
  it("shows a ready file with no expiry as a row without a download", async () => {
    serveExports([exportsPage([aReadyExport({ expires_at: null })])]);
    renderExportsPage(<CompanyExportsPage />);

    const row = await rowOf("Cerealista Antiga");
    expect(within(row).getByText("Pronto")).toBeInTheDocument();
    expect(within(row).queryByRole("link")).not.toBeInTheDocument();
  });

  it("hides the 'apagado' line of an expired file whose date is unknown", async () => {
    serveExports([exportsPage([anExpiredExport({ expires_at: null })])]);
    renderExportsPage(<CompanyExportsPage />);

    const row = await rowOf("Fazenda Velha");
    expect(within(row).getByText("Expirado")).toBeInTheDocument();
    expect(row).not.toHaveTextContent("O arquivo foi apagado");
    expect(row).not.toHaveTextContent("Invalid");
  });

  it("offers nothing to click for a file that is still being built, on a phone too", async () => {
    setViewportWidth(360);
    serveExports([exportsPage([aBuildingExport()])]);
    renderExportsPage(<CompanyExportsPage />);

    const list = await screen.findByRole("list", { name: "Arquivos de dados das companhias apagadas" });
    const item = within(list).getByRole("listitem");
    expect(item).toHaveTextContent("Preparando");
    expect(item).not.toHaveTextContent("·");
    expect(item).not.toHaveTextContent("Disponível até");
    expect(within(item).queryByRole("link")).not.toBeInTheDocument();
    expect(within(item).queryByRole("button")).not.toBeInTheDocument();
  });

  it("says why a file is not going to be built, instead of that it is being prepared", async () => {
    serveExports([exportsPage([aBuildingExport({ refusal: REFUSAL })])]);
    renderExportsPage(<CompanyExportsPage />);

    const row = await rowOf("Fazenda Santa Luzia");
    expect(within(row).getByText("Não montado")).toBeInTheDocument();
    expect(within(row).getByText(REFUSAL)).toBeInTheDocument();
    expect(row).not.toHaveTextContent("Preparando");
    expect(row).not.toHaveTextContent("Isso pode levar alguns minutos");
    expect(within(row).queryByRole("link")).not.toBeInTheDocument();
  });

  it("says why a file is not going to be built on a phone too", async () => {
    setViewportWidth(360);
    serveExports([exportsPage([aBuildingExport({ refusal: REFUSAL })])]);
    renderExportsPage(<CompanyExportsPage />);

    const list = await screen.findByRole("list", { name: "Arquivos de dados das companhias apagadas" });
    const item = within(list).getByRole("listitem");
    expect(item).toHaveTextContent("Não montado");
    expect(item).toHaveTextContent(REFUSAL);
    expect(item).not.toHaveTextContent("Preparando");
  });

  it("writes a company name as plain text, never as markup", async () => {
    const name = '<img src=x onerror="alert(1)"> & "Cia"';
    serveExports([exportsPage([aReadyExport({ company_name: name })])]);
    renderExportsPage(<CompanyExportsPage />);

    const row = await rowOf("Cia");
    expect(row.querySelector("img")).toBeNull();
    expect(row).toHaveTextContent(name);
    expect(within(row).getByRole("link", { name: `Baixar .zip de ${name}, 48,3 MB` })).toBeInTheDocument();
  });

  it("lets a very long name without spaces break instead of widening the row", async () => {
    const name = "CooperativaAgroindustrialDosProdutoresRuraisDoValeDoRioGrandeLtdaCooperativaAgroindustrial";
    serveExports([exportsPage([aReadyExport({ company_name: name })])]);
    renderExportsPage(<CompanyExportsPage />);

    const row = await rowOf(name);
    const label = within(row).getAllByText(name)[0];
    expect(label.className).toContain("wrap-anywhere");
  });

  it("links to the download of each ready file by its own id and names the company", async () => {
    serveExports([
      exportsPage([
        aReadyExport(),
        aReadyExport({ id: "01960000-0000-7000-8000-0000000000f1", company_name: "Fazenda Dois Irmãos" }),
      ]),
    ]);
    renderExportsPage(<CompanyExportsPage />);

    const links = await screen.findAllByRole("link", { name: /^Baixar \.zip de / });
    expect(links.map((link) => link.getAttribute("href"))).toEqual([
      "http://api.test/company-exports/01960000-0000-7000-8000-0000000000e1/download",
      "http://api.test/company-exports/01960000-0000-7000-8000-0000000000f1/download",
    ]);
    expect(screen.queryByRole("button", { name: /Baixar/ })).not.toBeInTheDocument();
    for (const link of links) {
      expect(link).not.toHaveAttribute("download");
      expect(link).not.toHaveAttribute("target");
    }
  });
});

describe("CompanyExportsPage failures", () => {
  it("shows the offline message with a retry when the first read cannot reach the server", async () => {
    serveExports(["network", exportsPage([aReadyExport()])]);
    renderExportsPage(<CompanyExportsPage />);

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("table")).toHaveTextContent("Cerealista Antiga");
    expect(
      screen.queryByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).not.toBeInTheDocument();
  });

  it("shows the API's message when the user is not allowed to list, without a permission screen", async () => {
    serveExports([
      { status: 403, code: "forbidden", message: "Você não tem permissão para esta ação." },
    ]);
    renderExportsPage(<CompanyExportsPage />);

    expect(await screen.findByText("Você não tem permissão para esta ação.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeInTheDocument();
  });

  it("keeps the legal notice and the title visible in every state", async () => {
    serveExports([{ status: 500, code: "internal", message: "Erro interno. Tente novamente." }]);
    renderExportsPage(<CompanyExportsPage />);

    await screen.findByText("Erro interno. Tente novamente.");
    expect(
      screen.getByText("Guarde os XMLs das notas fiscais por 5 anos. É uma obrigação legal da empresa."),
    ).toBeInTheDocument();
  });
});
