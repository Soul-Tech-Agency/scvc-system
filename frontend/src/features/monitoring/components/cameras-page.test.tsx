import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { cameraKeys } from "../api/keys";
import { aCamera, OTHER_CAMERA_ID } from "../test/factories";
import {
  errorJson,
  membershipWith,
  renderCameras,
  serveCameras,
  serveCamerasError,
  serveCatalog,
  serveFailure,
  serveRemove,
  serveRotate,
} from "../test/helpers";
import { CamerasGate } from "./cameras-gate";
import { CamerasPage } from "./cameras-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const PORTARIA = aCamera({ audio_detected: true });
const SILO = aCamera({
  id: OTHER_CAMERA_ID,
  name: "Silo 2",
  location: null,
  status: { state: "offline", since: null, codec: null },
  last_rejection: { reason: "codec_not_supported", codec: "H265", occurred_at: "2026-11-30T10:00:00Z" },
});

function renderGrid(options: Parameters<typeof renderCameras>[1] = {}) {
  return renderCameras(
    <CamerasGate>
      <CamerasPage />
    </CamerasGate>,
    options,
  );
}

describe("CamerasPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveCatalog();
  });

  it("shows each camera's name, place, status and notices, newest first as the API sends them", async () => {
    const served = serveCameras([PORTARIA, SILO]);
    renderGrid();

    const grid = await screen.findByRole("list", { name: "Câmeras da companhia" });
    const tiles = within(grid).getAllByRole("listitem").filter((item) => item.parentElement === grid);
    expect(tiles).toHaveLength(2);
    expect(within(tiles[0]).getByRole("heading", { level: 2, name: "Portaria" })).toBeInTheDocument();
    expect(within(tiles[0]).getByRole("link", { name: "Portaria" })).toHaveAttribute("href", `/cameras/${PORTARIA.id}`);
    expect(within(tiles[0]).getByText("Entrada da fazenda")).toBeInTheDocument();
    expect(within(tiles[0]).getByText("Microfone ligado")).toBeInTheDocument();
    expect(within(tiles[1]).getByText("local não informado")).toBeInTheDocument();
    expect(within(tiles[1]).getByText("Envio recusado: H.265")).toBeInTheDocument();
    expect(within(tiles[1]).getByText("Offline. Ainda não conectou.")).toBeInTheDocument();
    expect(served.queries[0].get("per_page")).toBe("100");
    expect(screen.getByText("O status de cada câmera atualiza sozinho.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar câmera" })).toHaveAttribute("href", "/cameras/nova");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("draws one menu per tile at 360 px, with Assistir full width", async () => {
    setViewportWidth(360);
    serveCameras([PORTARIA]);
    renderGrid();
    expect(await screen.findAllByRole("button", { name: "Mais ações da câmera Portaria" })).toHaveLength(1);
    expect(screen.getByRole("link", { name: "Assistir Portaria" })).toHaveClass("h-12", "flex-1");
  });

  it("hides the page when the feature is off, even for a member holding a stored camera permission", async () => {
    serveCatalog({ cameras: "off" });
    const served = serveCameras([PORTARIA]);
    renderGrid({ membership: membershipWith(["camera:watch"], ["camera:read", "camera:watch"]) });

    expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeInTheDocument();
    expect(served.count).toBe(0);
  });

  it("shows the not-configured state from the catalog without calling the cameras", async () => {
    serveCatalog({ cameras: "not_configured" });
    const served = serveCameras([PORTARIA]);
    renderGrid();

    expect(await screen.findByRole("heading", { name: "As câmeras ainda não estão ligadas" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao início" })).toHaveAttribute("href", "/");
    expect(served.count).toBe(0);
  });

  it("shows the not-configured state on a 404 from the cameras", async () => {
    serveCamerasError(404);
    renderGrid();
    expect(await screen.findByRole("heading", { name: "As câmeras ainda não estão ligadas" })).toBeInTheDocument();
    expect(screen.queryByText("Registro não encontrado")).not.toBeInTheDocument();
  });

  it("shows ForbiddenState on a 403 and without any camera permission", async () => {
    serveCamerasError(403);
    const { unmount } = renderGrid();
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    unmount();
    const served = serveCameras([PORTARIA]);
    renderGrid({ membership: restrictedTo("member:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    expect(served.count).toBe(0);
  });

  it("shows the empty state with the create text only to who can register", async () => {
    serveCameras([]);
    const { unmount } = renderGrid();
    expect(await screen.findByRole("heading", { name: "Nenhuma câmera cadastrada" })).toBeInTheDocument();
    expect(screen.getByText(/Cadastre uma câmera para ver a imagem dela ao vivo aqui/)).toBeInTheDocument();
    unmount();
    renderGrid({ membership: membershipWith(["camera:read"], ["camera:read"]) });
    expect(await screen.findByText("Nenhuma câmera foi cadastrada nesta companhia ainda.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar câmera" })).not.toBeInTheDocument();
  });

  it("shows the error with Tentar de novo when the first read fails", async () => {
    serveCamerasError(500);
    renderGrid();
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("offers Assistir only with camera:watch, and a watcher also sees the grid", async () => {
    serveCameras([PORTARIA]);
    const { unmount } = renderGrid({ membership: membershipWith(["camera:read"], ["camera:read"]) });
    expect(await screen.findByRole("heading", { name: "Portaria" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Assistir Portaria" })).not.toBeInTheDocument();
    unmount();
    renderGrid({ membership: membershipWith(["camera:watch"], ["camera:read", "camera:watch"]) });
    expect(await screen.findByRole("link", { name: "Assistir Portaria" })).toHaveAttribute("href", `/cameras/${PORTARIA.id}`);
  });

  it("shows the menu items by permission", async () => {
    serveCameras([PORTARIA]);
    const user = userEvent.setup();
    renderGrid({ membership: membershipWith(["camera:read"], ["camera:read"]) });
    await user.click(await screen.findByRole("button", { name: "Mais ações da câmera Portaria" }));
    expect(screen.getByRole("menuitem", { name: "Ver configuração" })).toHaveAttribute("href", `/cameras/${PORTARIA.id}/configuracao`);
    expect(screen.queryByRole("menuitem", { name: "Gerar nova chave" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover câmera" })).not.toBeInTheDocument();
  });

  it("keeps the tiles on failed background reads, warns, and turns into the error after three", async () => {
    let failing = false;
    serveCameras([PORTARIA]);
    const { queryClient } = renderGrid();
    await screen.findByRole("heading", { name: "Portaria" });
    server.use(
      http.get(`${API_URL}/cameras`, () => {
        failing = true;
        return HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 });
      }),
    );
    const refetch = async () => {
      const previous = Date.now();
      await vi.waitFor(() => expect(Date.now()).toBeGreaterThan(previous));
      await act(async () => {
        await queryClient.refetchQueries({ queryKey: cameraKeys.lists() });
        await new Promise((resolve) => setTimeout(resolve, 0));
      });
    };
    await refetch();
    expect(failing).toBe(true);
    expect(await screen.findByText("Não foi possível atualizar o status. Tentando de novo…")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Portaria" })).toBeInTheDocument();
    await refetch();
    await refetch();
    expect(await screen.findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(screen.getByText(/^Atualizado às \d{2}:\d{2}$/)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Portaria" })).toBeInTheDocument();
  });

  it("generates a new key from the menu and shows the URL once", async () => {
    serveCameras([PORTARIA]);
    const rotated = serveRotate(PORTARIA);
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderGrid();
    await user.click(await screen.findByRole("button", { name: "Mais ações da câmera Portaria" }));
    await user.click(screen.getByRole("menuitem", { name: "Gerar nova chave" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Gerar nova chave para Portaria?" });
    await user.click(within(confirm).getByRole("button", { name: "Gerar nova chave" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova chave gerada" });
    expect(rotated.count).toBe(1);
    expect(within(dialog).getByText("A URL antiga já não funciona. Cole esta na câmera para ela voltar a enviar imagens.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("checkbox", { name: "Guardei a URL em um lugar seguro" }));
    await user.click(within(dialog).getByRole("button", { name: "Concluir" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(success).toHaveBeenCalledWith("Nova chave gerada.");
  });

  it("keeps the rotation dialog open with Atualizar on a conflict", async () => {
    serveCameras([PORTARIA]);
    serveFailure("post", "/cameras/:id/rotate-key", 409, errorJson("conflict", "A câmera mudou enquanto isso."));
    const user = userEvent.setup();
    renderGrid();
    await user.click(await screen.findByRole("button", { name: "Mais ações da câmera Portaria" }));
    await user.click(screen.getByRole("menuitem", { name: "Gerar nova chave" }));
    const confirm = await screen.findByRole("alertdialog");
    await user.click(within(confirm).getByRole("button", { name: "Gerar nova chave" }));
    expect(await within(confirm).findByText("A câmera mudou enquanto isso.")).toBeInTheDocument();
    await user.click(within(confirm).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("closes the rotation with a toast when the camera was removed meanwhile", async () => {
    serveCameras([PORTARIA]);
    serveFailure("post", "/cameras/:id/rotate-key", 404, errorJson("not_found", "Registro não encontrado."));
    const info = vi.spyOn(notify, "info");
    const user = userEvent.setup();
    renderGrid();
    await user.click(await screen.findByRole("button", { name: "Mais ações da câmera Portaria" }));
    await user.click(screen.getByRole("menuitem", { name: "Gerar nova chave" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Gerar nova chave" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa câmera foi removida."));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("removes a camera after confirming", async () => {
    let rows = [PORTARIA, SILO];
    serveCameras(() => rows);
    const removed = serveRemove(SILO);
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderGrid();
    await user.click(await screen.findByRole("button", { name: "Mais ações da câmera Silo 2" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover câmera" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Remover a câmera Silo 2?" });
    expect(within(confirm).getByText(/Esta ação não pode ser desfeita\./)).toBeInTheDocument();
    rows = [PORTARIA];
    await user.click(within(confirm).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Câmera removida."));
    expect(removed.count).toBe(1);
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Silo 2" })).not.toBeInTheDocument());
  });

  it("tells when the camera was already removed", async () => {
    serveCameras([PORTARIA]);
    serveFailure("delete", "/cameras/:id", 404, errorJson("not_found", "Registro não encontrado."));
    const info = vi.spyOn(notify, "info");
    const user = userEvent.setup();
    renderGrid();
    await user.click(await screen.findByRole("button", { name: "Mais ações da câmera Portaria" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover câmera" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa câmera já tinha sido removida."));
  });
});
