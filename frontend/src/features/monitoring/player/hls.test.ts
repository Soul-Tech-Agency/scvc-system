import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ConnectionError } from "./connection";
import { connectHls, HLS_START_TIMEOUT_MS } from "./hls";

const URL_HLS = "https://media.exemplo.com.br/cam/x/index.m3u8";

function nativeVideo() {
  vi.spyOn(HTMLMediaElement.prototype, "canPlayType").mockReturnValue("maybe");
  vi.spyOn(HTMLMediaElement.prototype, "load").mockImplementation(() => undefined);
  vi.spyOn(HTMLMediaElement.prototype, "play").mockResolvedValue(undefined);
  return document.createElement("video");
}

const anEvents = () => ({ onPlaying: vi.fn(), onDropped: vi.fn(), onDecodeError: vi.fn() });

describe("connectHls, native player", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it("gives up when the stream does not start, and leaves no listener behind", async () => {
    const video = nativeVideo();
    const events = anEvents();
    const outcome = connectHls(video, URL_HLS, "token", events, null).catch((error: unknown) => error);
    expect(video.getAttribute("src")).toBe(`${URL_HLS}?vt=token`);
    await vi.advanceTimersByTimeAsync(HLS_START_TIMEOUT_MS);
    const error = await outcome;
    expect(error).toBeInstanceOf(ConnectionError);
    expect((error as ConnectionError).reason).toBe("timeout");
    expect(video.hasAttribute("src")).toBe(false);
    video.dispatchEvent(new Event("playing"));
    expect(events.onPlaying).not.toHaveBeenCalled();
  });

  it("removes its listeners on close, so an old attempt never touches the next one", async () => {
    const video = nativeVideo();
    const first = anEvents();
    const opening = connectHls(video, URL_HLS, "token", first, null);
    video.dispatchEvent(new Event("playing"));
    const connection = await opening;
    expect(first.onPlaying).toHaveBeenCalledTimes(1);
    connection.close();
    const second = anEvents();
    const rejected = connectHls(video, URL_HLS, "token-2", second, null).catch((error: unknown) => error);
    video.dispatchEvent(new Event("error"));
    video.dispatchEvent(new Event("playing"));
    expect(first.onDropped).not.toHaveBeenCalled();
    expect(first.onPlaying).toHaveBeenCalledTimes(1);
    expect(second.onPlaying).not.toHaveBeenCalled();
    expect(await rejected).toBeInstanceOf(ConnectionError);
  });
});
