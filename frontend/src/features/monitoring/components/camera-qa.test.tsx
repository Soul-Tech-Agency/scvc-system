import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";

import type { Connection, ConnectionEvents } from "../player/connection";
import { aCamera, aViewerToken, CAMERA_ID, MEDIA_URL, OTHER_CAMERA_ID, publishUrlsFor, SECRET } from "../test/factories";
import {
  errorJson,
  FORBIDDEN,
  membershipWith,
  renderCameras,
  serveCamera,
  serveCameras,
  serveFailure,
  serveRegister,
  serveRotate,
  serveViewerToken,
} from "../test/helpers";
import { CameraPage } from "./camera-page";
import { CameraRegisterPage } from "./camera-register-page";
import { CamerasPage } from "./cameras-page";
import type { PlayerConnectors } from "./live-player";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const READER = membershipWith(["camera:read"], ["camera:read"]);

function minutesAgo(minutes: number): string {
  return new Date(Date.now() - minutes * 60_000 - 5_000).toISOString();
}

function fakeConnectors(overrides: Partial<PlayerConnectors> = {}) {
  const opened: ConnectionEvents[] = [];
  const open = async (_slot: number, _url: string, _token: string, events: ConnectionEvents): Promise<Connection> => {
    opened.push(events);
    return { close: () => undefined };
  };
  const connectors: PlayerConnectors = {
    supportsWebRtc: true,
    supportsHls: async () => true,
    mediaOrigin: MEDIA_URL,
    connectWhep: open,
    connectHls: open,
    ...overrides,
  };
  return { connectors, opened };
}

describe("QA: the grid", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/cameras");
  });

  it("says a missing location and an unknown status in words", async () => {
    serveCameras([
      aCamera({ location: null, status: { state: "starting", since: null, codec: null } }),
    ]);
    renderCameras(<CamerasPage />);
    const grid = await screen.findByRole("list", { name: "Câmeras da companhia" });
    expect(within(grid).getByText("local não informado")).toHaveClass("sr-only");
    expect(within(grid).getAllByText("Status desconhecido").length).toBeGreaterThan(0);
  });

  it("shows the short refusal notices for a wrong key and any other reason", async () => {
    serveCameras([
      aCamera({ last_rejection: { reason: "invalid_credential", codec: null, occurred_at: minutesAgo(3) } }),
      aCamera({
        id: OTHER_CAMERA_ID,
        name: "Silo 2",
        last_rejection: { reason: "path_not_allowed", codec: null, occurred_at: minutesAgo(3) },
      }),
    ]);
    renderCameras(<CamerasPage />);
    const grid = await screen.findByRole("list", { name: "Câmeras da companhia" });
    const tiles = within(grid).getAllByRole("listitem").filter((item) => item.parentElement === grid);
    expect(within(tiles[0]).getByText("Envio recusado: chave errada")).toBeInTheDocument();
    expect(within(tiles[1]).getByText("Envio recusado")).toBeInTheDocument();
  });

  it("shows the offline time and speaks it in full words", async () => {
    serveCameras([aCamera({ status: { state: "offline", since: minutesAgo(25), codec: "H264" } })]);
    renderCameras(<CamerasPage />);
    expect(await screen.findByText("Offline há 25 min")).toBeInTheDocument();
    expect(screen.getByText("Offline há 25 minutos")).toHaveClass("sr-only");
  });

  it("asks 100 cameras per page and shows the pagination only above 100", async () => {
    const served = serveCameras([aCamera()], 150);
    renderCameras(<CamerasPage />);
    await screen.findByRole("list", { name: "Câmeras da companhia" });
    expect(served.queries[0].get("per_page")).toBe("100");
    expect(await screen.findByLabelText("Página 2")).toBeInTheDocument();
  });

  it("names Assistir and the menu after the camera", async () => {
    serveCameras([aCamera()]);
    renderCameras(<CamerasPage />);
    expect(await screen.findByRole("link", { name: "Assistir Portaria" })).toHaveAttribute("href", `/cameras/${CAMERA_ID}`);
    expect(screen.getByRole("button", { name: "Mais ações da câmera Portaria" })).toBeInTheDocument();
  });

  it("toasts the API's message when a key rotation is refused", async () => {
    serveCameras([aCamera()]);
    serveFailure("post", "/cameras/:id/rotate-key", 403, FORBIDDEN);
    const error = vi.spyOn(notify, "error");
    const user = userEvent.setup();
    renderCameras(<CamerasPage />);
    await user.click(await screen.findByRole("button", { name: "Mais ações da câmera Portaria" }));
    await user.click(await screen.findByRole("menuitem", { name: "Gerar nova chave" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Gerar nova chave para Portaria?" });
    await user.click(within(dialog).getByRole("button", { name: "Gerar nova chave" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(screen.queryByRole("dialog", { name: "Nova chave gerada" })).not.toBeInTheDocument();
  });
});

describe("QA: the tab Ao vivo", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation(`/cameras/${CAMERA_ID}`);
  });

  it("shows the last connection's codec for an offline camera", async () => {
    serveCamera(aCamera({ status: { state: "offline", since: "2026-11-29T22:10:00Z", codec: "H265" } }));
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" />, { membership: READER });
    const details = await screen.findByRole("region", { name: "Transmissão" });
    expect(within(details).getByText("Offline desde 29/11/2026 às 19:10")).toBeInTheDocument();
    expect(within(details).getByText("H.265 (última conexão)")).toBeInTheDocument();
  });

  it("says nenhum ainda when no codec arrived, and the microphone in Áudio", async () => {
    serveCamera(aCamera({ audio_detected: true, status: { state: "offline", since: null, codec: null } }));
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" />, { membership: READER });
    const details = await screen.findByRole("region", { name: "Transmissão" });
    expect(within(details).getByText("nenhum ainda")).toHaveClass("sr-only");
    expect(within(details).getByText("Microfone ligado")).toBeInTheDocument();
    expect(within(details).getByText("Nunca conectou")).toBeInTheDocument();
  });

  it("shows the generic refusal notice for any other reason", async () => {
    serveCamera(aCamera({ last_rejection: { reason: "path_not_allowed", codec: null, occurred_at: "2026-11-30T13:05:00Z" } }));
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" />, { membership: READER });
    expect(await screen.findByText("Envio recusado em 30/11 às 10:05")).toBeInTheDocument();
    expect(screen.getByText("A câmera tentou enviar imagens e o envio foi recusado.")).toBeInTheDocument();
  });

  it("plays a muted video without the browser's controls, hidden from screen readers", async () => {
    serveCamera(aCamera());
    serveViewerToken({ data: aViewerToken() });
    const { connectors } = fakeConnectors();
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" connectors={connectors} />);
    const player = await screen.findByRole("region", { name: "Vídeo ao vivo da câmera Portaria" });
    const videos = player.querySelectorAll("video");
    expect(videos.length).toBeGreaterThan(0);
    for (const video of videos) {
      expect(video.muted).toBe(true);
      expect(video).not.toHaveAttribute("controls");
      expect(video).toHaveAttribute("aria-hidden", "true");
    }
    expect(within(player).getByRole("button", { name: "Tela cheia" })).toBeInTheDocument();
    expect(within(player).queryByRole("button", { name: /Sem áudio|som|volume/i })).not.toBeInTheDocument();
  });

  it("shows Sem conexão com o servidor when the token request gets no response", async () => {
    serveCamera(aCamera());
    server.use(mswHttp.post(`${API_URL}/cameras/:id/viewer-tokens`, () => HttpResponse.error()));
    const { connectors } = fakeConnectors();
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" connectors={connectors} />);
    expect(await screen.findByText("Confira a internet e tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("Sem conexão com o servidor");
    expect(screen.getByRole("button", { name: "Reconectar" })).toBeInTheDocument();
  });

  it("does not connect and says the video server is not configured without a media origin", async () => {
    serveCamera(aCamera());
    serveViewerToken({ data: aViewerToken() });
    const { connectors, opened } = fakeConnectors({ mediaOrigin: null });
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" connectors={connectors} />);
    expect(await screen.findByText("Avise quem cuida do sistema.")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("Servidor de vídeo não configurado");
    expect(screen.queryByRole("button", { name: "Reconectar" })).not.toBeInTheDocument();
    expect(opened).toHaveLength(0);
  });

  it("shows the dropped connection over the last frame and announces it", async () => {
    serveCamera(aCamera());
    serveViewerToken({ data: aViewerToken() });
    const { connectors, opened } = fakeConnectors();
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" connectors={connectors} />);
    await waitFor(() => expect(opened).toHaveLength(1));
    act(() => opened[0].onPlaying());
    act(() => opened[0].onDropped());
    expect(await screen.findByText("A conexão caiu. Reconectando…")).toBeInTheDocument();
    expect(screen.getByText("A conexão caiu. Reconectando.")).toBeInTheDocument();
  });
});

describe("QA: the tab Configuração", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation(`/cameras/${CAMERA_ID}/configuracao`);
  });

  it("generates a new key, warns that the old URL stopped, and returns the focus to the button", async () => {
    serveCamera(aCamera());
    const rotated = serveRotate(aCamera());
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    const button = await screen.findByRole("button", { name: "Gerar nova chave" });
    await user.click(button);
    const confirm = await screen.findByRole("alertdialog", { name: "Gerar nova chave para Portaria?" });
    expect(within(confirm).getByText(/A URL que está na câmera para de funcionar na hora e a câmera desconecta\./)).toBeInTheDocument();
    expect(within(confirm).getByRole("button", { name: "Cancelar" })).toHaveFocus();
    await user.click(within(confirm).getByRole("button", { name: "Gerar nova chave" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova chave gerada" });
    expect(rotated.count).toBe(1);
    expect(within(dialog).getByText("A URL antiga já não funciona. Cole esta na câmera para ela voltar a enviar imagens.")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("URL da câmera")).toHaveTextContent(publishUrlsFor().url);
    await user.click(within(dialog).getByRole("checkbox", { name: "Guardei a URL em um lugar seguro" }));
    await user.click(within(dialog).getByRole("button", { name: "Concluir" }));
    expect(success).toHaveBeenCalledWith("Nova chave gerada.");
    await waitFor(() => expect(button).toHaveFocus());
  });

  it("keeps the new key's mutation out of the cache (gcTime 0) and never stores the secret", async () => {
    serveCamera(aCamera());
    serveRotate(aCamera());
    const user = userEvent.setup();
    const { queryClient, unmount } = renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    await user.click(await screen.findByRole("button", { name: "Gerar nova chave" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Gerar nova chave para Portaria?" });
    await user.click(within(confirm).getByRole("button", { name: "Gerar nova chave" }));
    await screen.findByRole("dialog", { name: "Nova chave gerada" });

    const mutations = queryClient.getMutationCache().getAll();
    expect(mutations.map((mutation) => mutation.options.gcTime)).toEqual([0]);
    expect(JSON.stringify(mutations.map((mutation) => mutation.state.data))).not.toContain(SECRET);
    expect(JSON.stringify(queryClient.getQueryCache().getAll().map((query) => query.state.data))).not.toContain(SECRET);

    unmount();
    await waitFor(() => expect(queryClient.getMutationCache().getAll()).toEqual([]));
  });

  it("keeps the removal open with the API's message and Atualizar on a conflict", async () => {
    serveCamera(aCamera());
    serveFailure("delete", "/cameras/:id", 409, errorJson("conflict", "A câmera mudou enquanto você editava."));
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    await user.click(await screen.findByRole("button", { name: "Remover câmera" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a câmera Portaria?" });
    expect(
      within(dialog).getByText("Ela sai da lista e para de enviar imagens na hora. A URL colada nela deixa de funcionar. Esta ação não pode ser desfeita."),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText("A câmera mudou enquanto você editava.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("shows a conflict on save at the top with Atualizar", async () => {
    serveCamera(aCamera());
    serveFailure("patch", "/cameras/:id", 409, errorJson("conflict", "A câmera mudou enquanto você editava."));
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    await user.type(await screen.findByRole("textbox", { name: "Nome da câmera" }), "2");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("A câmera mudou enquanto você editava.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("asks before discarding unsaved changes on Cancelar", async () => {
    serveCamera(aCamera());
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    const name = await screen.findByRole("textbox", { name: "Nome da câmera" });
    await user.type(name, "2");
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await user.click(within(dialog).getByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(name).toHaveValue("Portaria"));
  });
});

describe("QA: register and the URL shown once", () => {
  beforeEach(() => {
    resetNavigation();
  });

  it("labels the location as optional and sends it trimmed, without retention_days", async () => {
    const registered = serveRegister(aCamera());
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    expect(screen.getByRole("heading", { level: 1, name: "Cadastrar câmera" })).toBeInTheDocument();
    expect(screen.getByText("Depois de cadastrar, o sistema mostra a URL para colar no painel da câmera.")).toBeInTheDocument();
    const location = screen.getByRole("textbox", { name: /^Local/ });
    expect(location.closest("[data-slot=field]") ?? document.body).toHaveTextContent("Local (opcional)");
    expect(location).toHaveAttribute("placeholder", "Ex.: Silo 2, entrada do barracão");
    expect(screen.getByRole("textbox", { name: "Nome da câmera" })).toHaveAttribute("placeholder", "Ex.: Portaria");
    await user.type(screen.getByRole("textbox", { name: "Nome da câmera" }), "Portaria");
    await user.type(location, "  Entrada da fazenda ");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    await screen.findByRole("dialog", { name: "Câmera cadastrada" });
    expect(registered.bodies).toEqual([{ name: "Portaria", location: "Entrada da fazenda" }]);
  });

  it("shows a register conflict at the top with Tentar de novo", async () => {
    serveFailure("post", "/cameras", 409, errorJson("conflict", "Outra pessoa cadastrou ao mesmo tempo."));
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    await user.type(screen.getByRole("textbox", { name: "Nome da câmera" }), "Portaria");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    expect(await screen.findByText("Outra pessoa cadastrou ao mesmo tempo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("names the copy buttons of the two parts and shows every checklist text", async () => {
    serveRegister(aCamera());
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    await user.type(screen.getByRole("textbox", { name: "Nome da câmera" }), "Portaria");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    const dialog = await screen.findByRole("dialog", { name: "Câmera cadastrada" });
    expect(within(dialog).queryByRole("button", { name: /fechar|close/i })).not.toBeInTheDocument();
    expect(within(dialog).getByText("URL para colar na câmera")).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "A câmera pede “servidor” e “chave” separados?" }));
    expect(within(dialog).getByRole("button", { name: "Copiar Servidor" })).toHaveTextContent("Copiar");
    expect(within(dialog).getByRole("button", { name: "Copiar Chave de transmissão" })).toHaveTextContent("Copiar");
    expect(within(dialog).getByText("Cole cada parte no campo com o mesmo nome no painel da câmera.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "A câmera não aceitou a URL?" }));
    expect(within(dialog).getByText("Alguns modelos não aceitam o endereço acima. Use este outro formato:")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Copiar o outro formato da URL" })).toHaveTextContent("Copiar URL");

    expect(within(dialog).getByRole("heading", { level: 3, name: "Como configurar a câmera no local" })).toBeInTheDocument();
    const steps = within(dialog).getAllByRole("list").find((list) => list.tagName === "OL");
    expect(steps).toBeDefined();
    const items = within(steps as HTMLElement).getAllByRole("listitem").filter((item) => item.parentElement === steps);
    expect(items.map((item) => item.firstChild?.textContent ?? "")).toHaveLength(5);
    expect(items[0]).toHaveTextContent(
      "Ligue a câmera perto do roteador Starlink e conecte-a ao Wi-Fi (app Intelbras SIM Next, ou IP Utility e o painel web da câmera). Crie uma senha forte de administrador e atualize o firmware.",
    );
    expect(within(items[1]).getByText("fluxo principal em 1080p, gravando no cartão micro SD (use um cartão de alta resistência, “High Endurance”);")).toBeInTheDocument();
    expect(within(items[1]).getByText("fluxo extra em H.264, até 720p, a 512 kbps;")).toBeInTheDocument();
    expect(within(items[1]).getByText("microfone desligado.")).toBeInTheDocument();
    expect(items[3]).toHaveTextContent(
      "Instale a câmera no lugar definitivo; proteja os conectores do cabo (caixa de passagem ou fita autofusão); confira o sinal do Wi-Fi no ponto final.",
    );
    expect(items[4]).toHaveTextContent("Confira no sistema que a câmera aparece Online.");
    expect(within(dialog).getByRole("heading", { level: 3, name: "Avisos sobre a filmagem (LGPD)" })).toBeInTheDocument();
    expect(within(dialog).getByText("Entregue aos funcionários um aviso por escrito sobre as câmeras.")).toBeInTheDocument();
  });

  it("tells how to copy by hand when the browser refuses the copy", async () => {
    serveRegister(aCamera());
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    await user.type(screen.getByRole("textbox", { name: "Nome da câmera" }), "Portaria");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    const dialog = await screen.findByRole("dialog", { name: "Câmera cadastrada" });
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("denied"));
    await user.click(within(dialog).getByRole("button", { name: "Copiar URL da câmera" }));
    expect(await within(dialog).findByText("Não foi possível copiar. Selecione a URL e copie.")).toBeInTheDocument();
    expect(within(dialog).queryByText("URL copiada.")).not.toBeInTheDocument();
  });

  it("shows Copiado for 3 seconds after a copy", async () => {
    serveRegister(aCamera());
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    await user.type(screen.getByRole("textbox", { name: "Nome da câmera" }), "Portaria");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    const dialog = await screen.findByRole("dialog", { name: "Câmera cadastrada" });
    const copy = within(dialog).getByRole("button", { name: "Copiar URL da câmera" });
    await user.click(copy);
    expect(copy).toHaveTextContent("Copiado");
    await waitFor(() => expect(copy).toHaveTextContent("Copiar URL"), { timeout: 4_500 });
  });
});
