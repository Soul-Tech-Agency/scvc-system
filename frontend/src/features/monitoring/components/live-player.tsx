"use client";

import {
  Clock,
  Lock,
  Maximize2,
  Minimize2,
  MonitorX,
  Pause,
  Radio,
  ServerCrash,
  TriangleAlert,
  VideoOff,
  VolumeX,
  WifiOff,
  type LucideIcon,
} from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState, useSyncExternalStore, type RefObject } from "react";

import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { companyKeys } from "@/lib/account/keys";
import { formatElapsed } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { issueViewerToken, type CameraStatus } from "../api/cameras";
import { codecLabel } from "../lib/status";
import { useTickingNow } from "../lib/use-ticking-now";
import { connectHls, hasNativeHls, loadHlsLibrary } from "../player/hls";
import { LiveController, type ControllerDeps, type PlayerState } from "../player/live-controller";
import { mediaOrigin } from "../player/media-config";
import { connectWhep, hasWebRtc } from "../player/whep";

export const PLAYER_TEXTS = {
  region: (name: string) => `Vídeo ao vivo da câmera ${name}`,
  live: "Ao vivo",
  liveCompat: "Ao vivo · modo compatível",
  delay: "A imagem pode chegar alguns segundos atrasada.",
  noAudio: "Sem áudio",
  fullscreen: "Tela cheia",
  exitFullscreen: "Sair da tela cheia",
  connecting: "Conectando à câmera…",
  compat: "A conexão direta não abriu. Tentando um modo compatível.",
  dropped: "A conexão caiu. Reconectando…",
  offlineTitle: "Câmera offline",
  offlineText: "Câmera offline. A imagem volta sozinha quando a câmera reconectar.",
  offlineSince: (elapsed: string) => `Offline há ${elapsed}`,
  neverConnected: "Ainda não conectou.",
  pausedTitle: "Vídeo pausado",
  pausedText: "O vídeo pausa quando você sai da tela.",
  endedTitle: "A sessão de vídeo terminou",
  endedTouch: "Toque em Reconectar para continuar assistindo.",
  endedClick: "Clique em Reconectar para continuar assistindo.",
  reconnect: "Reconectar",
  forbiddenTitle: "Você não pode mais assistir esta câmera",
  forbiddenText: "Peça a um dono da companhia para liberar o acesso.",
  failedTitle: "Não foi possível abrir o vídeo",
  networkTitle: "Sem conexão com o servidor",
  networkText: "Confira a internet e tente de novo.",
  mediaTitle: "Não foi possível conectar ao servidor de vídeo",
  mediaText: "Tente de novo em instantes. Se continuar, avise quem cuida do sistema.",
  notConfiguredTitle: "Servidor de vídeo não configurado",
  notConfiguredText: "Avise quem cuida do sistema.",
  browserTitle: "Este navegador não mostra o vídeo",
  browserText: "Use o Chrome, o Edge ou o Safari atualizados.",
  codecTitle: "Este navegador não mostra o vídeo desta câmera",
  codecText: (codec: string) =>
    `A câmera envia ${codec}, que este navegador não abre. Use o Chrome, o Edge ou o Safari atualizados, ou configure o fluxo extra da câmera em H.264.`,
  announceConnecting: "Conectando à câmera.",
  announceBack: "A câmera voltou. Conectando.",
  announceLive: "Vídeo ao vivo.",
  announceLiveCompat: "Vídeo ao vivo, em modo compatível, com alguns segundos de atraso.",
  announceDropped: "A conexão caiu. Reconectando.",
  announceOffline: "A câmera está offline.",
  announceEnded: "A sessão de vídeo terminou.",
};

type Overlay = {
  icon: LucideIcon | "spinner";
  title: string;
  text: string | null;
  extra?: string | null;
  reconnect: boolean;
  alert: boolean;
};

function overlayFor(state: PlayerState, status: CameraStatus, now: number, touch: boolean): Overlay | null {
  switch (state.kind) {
    case "idle":
      return { icon: "spinner", title: PLAYER_TEXTS.connecting, text: null, reconnect: false, alert: false };
    case "connecting":
      return { icon: "spinner", title: PLAYER_TEXTS.connecting, text: state.compat ? PLAYER_TEXTS.compat : null, reconnect: false, alert: false };
    case "live":
    case "removed":
      return null;
    case "dropped":
      return { icon: "spinner", title: PLAYER_TEXTS.dropped, text: null, reconnect: false, alert: false };
    case "offline": {
      const since = state.since ?? status.since;
      const extra = state.since === null && status.since === null ? PLAYER_TEXTS.neverConnected : since ? PLAYER_TEXTS.offlineSince(formatElapsed(since, now)) : null;
      return { icon: WifiOff, title: PLAYER_TEXTS.offlineTitle, text: PLAYER_TEXTS.offlineText, extra, reconnect: false, alert: false };
    }
    case "paused":
      return { icon: Pause, title: PLAYER_TEXTS.pausedTitle, text: PLAYER_TEXTS.pausedText, reconnect: false, alert: false };
    case "ended":
      return { icon: Clock, title: PLAYER_TEXTS.endedTitle, text: touch ? PLAYER_TEXTS.endedTouch : PLAYER_TEXTS.endedClick, reconnect: true, alert: false };
    case "error":
      switch (state.reason) {
        case "forbidden":
          return { icon: Lock, title: PLAYER_TEXTS.forbiddenTitle, text: PLAYER_TEXTS.forbiddenText, reconnect: false, alert: true };
        case "failed":
          return { icon: TriangleAlert, title: PLAYER_TEXTS.failedTitle, text: state.message, reconnect: true, alert: true };
        case "network":
          return { icon: WifiOff, title: PLAYER_TEXTS.networkTitle, text: PLAYER_TEXTS.networkText, reconnect: true, alert: true };
        case "media":
          return { icon: ServerCrash, title: PLAYER_TEXTS.mediaTitle, text: PLAYER_TEXTS.mediaText, reconnect: true, alert: true };
        case "not_configured":
          return { icon: VideoOff, title: PLAYER_TEXTS.notConfiguredTitle, text: PLAYER_TEXTS.notConfiguredText, reconnect: false, alert: true };
        case "browser":
          return { icon: MonitorX, title: PLAYER_TEXTS.browserTitle, text: PLAYER_TEXTS.browserText, reconnect: false, alert: true };
        case "codec":
          return {
            icon: MonitorX,
            title: PLAYER_TEXTS.codecTitle,
            text: PLAYER_TEXTS.codecText(codecLabel(state.codec ?? status.codec ?? "H.265")),
            reconnect: true,
            alert: true,
          };
      }
  }
}

function politeText(state: PlayerState): string {
  switch (state.kind) {
    case "connecting":
      if (state.compat) return "";
      return state.note === "back" ? PLAYER_TEXTS.announceBack : PLAYER_TEXTS.announceConnecting;
    case "live":
      return state.mode === "hls" ? PLAYER_TEXTS.announceLiveCompat : PLAYER_TEXTS.announceLive;
    case "dropped":
      return PLAYER_TEXTS.announceDropped;
    case "offline":
      return PLAYER_TEXTS.announceOffline;
    case "ended":
      return PLAYER_TEXTS.announceEnded;
    default:
      return "";
  }
}

export type PlayerConnectors = Pick<ControllerDeps, "connectWhep" | "connectHls" | "supportsWebRtc" | "supportsHls" | "mediaOrigin">;

class VideoSlots {
  private readonly elements: (HTMLVideoElement | null)[] = [null, null];
  private removed: () => void = () => undefined;

  set(slot: number, element: HTMLVideoElement | null) {
    this.elements[slot] = element;
  }

  get(slot: number): HTMLVideoElement | null {
    return this.elements[slot] ?? null;
  }

  setOnRemoved(handler: () => void) {
    this.removed = handler;
  }

  onRemoved() {
    this.removed();
  }
}

function browserConnectors(slots: VideoSlots): PlayerConnectors {
  const videoFor = (slot: number) => {
    const video = slots.get(slot);
    if (!video) throw new Error("The player's video element is not mounted");
    return video;
  };
  return {
    supportsWebRtc: hasWebRtc(),
    supportsHls: async () => Boolean((await loadHlsLibrary())?.isSupported()) || hasNativeHls(),
    mediaOrigin: mediaOrigin(),
    connectWhep: (slot, url, token, events) => connectWhep(videoFor(slot), url, token, events),
    connectHls: async (slot, url, token, events) => connectHls(videoFor(slot), url, token, events, await loadHlsLibrary()),
  };
}

type FullscreenVideo = HTMLVideoElement & { webkitEnterFullscreen?: () => void };
type LockableOrientation = ScreenOrientation & { lock?: (orientation: "landscape") => Promise<void> };

function useFullscreen(container: RefObject<HTMLDivElement | null>, video: () => HTMLVideoElement | null) {
  const [active, setActive] = useState(false);
  useEffect(() => {
    const sync = () => setActive(document.fullscreenElement === container.current && container.current !== null);
    document.addEventListener("fullscreenchange", sync);
    return () => document.removeEventListener("fullscreenchange", sync);
  }, [container]);

  const toggle = () => {
    const element = container.current;
    if (!element) return;
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => undefined);
      (screen.orientation as LockableOrientation | undefined)?.unlock?.();
      return;
    }
    if (typeof element.requestFullscreen === "function") {
      void element
        .requestFullscreen()
        .then(() => (screen.orientation as LockableOrientation | undefined)?.lock?.("landscape"))
        .catch(() => undefined);
      return;
    }
    (video() as FullscreenVideo | null)?.webkitEnterFullscreen?.();
  };
  return { active, toggle };
}

export function LivePlayer({
  cameraName,
  cameraId,
  status,
  onRemoved,
  connectors,
}: {
  cameraName: string;
  cameraId: string;
  status: CameraStatus;
  onRemoved: () => void;
  connectors?: PlayerConnectors;
}) {
  const container = useRef<HTMLDivElement>(null);
  const [slots] = useState(() => new VideoSlots());
  const queryClient = useQueryClient();
  const touch = useMediaQuery("(pointer: coarse)");
  const now = useTickingNow();
  const [reconnectPressed, setReconnectPressed] = useState(false);

  useEffect(() => {
    slots.setOnRemoved(onRemoved);
  }, [slots, onRemoved]);

  const [controller] = useState(
    () =>
      new LiveController({
        ...(connectors ?? browserConnectors(slots)),
        issueToken: () => issueViewerToken(cameraId),
        onRemoved: () => slots.onRemoved(),
        onForbidden: () => void queryClient.invalidateQueries({ queryKey: companyKeys.all }),
      }),
  );
  const state = useSyncExternalStore(controller.subscribe, controller.getState, controller.getState);

  useEffect(() => {
    controller.start();
    return () => controller.dispose();
  }, [controller]);

  useEffect(() => {
    controller.setCameraStatus({ state: status.state, since: status.since, codec: status.codec });
  }, [controller, status.state, status.since, status.codec]);

  useEffect(() => {
    const sync = () => controller.setHidden(document.visibilityState === "hidden");
    document.addEventListener("visibilitychange", sync);
    return () => document.removeEventListener("visibilitychange", sync);
  }, [controller]);

  const visibleSlot = state.kind === "live" || state.kind === "dropped" ? state.slot : 0;
  const fullscreen = useFullscreen(container, () => slots.get(visibleSlot));
  const overlay = overlayFor(state, status, now, touch);
  const OverlayIcon = overlay && overlay.icon !== "spinner" ? overlay.icon : null;
  const live = state.kind === "live";

  return (
    <div className="flex flex-col gap-2">
      <div
        ref={container}
        role="region"
        aria-label={PLAYER_TEXTS.region(cameraName)}
        className="relative aspect-video max-h-[70dvh] w-full overflow-hidden bg-black sm:rounded-lg"
      >
        {[0, 1].map((slot) => (
          <video
            key={slot}
            ref={(element) => slots.set(slot, element)}
            aria-hidden="true"
            muted
            playsInline
            autoPlay
            className={cn(
              "absolute inset-0 size-full object-contain",
              slot !== visibleSlot && "opacity-0",
              state.kind === "dropped" && "opacity-40",
            )}
          />
        ))}
        {live ? (
          <span className="absolute top-2 left-2 inline-flex items-center gap-1.5 rounded-md bg-black/60 px-2 py-1 text-sm font-medium text-white">
            <Radio aria-hidden="true" className={cn("size-4", state.mode === "hls" ? "text-info" : "text-success", "motion-safe:animate-pulse")} />
            {state.mode === "hls" ? PLAYER_TEXTS.liveCompat : PLAYER_TEXTS.live}
          </span>
        ) : null}
        {overlay ? (
          <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 bg-black/60 p-4 text-center text-white">
            {overlay.icon === "spinner" ? <Spinner aria-hidden="true" className="size-8" /> : OverlayIcon ? <OverlayIcon aria-hidden="true" className="size-8" /> : null}
            <p className="text-base font-semibold">{overlay.title}</p>
            {overlay.text ? <p className="max-w-prose text-sm text-white/80">{overlay.text}</p> : null}
            {overlay.extra ? <p className="text-sm text-white/80 tabular-nums">{overlay.extra}</p> : null}
            {overlay.reconnect ? (
              <Button
                type="button"
                variant="secondary"
                autoFocus={reconnectPressed}
                className="max-sm:h-11"
                onClick={() => {
                  setReconnectPressed(true);
                  controller.reconnect();
                }}
              >
                {PLAYER_TEXTS.reconnect}
              </Button>
            ) : null}
          </div>
        ) : null}
        <div className="absolute right-2 bottom-2 flex items-center gap-2 rounded-md bg-black/60 p-1 text-white">
          <span className="inline-flex items-center gap-1.5 px-1 text-sm">
            <VolumeX aria-hidden="true" className="size-4" />
            {PLAYER_TEXTS.noAudio}
          </span>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            aria-label={fullscreen.active ? PLAYER_TEXTS.exitFullscreen : PLAYER_TEXTS.fullscreen}
            className="size-9 text-white hover:bg-white/20 hover:text-white pointer-coarse:size-11"
            onClick={fullscreen.toggle}
          >
            {fullscreen.active ? <Minimize2 aria-hidden="true" /> : <Maximize2 aria-hidden="true" />}
          </Button>
        </div>
        <p aria-live="polite" className="sr-only">
          {politeText(state)}
        </p>
        <p role="alert" className="sr-only">
          {overlay?.alert ? overlay.title : ""}
        </p>
      </div>
      {live && state.mode === "hls" ? <p className="text-sm text-muted-foreground">{PLAYER_TEXTS.delay}</p> : null}
    </div>
  );
}
