import { ConnectionError, type Connection, type ConnectionEvents } from "./connection";

export const HLS_START_TIMEOUT_MS = 15_000;

export type HlsLibrary = {
  isSupported: () => boolean;
  attach: (video: HTMLVideoElement, url: string, token: string, events: ConnectionEvents & { onFatal: () => void }) => Connection;
};

export async function loadHlsLibrary(): Promise<HlsLibrary | null> {
  try {
    const { default: Hls, ErrorDetails, Events } = await import("hls.js");
    const codecErrors: readonly string[] = [
      ErrorDetails.MANIFEST_INCOMPATIBLE_CODECS_ERROR,
      ErrorDetails.BUFFER_ADD_CODEC_ERROR,
      ErrorDetails.BUFFER_INCOMPATIBLE_CODECS_ERROR,
    ];
    return {
      isSupported: () => Hls.isSupported(),
      attach: (video, url, token, events) => {
        const hls = new Hls({
          xhrSetup: (xhr) => xhr.setRequestHeader("Authorization", `Bearer ${token}`),
        });
        const onPlaying = () => events.onPlaying();
        video.addEventListener("playing", onPlaying);
        hls.on(Events.ERROR, (_event, data) => {
          if (!data.fatal) return;
          if (codecErrors.includes(data.details)) events.onDecodeError();
          else events.onFatal();
        });
        hls.on(Events.MANIFEST_PARSED, () => void video.play().catch(() => undefined));
        hls.loadSource(url);
        hls.attachMedia(video);
        return {
          close: () => {
            video.removeEventListener("playing", onPlaying);
            hls.destroy();
          },
        };
      },
    };
  } catch {
    return null;
  }
}

const HLS_MIME = "application/vnd.apple.mpegurl";

export function hasNativeHls(): boolean {
  if (typeof document === "undefined") return false;
  return document.createElement("video").canPlayType(HLS_MIME) !== "";
}

function withViewerToken(url: string, token: string): string {
  const target = new URL(url);
  target.searchParams.set("vt", token);
  return target.toString();
}

function playWithLibrary(
  library: HlsLibrary,
  video: HTMLVideoElement,
  url: string,
  token: string,
  events: ConnectionEvents,
): Promise<Connection> {
  return new Promise((resolve, reject) => {
    let started = false;
    let settled = false;
    let connection: Connection | null = null;
    const giveUp = (reason: "timeout" | "failed") => {
      if (settled) return;
      settled = true;
      window.clearTimeout(timer);
      connection?.close();
      reject(new ConnectionError(reason));
    };
    const timer = window.setTimeout(() => giveUp("timeout"), HLS_START_TIMEOUT_MS);
    const attached = library.attach(video, url, token, {
      onPlaying: () => {
        if (!started) {
          started = true;
          settled = true;
          window.clearTimeout(timer);
          resolve({ close: () => connection?.close() });
        }
        events.onPlaying();
      },
      onDropped: events.onDropped,
      onDecodeError: events.onDecodeError,
      onFatal: () => {
        if (started) {
          events.onDropped();
          return;
        }
        giveUp("failed");
      },
    });
    connection = attached;
    if (settled && !started) attached.close();
  });
}

function playNative(video: HTMLVideoElement, url: string, token: string, events: ConnectionEvents): Promise<Connection> {
  return new Promise((resolve, reject) => {
    let started = false;
    let closed = false;
    const close = () => {
      if (closed) return;
      closed = true;
      window.clearTimeout(timer);
      video.removeEventListener("playing", onPlaying);
      video.removeEventListener("error", onError);
      video.removeAttribute("src");
      video.load();
    };
    const giveUp = (reason: "timeout" | "failed") => {
      close();
      reject(new ConnectionError(reason));
    };
    const timer = window.setTimeout(() => giveUp("timeout"), HLS_START_TIMEOUT_MS);
    function onPlaying() {
      if (!started) {
        started = true;
        window.clearTimeout(timer);
        resolve({ close });
      }
      events.onPlaying();
    }
    function onError() {
      if (!started) {
        giveUp("failed");
        return;
      }
      if (video.error?.code === MediaError.MEDIA_ERR_DECODE) events.onDecodeError();
      else events.onDropped();
    }
    video.addEventListener("playing", onPlaying);
    video.addEventListener("error", onError);
    video.src = withViewerToken(url, token);
    void video.play().catch(() => undefined);
  });
}

export async function connectHls(
  video: HTMLVideoElement,
  url: string,
  token: string,
  events: ConnectionEvents,
  library: HlsLibrary | null,
): Promise<Connection> {
  if (library?.isSupported()) return playWithLibrary(library, video, url, token, events);
  if (!hasNativeHls()) throw new ConnectionError("unsupported");
  return playNative(video, url, token, events);
}
