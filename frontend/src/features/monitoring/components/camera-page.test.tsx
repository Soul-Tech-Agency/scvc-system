import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation, router, setLocation } from "@/test/navigation";

import { cameraKeys } from "../api/keys";
import { ConnectionError, type Connection, type ConnectionEvents } from "../player/connection";
import { aCamera, aViewerToken, CAMERA_ID, MEDIA_URL } from "../test/factories";
import {
  errorJson,
  FORBIDDEN,
  membershipWith,
  renderCameras,
  serveCamera,
  serveCameraError,
  serveCameras,
  serveCamerasError,
  serveFailure,
  serveRemove,
  serveUpdate,
  serveViewerToken,
} from "../test/helpers";
import { CameraPage } from "./camera-page";
import type { PlayerConnectors } from "./live-player";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function fakeConnectors() {
  const opened: { events: ConnectionEvents; mode: string }[] = [];
  const open = (mode: string) => async (_slot: number, _url: string, _token: string, events: ConnectionEvents): Promise<Connection> => {
    opened.push({ events, mode });
    return { close: () => undefined };
  };
  const connectors: PlayerConnectors = {
    supportsWebRtc: true,
    supportsHls: async () => true,
    mediaOrigin: MEDIA_URL,
    connectWhep: open("webrtc"),
    connectHls: open("hls"),
  };
  return { connectors, opened };
}

describe("CameraPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation(`/cameras/${CAMERA_ID}`);
  });

  it("shows the header, the tabs, the player and the stream details", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-30T12:00:00Z") });
    onTestFinished(() => void vi.useRealTimers());
    serveCamera(aCamera());
    const tokens = serveViewerToken({ data: aViewerToken() });
    const { connectors, opened } = fakeConnectors();
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" connectors={connectors} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Portaria" })).toBeInTheDocument();
    expect(screen.getByText("Entrada da fazenda · Online desde 06:12")).toBeInTheDocument();
    const nav = screen.getByRole("navigation", { name: "Páginas da câmera" });
    expect(within(nav).getByRole("link", { name: "Ao vivo" })).toHaveAttribute("aria-current", "page");
    expect(within(nav).getByRole("link", { name: "Configuração" })).toHaveAttribute("href", `/cameras/${CAMERA_ID}/configuracao`);
    expect(screen.queryByRole("link", { name: /Gravações/ })).not.toBeInTheDocument();
    const details = screen.getByRole("region", { name: "Transmissão" });
    expect(within(details).getByText("Online desde 30/11/2026 às 06:12")).toBeInTheDocument();
    expect(within(details).getByText("H.264")).toBeInTheDocument();
    expect(within(details).getByText("Sem áudio")).toBeInTheDocument();

    const player = screen.getByRole("region", { name: "Vídeo ao vivo da câmera Portaria" });
    expect(within(player).getByText("Sem áudio")).toBeInTheDocument();
    await waitFor(() => expect(opened).toHaveLength(1));
    expect(tokens.bodies).toEqual([{ action: "read" }]);
    act(() => opened[0].events.onPlaying());
    expect(within(player).getByText("Ao vivo")).toBeInTheDocument();
    expect(within(player).getByText("Vídeo ao vivo.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("marks the compatible mode and its delay over HLS", async () => {
    serveCamera(aCamera());
    serveViewerToken({ data: aViewerToken() });
    const { connectors, opened } = fakeConnectors();
    connectors.connectWhep = async () => {
      throw new ConnectionError("timeout");
    };
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" connectors={connectors} />);
    await waitFor(() => expect(opened).toHaveLength(1));
    act(() => opened[0].events.onPlaying());
    expect(screen.getByText("Ao vivo · modo compatível")).toBeInTheDocument();
    expect(screen.getByText("A imagem pode chegar alguns segundos atrasada.")).toBeInTheDocument();
  });

  it("shows the offline overlay without contacting the media server", async () => {
    const offline = { state: "offline", since: null, codec: null };
    serveCamera(aCamera({ status: offline }));
    serveViewerToken({ data: aViewerToken({ status: offline }) });
    const { connectors, opened } = fakeConnectors();
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" connectors={connectors} />);
    expect(await screen.findByText("Câmera offline. A imagem volta sozinha quando a câmera reconectar.")).toBeInTheDocument();
    expect(screen.getByText("Ainda não conectou.")).toBeInTheDocument();
    expect(screen.getByText("A câmera está offline.")).toBeInTheDocument();
    expect(screen.getByText("Nunca conectou")).toBeInTheDocument();
    expect(opened).toHaveLength(0);
  });

  it("shows the lost permission in the player", async () => {
    serveCamera(aCamera());
    serveViewerToken(FORBIDDEN, 403);
    const { connectors } = fakeConnectors();
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" connectors={connectors} />);
    expect(await screen.findByText("Peça a um dono da companhia para liberar o acesso.")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("Você não pode mais assistir esta câmera");
  });

  it("shows the API's message and Reconectar when the view start cannot be recorded", async () => {
    serveCamera(aCamera());
    const tokens = serveViewerToken(errorJson("internal", "Não foi possível registrar a visualização."), 500);
    const { connectors } = fakeConnectors();
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" connectors={connectors} />);
    expect(await screen.findByText("Não foi possível registrar a visualização.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Reconectar" }));
    await waitFor(() => expect(tokens.count).toBe(2));
  });

  it("shows the no-watch box and asks no token without camera:watch", async () => {
    serveCamera(aCamera());
    const tokens = serveViewerToken({ data: aViewerToken() });
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" />, { membership: membershipWith(["camera:read"], ["camera:read"]) });
    expect(await screen.findByText("Você pode ver o status desta câmera, mas não pode assistir.")).toBeInTheDocument();
    expect(screen.getByText("Peça a um dono da companhia para liberar «Assistir às câmeras ao vivo».")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: /Vídeo ao vivo/ })).not.toBeInTheDocument();
    expect(tokens.count).toBe(0);
  });

  it("shows the refusal and microphone notices, with Gerar nova chave for a wrong key", async () => {
    serveCamera(
      aCamera({
        audio_detected: true,
        last_rejection: { reason: "invalid_credential", codec: null, occurred_at: "2026-11-30T13:05:00Z" },
      }),
    );
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" />, { membership: membershipWith(["camera:read", "camera:update"], ["camera:read", "camera:update"]) });
    expect(await screen.findByText("Envio recusado em 30/11 às 10:05")).toBeInTheDocument();
    expect(screen.getByText(/chave errada\. Confira se a URL colada na câmera é a mais nova/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Gerar nova chave" })).toBeInTheDocument();
    expect(screen.getByText("Microfone ligado: o áudio é descartado; desligue o microfone na câmera.")).toBeInTheDocument();
  });

  it("shows the codec refusal", async () => {
    serveCamera(aCamera({ last_rejection: { reason: "codec_not_supported", codec: "H265", occurred_at: "2026-11-30T13:05:00Z" } }));
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" />, { membership: membershipWith(["camera:read"], ["camera:read"]) });
    expect(await screen.findByText("A câmera está enviando H.265. Configure o fluxo extra em H.264.")).toBeInTheDocument();
  });

  it("tells a missing camera from cameras not configured on the first 404", async () => {
    serveCameraError(404, errorJson("not_found", "Registro não encontrado."));
    serveCameras([]);
    const { unmount } = renderCameras(<CameraPage id={CAMERA_ID} tab="live" />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para câmeras" })).toHaveAttribute("href", "/cameras");
    unmount();
    serveCamerasError(404);
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" />);
    expect(await screen.findByRole("heading", { name: "As câmeras ainda não estão ligadas" })).toBeInTheDocument();
  });

  it("turns into not found with an announcement when the camera is removed while open", async () => {
    let removed = false;
    serveCamera(() => (removed ? 404 : aCamera()));
    const { queryClient } = renderCameras(<CameraPage id={CAMERA_ID} tab="live" />, { membership: membershipWith(["camera:read"], ["camera:read"]) });
    await screen.findByRole("heading", { level: 1, name: "Portaria" });
    removed = true;
    await act(() => queryClient.refetchQueries({ queryKey: cameraKeys.detail(CAMERA_ID) }));
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByText("Esta câmera foi removida.")).toBeInTheDocument();
  });

  it("announces a status change once, not on the first read", async () => {
    let state = "online";
    serveCamera(() => aCamera({ status: { state, since: "2026-11-30T09:12:00Z", codec: "H264" } }));
    const { queryClient } = renderCameras(<CameraPage id={CAMERA_ID} tab="live" />, { membership: membershipWith(["camera:read"], ["camera:read"]) });
    await screen.findByRole("heading", { level: 1, name: "Portaria" });
    expect(screen.queryByText("A câmera ficou online.")).not.toBeInTheDocument();
    state = "offline";
    await act(() => queryClient.refetchQueries({ queryKey: cameraKeys.detail(CAMERA_ID) }));
    expect(await screen.findByText("A câmera ficou offline.")).toBeInTheDocument();
  });

  it("shows ForbiddenState on a 403", async () => {
    serveCameraError(403, FORBIDDEN);
    renderCameras(<CameraPage id={CAMERA_ID} tab="live" />);
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});

describe("CameraPage, the tab Configuração", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation(`/cameras/${CAMERA_ID}/configuracao`);
  });

  it("saves only what changed", async () => {
    serveCamera(aCamera());
    const updated = serveUpdate(aCamera());
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    const name = await screen.findByRole("textbox", { name: "Nome da câmera" });
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(updated.count).toBe(0);
    await user.clear(screen.getByRole("textbox", { name: /Local/ }));
    await user.clear(name);
    await user.type(name, "Portão");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(updated.bodies).toEqual([{ name: "Portão", location: null }]));
    expect(await screen.findByRole("heading", { level: 1, name: "Portão" })).toBeInTheDocument();
  });

  it("sends only what this person changed, keeping another person's rename", async () => {
    let current = aCamera();
    serveCamera(() => current);
    const updated = serveUpdate(aCamera());
    const user = userEvent.setup();
    const { queryClient } = renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    const location = await screen.findByRole("textbox", { name: /Local/ });
    current = aCamera({ name: "Portão" });
    await act(() => queryClient.invalidateQueries({ queryKey: cameraKeys.detail(CAMERA_ID) }));
    expect(await screen.findByRole("heading", { level: 1, name: "Portão" })).toBeInTheDocument();
    await user.clear(location);
    await user.type(location, "Silo 2");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(updated.bodies).toEqual([{ location: "Silo 2" }]));
  });

  it("reloads the form with the fresh data after Atualizar on a conflict", async () => {
    let current = aCamera();
    serveCamera(() => current);
    serveFailure("patch", "/cameras/:id", 409, errorJson("conflict", "A câmera foi alterada por outra pessoa."));
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    const name = await screen.findByRole("textbox", { name: "Nome da câmera" });
    await user.type(name, "2");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("A câmera foi alterada por outra pessoa.")).toBeInTheDocument();
    current = aCamera({ name: "Portão", location: "Silo 2" });
    await user.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome da câmera" })).toHaveValue("Portão"));
    expect(screen.getByRole("textbox", { name: /Local/ })).toHaveValue("Silo 2");
    expect(screen.queryByText("A câmera foi alterada por outra pessoa.")).not.toBeInTheDocument();
  });

  it("puts a duplicate name under the field", async () => {
    serveCamera(aCamera());
    serveFailure("patch", "/cameras/:id", 409, errorJson("camera_name_in_use", "Já existe uma câmera com este nome nesta companhia."));
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    const name = await screen.findByRole("textbox", { name: "Nome da câmera" });
    await user.type(name, "2");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Já existe uma câmera com este nome nesta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(name).toHaveFocus());
  });

  it("shows the data read-only without camera:update, and the checklist closed", async () => {
    serveCamera(aCamera());
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="config" />, { membership: membershipWith(["camera:read"], ["camera:read"]) });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Gerar nova chave" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover câmera" })).not.toBeInTheDocument();
    const trigger = screen.getByRole("button", { name: "Como configurar a câmera no local" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    await user.click(trigger);
    expect(screen.getByText(/cole a URL que o sistema mostrou ao cadastrar a câmera\. Se você não tem mais a URL, gere uma nova chave\./)).toBeInTheDocument();
  });

  it("removes the camera and goes to the list", async () => {
    serveCamera(aCamera());
    serveRemove(aCamera());
    const user = userEvent.setup();
    renderCameras(<CameraPage id={CAMERA_ID} tab="config" />);
    await user.click(await screen.findByRole("button", { name: "Remover câmera" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/cameras"));
  });
});
