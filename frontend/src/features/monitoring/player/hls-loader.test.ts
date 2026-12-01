import { describe, expect, it, vi } from "vitest";

const created: FakeHls[] = [];

class FakeHls {
  static isSupported = () => true;
  handlers = new Map<string, (event: string, data: { fatal: boolean; details: string }) => void>();
  source: string | null = null;
  media: HTMLVideoElement | null = null;
  destroyed = false;
  constructor(readonly config: { xhrSetup: (xhr: XMLHttpRequest) => void }) {
    created.push(this);
  }
  on(event: string, handler: (event: string, data: { fatal: boolean; details: string }) => void) {
    this.handlers.set(event, handler);
  }
  loadSource(url: string) {
    this.source = url;
  }
  attachMedia(video: HTMLVideoElement) {
    this.media = video;
  }
  destroy() {
    this.destroyed = true;
  }
}

vi.mock("hls.js", () => ({
  default: FakeHls,
  Events: { ERROR: "hlsError", MANIFEST_PARSED: "hlsManifestParsed" },
  ErrorDetails: {
    MANIFEST_INCOMPATIBLE_CODECS_ERROR: "manifestIncompatibleCodecsError",
    BUFFER_ADD_CODEC_ERROR: "bufferAddCodecError",
    BUFFER_INCOMPATIBLE_CODECS_ERROR: "bufferIncompatibleCodecsError",
  },
}));

const { loadHlsLibrary } = await import("./hls");

describe("loadHlsLibrary", () => {
  it("plays the URL with the token in the Authorization header, maps fatal errors, and destroys on close", async () => {
    const library = await loadHlsLibrary();
    expect(library?.isSupported()).toBe(true);
    const video = document.createElement("video");
    const events = { onPlaying: vi.fn(), onDropped: vi.fn(), onDecodeError: vi.fn(), onFatal: vi.fn() };
    const connection = library?.attach(video, "https://media.exemplo.com.br/cam/x/index.m3u8", "tok", events);
    const hls = created[0];
    expect(hls.source).toBe("https://media.exemplo.com.br/cam/x/index.m3u8");
    expect(hls.media).toBe(video);
    const xhr = { setRequestHeader: vi.fn() };
    hls.config.xhrSetup(xhr as unknown as XMLHttpRequest);
    expect(xhr.setRequestHeader).toHaveBeenCalledWith("Authorization", "Bearer tok");

    video.dispatchEvent(new Event("playing"));
    expect(events.onPlaying).toHaveBeenCalledTimes(1);

    const onError = hls.handlers.get("hlsError");
    onError?.("hlsError", { fatal: false, details: "fragLoadError" });
    expect(events.onFatal).not.toHaveBeenCalled();
    onError?.("hlsError", { fatal: true, details: "bufferAddCodecError" });
    expect(events.onDecodeError).toHaveBeenCalledTimes(1);
    onError?.("hlsError", { fatal: true, details: "fragLoadError" });
    expect(events.onFatal).toHaveBeenCalledTimes(1);

    connection?.close();
    expect(hls.destroyed).toBe(true);
    video.dispatchEvent(new Event("playing"));
    expect(events.onPlaying).toHaveBeenCalledTimes(1);
  });
});
