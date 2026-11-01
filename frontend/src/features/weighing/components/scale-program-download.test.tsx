import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, delay, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";
import { KindGate } from "@/components/shared/kind-gate";

import { aScale } from "../test/factories";
import { renderPage, serveMe, serveScaleProgram, serveScales } from "../test/helpers";
import type { ScaleProgram } from "../api/scale-program";
import { ScalesPage } from "./scales-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SHA = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
const FILE = "scvc-balanca_1.2.0_x64-setup.exe";
const URL_ = `https://downloads.example.com/scale-app/1.2.0/${FILE}`;
const available: ScaleProgram = { status: "available", version: "1.2.0", file: FILE, url: URL_, sha256: SHA };
const BUTTON = "Baixar programa da balança";

function failWith(status: number, code: string) {
  const requests: string[] = [];
  server.use(
    rawHttp.get(`${API_URL}/scale-program`, () => {
      requests.push("scale-program");
      return HttpResponse.json(errorBody(code, "Falhou."), { status });
    }),
  );
  return requests;
}

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: BUTTON }));
  return screen.findByRole("dialog", { name: "Programa da balança" });
}

describe("ScaleProgramDownload", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
  });

  it("shows no button and asks nothing but the API when it is not configured (AC-4)", async () => {
    serveScales([aScale()]);
    const served = serveScaleProgram({ status: "not_configured" });
    renderPage(<ScalesPage />);

    await screen.findByRole("table", { name: "Lista de balanças" });
    await waitFor(() => expect(served.queries).toHaveLength(1));
    expect(screen.queryByRole("button", { name: BUTTON })).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("does not draw the button until the first answer arrives, and the list does not wait for it (AC-6)", async () => {
    serveScales([aScale()]);
    server.use(
      rawHttp.get(`${API_URL}/scale-program`, async () => {
        await delay(400);
        return HttpResponse.json({ data: available });
      }),
    );
    renderPage(<ScalesPage />);

    await screen.findByRole("table", { name: "Lista de balanças" });
    expect(screen.queryByRole("button", { name: BUTTON })).not.toBeInTheDocument();
    expect(await screen.findByRole("button", { name: BUTTON })).toBeInTheDocument();
  });

  it("shows version, SHA-256, the note and a link to the installer when available (AC-1, AC-2, AC-11)", async () => {
    serveScales([aScale()]);
    serveScaleProgram(available);
    renderPage(<ScalesPage />);

    const dialog = await openDialog();
    expect(await within(dialog).findByText("Versão 1.2.0")).toBeInTheDocument();
    expect(within(dialog).getByText(SHA)).toBeInTheDocument();
    expect(within(dialog).getByText(`Get-FileHash .\\${FILE}`)).toBeInTheDocument();
    expect(within(dialog).getByText(/Só para Windows 10 ou mais novo, de 64 bits\./)).toBeInTheDocument();
    expect(within(dialog).getByText(/ainda não é assinado/)).toBeInTheDocument();
    const link = within(dialog).getByRole("link", {
      name: "Baixar programa da balança, versão 1.2.0, para Windows",
    });
    expect(link).toHaveAttribute("href", URL_);
    expect(link).toHaveAttribute("download");
    expect(link).toHaveAttribute("rel", "noopener");
  });

  it("asks the API again when the dialog opens (AC-12)", async () => {
    serveScales([aScale()]);
    const served = serveScaleProgram(available);
    renderPage(<ScalesPage />);

    await screen.findByRole("button", { name: BUTTON });
    await waitFor(() => expect(served.queries).toHaveLength(1));
    await openDialog();
    await waitFor(() => expect(served.queries).toHaveLength(2));
  });

  it("copies the SHA-256 and says so", async () => {
    serveScales([aScale()]);
    serveScaleProgram(available);
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
    renderPage(<ScalesPage />);

    await user.click(await screen.findByRole("button", { name: BUTTON }));
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    await user.click(await within(dialog).findByRole("button", { name: "Copiar o SHA-256 do instalador" }));
    expect(writeText).toHaveBeenCalledWith(SHA);
    expect(await within(dialog).findByRole("button", { name: "Copiado o SHA-256 do instalador" })).toBeInTheDocument();
    expect(within(dialog).getByRole("status")).toHaveTextContent("SHA-256 copiado.");
  });

  it("says it is not an error when nothing was published, with no download and no SHA-256 (AC-13)", async () => {
    serveScales([aScale()]);
    serveScaleProgram({ status: "not_published" });
    renderPage(<ScalesPage />);

    const dialog = await openDialog();
    expect(await within(dialog).findByText("Ainda não há programa publicado")).toBeInTheDocument();
    expect(within(dialog).getByText("Peça ao suporte para publicar a primeira versão.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("link", { name: /Baixar/ })).not.toBeInTheDocument();
    expect(within(dialog).queryByText("SHA-256 do instalador")).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
  });

  it("treats an available answer without its fields as a read error", async () => {
    serveScales([aScale()]);
    server.use(
      rawHttp.get(`${API_URL}/scale-program`, () => HttpResponse.json({ data: { status: "available", version: "1.2.0" } })),
    );
    renderPage(<ScalesPage />);

    const dialog = await openDialog();
    expect(await within(dialog).findByText("Não foi possível ver a versão do programa")).toBeInTheDocument();
    expect(within(dialog).queryByRole("link", { name: /Baixar/ })).not.toBeInTheDocument();
    expect(within(dialog).queryByText("SHA-256 do instalador")).not.toBeInTheDocument();
  });

  it("hides the cached version, SHA-256 and link when the refresh on open fails (AC-12)", async () => {
    serveScales([aScale()]);
    serveScaleProgram(available);
    renderPage(<ScalesPage />);

    await userEvent.click(await screen.findByRole("button", { name: BUTTON }));
    server.use(rawHttp.get(`${API_URL}/scale-program`, () => HttpResponse.json(errorBody("gateway_error", "x"), { status: 502 })));
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    await userEvent.click(within(dialog).getAllByRole("button", { name: "Fechar" })[0]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("button", { name: BUTTON }));
    const reopened = await screen.findByRole("dialog", { name: "Programa da balança" });
    expect(await within(reopened).findByText("Não foi possível ver a versão do programa")).toBeInTheDocument();
    expect(within(reopened).queryByText("SHA-256 do instalador")).not.toBeInTheDocument();
    expect(within(reopened).queryByText(/Versão 1.2.0/)).not.toBeInTheDocument();
    expect(within(reopened).queryByRole("link", { name: /Baixar/ })).not.toBeInTheDocument();
  });

  it("announces the loaded program and tells the failure to copy", async () => {
    serveScales([aScale()]);
    serveScaleProgram(available);
    const user = userEvent.setup();
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("denied"));
    renderPage(<ScalesPage />);

    await user.click(await screen.findByRole("button", { name: BUTTON }));
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    await waitFor(() => expect(within(dialog).getByRole("status")).toHaveTextContent("Programa da balança carregado."));
    await user.click(await within(dialog).findByRole("button", { name: "Copiar o SHA-256 do instalador" }));
    expect(await within(dialog).findAllByText("Não foi possível copiar. Selecione o SHA-256 e copie.")).not.toHaveLength(0);
    expect(within(dialog).getByRole("status")).toHaveTextContent("Não foi possível copiar.");
  });

  it("forgets the copy message when the dialog is closed and reopened", async () => {
    serveScales([aScale()]);
    serveScaleProgram(available);
    const user = userEvent.setup();
    vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
    renderPage(<ScalesPage />);

    await user.click(await screen.findByRole("button", { name: BUTTON }));
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    await user.click(await within(dialog).findByRole("button", { name: "Copiar o SHA-256 do instalador" }));
    expect(await within(dialog).findByRole("status")).toHaveTextContent("SHA-256 copiado.");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: BUTTON }));
    const reopened = await screen.findByRole("dialog", { name: "Programa da balança" });
    await waitFor(() => expect(within(reopened).getByRole("status")).toHaveTextContent("Programa da balança carregado."));
  });

  it("uses role alert only for the error, and puts Baixar before Fechar", async () => {
    serveScales([aScale()]);
    serveScaleProgram(available);
    renderPage(<ScalesPage />);

    const dialog = await openDialog();
    const link = await within(dialog).findByRole("link", { name: /Baixar/ });
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    expect(link.closest("[data-slot=dialog-footer]")).toHaveClass("flex-col-reverse");
  });

  it("keeps the button and shows one error with 'Tentar de novo' when the API fails (AC-5)", async () => {
    serveScales([aScale()]);
    const requests = failWith(502, "gateway_error");
    renderPage(<ScalesPage />);

    expect(await screen.findByRole("table", { name: "Lista de balanças" })).toBeInTheDocument();
    const dialog = await openDialog();
    expect(await within(dialog).findByText("Não foi possível ver a versão do programa")).toBeInTheDocument();
    expect(within(dialog).getByText("Confira a internet e tente de novo. Se continuar, avise o suporte.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("link", { name: /Baixar/ })).not.toBeInTheDocument();
    expect(within(dialog).queryByText("SHA-256 do instalador")).not.toBeInTheDocument();

    serveScaleProgram(available);
    const before = requests.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(dialog).findByText("Versão 1.2.0")).toBeInTheDocument();
    expect(requests.length).toBe(before);
  });

  it("does not draw the button when the API answers 403 (AC-7)", async () => {
    serveScales([aScale()]);
    failWith(403, "forbidden");
    renderPage(<ScalesPage />);

    await screen.findByRole("table", { name: "Lista de balanças" });
    await waitFor(() => expect(screen.queryByRole("button", { name: BUTTON })).not.toBeInTheDocument());
  });

  it("offers the button to a member with only scale:read (AC-7)", async () => {
    serveScales([aScale()]);
    serveScaleProgram(available);
    renderPage(<ScalesPage />, { membership: restrictedTo("scale:read") });

    expect(await screen.findByRole("button", { name: BUTTON })).toBeInTheDocument();
  });

  it("asks nothing and shows no download to a member who cannot open the list (AC-7)", async () => {
    const served = serveScaleProgram(available);
    renderPage(<ScalesPage />, { membership: restrictedTo("ticket:read") });

    expect(await screen.findByRole("heading", { level: 1 })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: BUTTON })).not.toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
  });

  it("shows no download in a farm company (AC-8)", async () => {
    const served = serveScaleProgram(available);
    renderPage(
      <KindGate kinds={["grain_merchant"]}>
        <ScalesPage />
      </KindGate>,
      { company: aCompany({ kind: "farm" }) },
    );

    expect(
      await screen.findByRole("heading", { level: 1, name: "Esta área não existe para a sua companhia" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: BUTTON })).not.toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
  });

  it("offers the download in the empty state, beside 'Cadastrar balança' (AC-10)", async () => {
    serveScales([]);
    serveScaleProgram(available);
    renderPage(<ScalesPage />);

    const title = await screen.findByRole("heading", { name: "Nenhuma balança cadastrada" });
    expect(screen.getByRole("link", { name: "Cadastrar balança" })).toBeInTheDocument();
    const buttons = screen.getAllByRole("button", { name: BUTTON });
    expect(buttons).toHaveLength(2);
    expect(title).toBeInTheDocument();
  });

  it("stacks the buttons full width, 'Nova balança' first, and breaks the hash at 360 px (AC-9)", async () => {
    setViewportWidth(360);
    serveScales([aScale()]);
    serveScaleProgram(available);
    renderPage(<ScalesPage />);

    const button = await screen.findByRole("button", { name: BUTTON });
    expect(button).toHaveClass("max-sm:w-full", "max-sm:h-11", "max-sm:order-last");
    expect(screen.getByRole("link", { name: "Nova balança" }).parentElement).toHaveClass("max-sm:w-full");
    await userEvent.click(button);
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    expect(await within(dialog).findByText(SHA)).toHaveClass("break-all");
    expect(within(dialog).getByRole("button", { name: "Copiar o SHA-256 do instalador" })).toHaveClass(
      "max-sm:w-full",
    );
  });
});
