import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError, networkError } from "@/lib/api/api-error";

import type { ViewerToken } from "../api/cameras";
import { aViewerToken, MEDIA_URL } from "../test/factories";
import { ConnectionError, type ConnectionEvents } from "./connection";
import { LiveController, type ControllerDeps } from "./live-controller";

type Opened = { slot: number; mode: "webrtc" | "hls"; events: ConnectionEvents; close: ReturnType<typeof vi.fn> };

function setup(overrides: Partial<ControllerDeps> = {}, tokens: (ViewerToken | Error)[] = []) {
  const opened: Opened[] = [];
  const queue = [...tokens];
  const open = (mode: "webrtc" | "hls") =>
    vi.fn(async (slot: number, _url: string, _token: string, events: ConnectionEvents) => {
      const connection = { slot, mode, events, close: vi.fn() };
      opened.push(connection);
      return connection;
    });
  const deps: ControllerDeps = {
    issueToken: vi.fn(async () => {
      const next = queue.length > 1 ? queue.shift() : queue[0];
      const value = next ?? aViewerToken();
      if (value instanceof Error) throw value;
      return value;
    }),
    connectWhep: open("webrtc"),
    connectHls: open("hls"),
    supportsWebRtc: true,
    supportsHls: async () => true,
    mediaOrigin: MEDIA_URL,
    onForbidden: vi.fn(),
    onRemoved: vi.fn(),
    ...overrides,
  };
  const controller = new LiveController(deps);
  return { controller, deps, opened };
}

const flush = () => vi.advanceTimersByTimeAsync(0);

describe("LiveController", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("connects over WebRTC and is live at the first frame", async () => {
    const { controller, opened } = setup();
    controller.start();
    expect(controller.getState()).toEqual({ kind: "connecting", compat: false, note: null });
    await flush();
    expect(opened).toHaveLength(1);
    opened[0].events.onPlaying();
    expect(controller.getState()).toEqual({ kind: "live", mode: "webrtc", slot: 0 });
  });

  it("goes offline without the media server when the token says offline", async () => {
    const { controller, deps } = setup({}, [aViewerToken({ status: { state: "offline", since: "2026-11-30T11:35:00Z", codec: null } })]);
    controller.start();
    await flush();
    expect(controller.getState()).toEqual({ kind: "offline", since: "2026-11-30T11:35:00Z" });
    expect(deps.connectWhep).not.toHaveBeenCalled();
  });

  it("falls back to HLS when WHEP does not connect", async () => {
    const { controller, opened } = setup({
      connectWhep: vi.fn(async () => {
        throw new ConnectionError("timeout");
      }),
    });
    controller.start();
    await flush();
    expect(opened.map((each) => each.mode)).toEqual(["hls"]);
    opened[0].events.onPlaying();
    expect(controller.getState()).toEqual({ kind: "live", mode: "hls", slot: 0 });
  });

  it("shows the compatible-mode wait while HLS opens", async () => {
    let resolveHls: (value: { close: () => void }) => void = () => undefined;
    const { controller } = setup({
      connectWhep: vi.fn(async () => {
        throw new ConnectionError("failed");
      }),
      connectHls: vi.fn(() => new Promise<{ close: () => void }>((resolve) => (resolveHls = resolve))),
    });
    controller.start();
    await flush();
    expect(controller.getState()).toEqual({ kind: "connecting", compat: true, note: null });
    resolveHls({ close: () => undefined });
  });

  it("renews the session a minute before it ends and swaps at the new first frame", async () => {
    const { controller, deps, opened } = setup();
    controller.start();
    await flush();
    opened[0].events.onPlaying();
    await vi.advanceTimersByTimeAsync(839_000);
    expect(deps.issueToken).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(deps.issueToken).toHaveBeenCalledTimes(2);
    expect(opened[1].slot).toBe(1);
    expect(controller.getState()).toEqual({ kind: "live", mode: "webrtc", slot: 0 });
    opened[1].events.onPlaying();
    expect(opened[0].close).toHaveBeenCalled();
    expect(controller.getState()).toEqual({ kind: "live", mode: "webrtc", slot: 1 });
  });

  it("ends the session when the renewal fails", async () => {
    const { controller, opened } = setup({}, [aViewerToken(), new ApiError({ status: 500, code: "internal", message: "Erro interno." })]);
    controller.start();
    await flush();
    opened[0].events.onPlaying();
    await vi.advanceTimersByTimeAsync(900_000);
    expect(controller.getState()).toEqual({ kind: "ended" });
  });

  it("retries a dropped connection at 2, 5 and 15 seconds, then shows the media server error", async () => {
    const { controller, deps, opened } = setup();
    controller.start();
    await flush();
    opened[0].events.onPlaying();
    vi.mocked(deps.connectWhep).mockRejectedValue(new ConnectionError("failed"));
    vi.mocked(deps.connectHls).mockRejectedValue(new ConnectionError("failed"));
    opened[0].events.onDropped();
    expect(controller.getState()).toEqual({ kind: "dropped", slot: 0 });
    await vi.advanceTimersByTimeAsync(2_000);
    expect(deps.issueToken).toHaveBeenCalledTimes(2);
    expect(controller.getState().kind).toBe("dropped");
    await vi.advanceTimersByTimeAsync(5_000);
    expect(deps.issueToken).toHaveBeenCalledTimes(3);
    await vi.advanceTimersByTimeAsync(15_000);
    expect(deps.issueToken).toHaveBeenCalledTimes(4);
    expect(controller.getState()).toMatchObject({ kind: "error", reason: "media" });
  });

  it("follows the page's status: offline stops the video, online reconnects by itself", async () => {
    const { controller, opened } = setup();
    controller.start();
    await flush();
    opened[0].events.onPlaying();
    controller.setCameraStatus({ state: "offline", since: "2026-11-30T11:59:00Z", codec: "H264" });
    expect(opened[0].close).toHaveBeenCalled();
    expect(controller.getState()).toEqual({ kind: "offline", since: "2026-11-30T11:59:00Z" });
    controller.setCameraStatus({ state: "online", since: "2026-11-30T12:00:00Z", codec: "H264" });
    expect(controller.getState()).toEqual({ kind: "connecting", compat: false, note: "back" });
  });

  it("pauses after 60 seconds hidden and resumes when visible", async () => {
    const { controller, opened } = setup();
    controller.start();
    await flush();
    opened[0].events.onPlaying();
    controller.setHidden(true);
    await vi.advanceTimersByTimeAsync(59_000);
    expect(controller.getState().kind).toBe("live");
    await vi.advanceTimersByTimeAsync(1_000);
    expect(controller.getState()).toEqual({ kind: "paused" });
    expect(opened[0].close).toHaveBeenCalled();
    controller.setHidden(false);
    expect(controller.getState().kind).toBe("connecting");
  });

  it("does not pause when the tab comes back within 60 seconds", async () => {
    const { controller, opened } = setup();
    controller.start();
    await flush();
    opened[0].events.onPlaying();
    controller.setHidden(true);
    await vi.advanceTimersByTimeAsync(30_000);
    controller.setHidden(false);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(controller.getState().kind).toBe("live");
  });

  it.each([
    [new ApiError({ status: 403, code: "forbidden", message: "Sem permissão." }), { kind: "error", reason: "forbidden" }],
    [networkError(), { kind: "error", reason: "network" }],
    [new ApiError({ status: 500, code: "internal", message: "Não foi possível registrar." }), { kind: "error", reason: "failed", message: "Não foi possível registrar." }],
  ])("maps a token failure to its state", async (failure, expected) => {
    const { controller } = setup({}, [failure]);
    controller.start();
    await flush();
    expect(controller.getState()).toMatchObject(expected);
  });

  it("tells the page about a removed camera and a lost permission", async () => {
    const removed = setup({}, [new ApiError({ status: 404, code: "not_found", message: "Registro não encontrado." })]);
    removed.controller.start();
    await flush();
    expect(removed.controller.getState()).toEqual({ kind: "removed" });
    expect(removed.deps.onRemoved).toHaveBeenCalled();
    const forbidden = setup({}, [new ApiError({ status: 403, code: "forbidden", message: "Sem permissão." })]);
    forbidden.controller.start();
    await flush();
    expect(forbidden.deps.onForbidden).toHaveBeenCalled();
  });

  it("refuses URLs outside the configured media origin", async () => {
    const empty = setup({ mediaOrigin: null });
    empty.controller.start();
    await flush();
    expect(empty.controller.getState()).toMatchObject({ kind: "error", reason: "not_configured" });
    const other = setup({}, [aViewerToken({ whep_url: "https://other.example/cam/x/whep" })]);
    other.controller.start();
    await flush();
    expect(other.controller.getState()).toMatchObject({ kind: "error", reason: "not_configured" });
    expect(other.deps.connectWhep).not.toHaveBeenCalled();
  });

  it("retries once with a new token when the media server refuses, then ends the session", async () => {
    const { controller, deps } = setup({
      connectWhep: vi.fn(async () => {
        throw new ConnectionError("refused");
      }),
    });
    controller.start();
    await flush();
    expect(deps.issueToken).toHaveBeenCalledTimes(2);
    expect(controller.getState()).toEqual({ kind: "ended" });
  });

  it("says the browser cannot play when it has neither WebRTC nor HLS", async () => {
    const { controller } = setup({ supportsWebRtc: false, supportsHls: async () => false });
    controller.start();
    await flush();
    expect(controller.getState()).toMatchObject({ kind: "error", reason: "browser" });
  });

  it("shows the codec error when an H.265 stream gives no frame in 10 seconds", async () => {
    const { controller } = setup({}, [aViewerToken({ status: { state: "online", since: null, codec: "H265" } })]);
    controller.start();
    await flush();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(controller.getState()).toMatchObject({ kind: "error", reason: "codec", codec: "H265" });
  });

  it("reconnects with a new token", async () => {
    const { controller, deps } = setup({}, [networkError(), aViewerToken()]);
    controller.start();
    await flush();
    expect(controller.getState()).toMatchObject({ kind: "error", reason: "network" });
    controller.reconnect();
    await flush();
    expect(deps.issueToken).toHaveBeenCalledTimes(2);
    expect(deps.connectWhep).toHaveBeenCalledTimes(1);
  });

  it("closes a connection that opens after the page was left", async () => {
    const close = vi.fn();
    let resolveWhep: (value: { close: () => void }) => void = () => undefined;
    const { controller } = setup({ connectWhep: vi.fn(() => new Promise<{ close: () => void }>((resolve) => (resolveWhep = resolve))) });
    controller.start();
    await flush();
    controller.dispose();
    resolveWhep({ close });
    await flush();
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("closes an HLS connection that opens after the camera went offline", async () => {
    const close = vi.fn();
    let resolveHls: (value: { close: () => void }) => void = () => undefined;
    const { controller } = setup({
      supportsWebRtc: false,
      connectHls: vi.fn(() => new Promise<{ close: () => void }>((resolve) => (resolveHls = resolve))),
    });
    controller.start();
    await flush();
    controller.setCameraStatus({ state: "offline", since: "2026-11-30T11:35:00Z", codec: "H264" });
    resolveHls({ close });
    await flush();
    expect(close).toHaveBeenCalledTimes(1);
    expect(controller.getState()).toEqual({ kind: "offline", since: "2026-11-30T11:35:00Z" });
  });

  it("does not renew onto URLs outside the configured media origin", async () => {
    const { controller, deps, opened } = setup({}, [aViewerToken(), aViewerToken({ hls_url: "https://other.example/cam/x/index.m3u8" })]);
    controller.start();
    await flush();
    opened[0].events.onPlaying();
    await vi.advanceTimersByTimeAsync(840_000);
    expect(deps.issueToken).toHaveBeenCalledTimes(2);
    expect(deps.connectWhep).toHaveBeenCalledTimes(1);
    expect(opened[0].close).toHaveBeenCalled();
    expect(controller.getState()).toMatchObject({ kind: "error", reason: "not_configured" });
  });
});
