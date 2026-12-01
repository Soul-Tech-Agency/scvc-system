import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ConnectionError, type ConnectionEvents } from "./connection";
import { connectHls, HLS_START_TIMEOUT_MS, type HlsLibrary } from "./hls";

const URL_HLS = "https://media.exemplo.com.br/cam/x/index.m3u8";

type Attached = ConnectionEvents & { onFatal: () => void };

function aLibrary(onAttach: (events: Attached) => void = () => undefined) {
  const close = vi.fn();
  const attached: Attached[] = [];
  const library: HlsLibrary = {
    isSupported: () => true,
    attach: (_video, _url, _token, events) => {
      attached.push(events);
      onAttach(events);
      return { close };
    },
  };
  return { library, close, attached };
}

const anEvents = () => ({ onPlaying: vi.fn(), onDropped: vi.fn(), onDecodeError: vi.fn() });

async function reasonOf(outcome: Promise<unknown>): Promise<string | null> {
  const error = await outcome;
  return error instanceof ConnectionError ? error.reason : null;
}

describe("connectHls with hls.js", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("gives up after 15 seconds without a first frame and closes the attempt", async () => {
    const { library, close } = aLibrary();
    const outcome = connectHls(document.createElement("video"), URL_HLS, "token", anEvents(), library).catch((error: unknown) => error);
    await vi.advanceTimersByTimeAsync(HLS_START_TIMEOUT_MS - 1);
    expect(close).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(await reasonOf(outcome)).toBe("timeout");
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("fails and closes on a fatal error before the first frame", async () => {
    const { library, close, attached } = aLibrary();
    const outcome = connectHls(document.createElement("video"), URL_HLS, "token", anEvents(), library).catch((error: unknown) => error);
    attached[0].onFatal();
    expect(await reasonOf(outcome)).toBe("failed");
    expect(close).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(HLS_START_TIMEOUT_MS);
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("closes the attempt when the fatal error comes during attach", async () => {
    const { library, close } = aLibrary((events) => events.onFatal());
    const outcome = connectHls(document.createElement("video"), URL_HLS, "token", anEvents(), library).catch((error: unknown) => error);
    expect(await reasonOf(outcome)).toBe("failed");
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("starts at the first frame, clears the limit, and reports a later fatal error as a drop", async () => {
    const { library, close, attached } = aLibrary();
    const events = anEvents();
    const outcome = connectHls(document.createElement("video"), URL_HLS, "token", events, library);
    attached[0].onPlaying();
    const connection = await outcome;
    expect(events.onPlaying).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(HLS_START_TIMEOUT_MS);
    expect(close).not.toHaveBeenCalled();
    attached[0].onFatal();
    expect(events.onDropped).toHaveBeenCalledTimes(1);
    connection.close();
    expect(close).toHaveBeenCalledTimes(1);
  });
});
