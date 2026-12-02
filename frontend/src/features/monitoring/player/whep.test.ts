import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ConnectionError } from "./connection";
import { connectWhep, sessionUrl, WHEP_REQUEST_TIMEOUT_MS } from "./whep";

class FakePeer extends EventTarget {
  static last: FakePeer | null = null;
  iceGatheringState = "complete";
  iceConnectionState = "new";
  localDescription = { type: "offer", sdp: "offer" };
  addTransceiver = vi.fn();
  createOffer = vi.fn(async () => ({ type: "offer", sdp: "offer" }));
  setLocalDescription = vi.fn(async () => undefined);
  setRemoteDescription = vi.fn(async () => undefined);
  close = vi.fn();
  constructor() {
    super();
    FakePeer.last = this;
  }
}

const events = { onPlaying: vi.fn(), onDropped: vi.fn(), onDecodeError: vi.fn() };
const WHEP_URL = "https://media.exemplo.com.br/cam/x/whep";

describe("connectWhep", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal("RTCPeerConnection", FakePeer);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("gives up with a timeout when the media server does not answer the offer", async () => {
    const fetch = vi.fn(
      (_url: string, init: RequestInit) =>
        new Promise<Response>((_resolve, reject) => {
          init.signal?.addEventListener("abort", () => reject(new DOMException("aborted", "AbortError")));
        }),
    );
    vi.stubGlobal("fetch", fetch);
    const attempt = connectWhep(document.createElement("video"), WHEP_URL, "token", events);
    const outcome = attempt.catch((error: unknown) => error);
    await vi.advanceTimersByTimeAsync(WHEP_REQUEST_TIMEOUT_MS);
    const error = await outcome;
    expect(error).toBeInstanceOf(ConnectionError);
    expect((error as ConnectionError).reason).toBe("timeout");
    expect(FakePeer.last?.close).toHaveBeenCalled();
    expect(fetch).toHaveBeenCalledTimes(1);
  });
});

describe("sessionUrl", () => {
  it("keeps the session URL only on the media origin", () => {
    expect(sessionUrl("/cam/x/whep/session/1", WHEP_URL)).toBe("https://media.exemplo.com.br/cam/x/whep/session/1");
    expect(sessionUrl("https://other.example/session/1", WHEP_URL)).toBeNull();
    expect(sessionUrl(null, WHEP_URL)).toBeNull();
  });
});
