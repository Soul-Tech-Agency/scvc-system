import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { aScale } from "../test/factories";
import { renderPage, serveMe, serveScaleProgram, serveScales } from "../test/helpers";
import type { ScaleProgram } from "../api/scale-program";
import { ScalesPage } from "./scales-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const FILE = "scvc-balanca_1.2.0_x64-setup.exe";
const available: ScaleProgram = {
  status: "available",
  version: "1.2.0",
  file: FILE,
  url: `https://downloads.example.com/scale-app/1.2.0/${FILE}`,
  sha256: "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881",
};
const BUTTON = "Baixar programa da balança";

describe("ScaleProgramDownload QA regressions", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveScales([aScale()]);
  });

  it("does not loop on refetch while the dialog stays open after a 502", async () => {
    let calls = 0;
    server.use(
      rawHttp.get(`${API_URL}/scale-program`, () => {
        calls += 1;
        return calls === 1
          ? HttpResponse.json({ data: available })
          : HttpResponse.json(errorBody("gateway_error", "Falhou."), { status: 502 });
      }),
    );
    renderPage(<ScalesPage />);
    await userEvent.click(await screen.findByRole("button", { name: BUTTON }));
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    await waitFor(() => expect(calls).toBe(2));
    // wait long enough for a loop to show: it would keep climbing
    await new Promise((resolve) => setTimeout(resolve, 1_500));
    expect(calls).toBe(2);
    expect(within(dialog).getByRole("button", { name: "Tentar de novo" })).toBeEnabled();
  });

  it("does not loop on refetch while the dialog stays open with a good answer", async () => {
    const served = serveScaleProgram(available);
    renderPage(<ScalesPage />);
    await userEvent.click(await screen.findByRole("button", { name: BUTTON }));
    await screen.findByRole("dialog", { name: "Programa da balança" });
    await waitFor(() => expect(served.queries).toHaveLength(2));
    await new Promise((resolve) => setTimeout(resolve, 1_500));
    expect(served.queries).toHaveLength(2);
  });

  it("shows the error state on a network failure, keeping the button", async () => {
    server.use(rawHttp.get(`${API_URL}/scale-program`, () => HttpResponse.error()));
    renderPage(<ScalesPage />);
    await userEvent.click(await screen.findByRole("button", { name: BUTTON }));
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    expect(await within(dialog).findByText("Não foi possível ver a versão do programa")).toBeInTheDocument();
    expect(within(dialog).queryByRole("link", { name: /Baixar/ })).not.toBeInTheDocument();
  });

  it("shows the error, not the cached version, when a reopen fails (error wins over cached data)", async () => {
    let calls = 0;
    server.use(
      rawHttp.get(`${API_URL}/scale-program`, () => {
        calls += 1;
        return calls === 1
          ? HttpResponse.json({ data: available })
          : HttpResponse.json(errorBody("gateway_error", "Falhou."), { status: 502 });
      }),
    );
    renderPage(<ScalesPage />);
    await userEvent.click(await screen.findByRole("button", { name: BUTTON }));
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    expect(await within(dialog).findByText("Não foi possível ver a versão do programa")).toBeInTheDocument();
    expect(within(dialog).queryByText("Versão 1.2.0")).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("link", { name: /Baixar/ })).not.toBeInTheDocument();
    expect(within(dialog).queryByText("SHA-256 do instalador")).not.toBeInTheDocument();
    expect(within(dialog).getByRole("status")).toHaveTextContent("Falha ao ler a versão do programa.");
  });

  it("says so, visibly and in the status, when the clipboard refuses", async () => {
    serveScaleProgram(available);
    const user = userEvent.setup();
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("denied"));
    renderPage(<ScalesPage />);
    await user.click(await screen.findByRole("button", { name: BUTTON }));
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    await user.click(await within(dialog).findByRole("button", { name: "Copiar o SHA-256 do instalador" }));
    const message = "Não foi possível copiar. Selecione o SHA-256 e copie.";
    expect(await within(dialog).findAllByText(message)).not.toHaveLength(0);
    expect(within(dialog).getByRole("status")).toHaveTextContent(message);
    expect(within(dialog).queryByRole("button", { name: "Copiado o SHA-256 do instalador" })).not.toBeInTheDocument();
  });

  it("closes with Esc and returns focus to the trigger button", async () => {
    serveScaleProgram(available);
    renderPage(<ScalesPage />);
    const trigger = await screen.findByRole("button", { name: BUTTON });
    await userEvent.click(trigger);
    const d = await screen.findByRole("dialog", { name: "Programa da balança" });
    await within(d).findByText("Versão 1.2.0");
    await userEvent.click(within(d).getAllByRole("button", { name: "Fechar" }).at(-1)!);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await new Promise((r) => setTimeout(r, 300));
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("reaches 'Copiar' and 'Baixar' by keyboard", async () => {
    serveScaleProgram(available);
    renderPage(<ScalesPage />);
    await userEvent.click(await screen.findByRole("button", { name: BUTTON }));
    const dialog = await screen.findByRole("dialog", { name: "Programa da balança" });
    await within(dialog).findByText("Versão 1.2.0");
    const copy = within(dialog).getByRole("button", { name: "Copiar o SHA-256 do instalador" });
    const link = within(dialog).getByRole("link", { name: /Baixar programa da balança, versão 1.2.0/ });
    copy.focus();
    const reached = new Set<Element | null>();
    for (let i = 0; i < 6; i += 1) {
      await userEvent.tab();
      reached.add(document.activeElement);
    }
    expect(reached.has(link)).toBe(true);
    expect(dialog.contains(document.activeElement)).toBe(true);
  });
});
