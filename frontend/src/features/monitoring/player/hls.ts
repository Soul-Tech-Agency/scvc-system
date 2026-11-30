import { ConnectionError, type Connection, type ConnectionEvents } from "./connection";

export type HlsLibrary = {
  isSupported: () => boolean;
  attach: (video: HTMLVideoElement, url: string, token: string, events: ConnectionEvents & { onFatal: () => void }) => Connection;
};

export async function loadHlsLibrary(): Promise<HlsLibrary | null> {
  return null;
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

function waitForStart(video: HTMLVideoElement, events: ConnectionEvents, close: () => void): Promise<Connection> {
  return new Promise((resolve, reject) => {
    let started = false;
    const onPlaying = () => {
      if (!started) {
        started = true;
        resolve({ close });
      }
      events.onPlaying();
    };
    const onError = () => {
      if (!started) {
        close();
        reject(new ConnectionError("failed"));
        return;
      }
      if (video.error?.code === MediaError.MEDIA_ERR_DECODE) events.onDecodeError();
      else events.onDropped();
    };
    video.addEventListener("playing", onPlaying);
    video.addEventListener("error", onError);
  });
}

export async function connectHls(
  video: HTMLVideoElement,
  url: string,
  token: string,
  events: ConnectionEvents,
  library: HlsLibrary | null,
): Promise<Connection> {
  if (library?.isSupported()) {
    return new Promise((resolve, reject) => {
      let started = false;
      const connection = library.attach(video, url, token, {
        onPlaying: () => {
          if (!started) {
            started = true;
            resolve(connection);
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
          connection.close();
          reject(new ConnectionError("failed"));
        },
      });
    });
  }
  if (!hasNativeHls()) throw new ConnectionError("unsupported");
  const close = () => {
    video.removeAttribute("src");
    video.load();
  };
  const started = waitForStart(video, events, close);
  video.src = withViewerToken(url, token);
  void video.play().catch(() => undefined);
  return started;
}
