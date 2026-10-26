import { afterEach, describe, expect, it, vi } from "vitest";

import {
  MEDIA_MESSAGES,
  PhotoReadError,
  neutralFileName,
  reducedPhotoProblem,
  isPlayableVideo,
  mediaKind,
  mediaProblem,
  reducePhoto,
  reducedSize,
} from "./media";

function fileOf(name: string, type: string, size = 10): File {
  const file = new File(["x"], name, { type });
  Object.defineProperty(file, "size", { value: size });
  return file;
}

describe("photos and videos on the device (6.17)", () => {
  it("tells a photo from a video by its type, then by its extension", () => {
    expect(mediaKind(fileOf("a.jpg", "image/jpeg"))).toBe("photo");
    expect(mediaKind(fileOf("a.heic", "image/heic"))).toBe("photo");
    expect(mediaKind(fileOf("a.mov", "video/quicktime"))).toBe("video");
    expect(mediaKind(fileOf("a.webm", ""))).toBe("video");
    expect(mediaKind(fileOf("a.gif", "image/gif"))).toBeNull();
    expect(mediaKind(fileOf("a.pdf", ""))).toBeNull();
  });

  it("refuses with the API's words", () => {
    expect(mediaProblem(fileOf("a.gif", "image/gif"))).toBe(MEDIA_MESSAGES.type);
    expect(mediaProblem(fileOf("a.jpg", "image/jpeg", 0))).toBe("O arquivo está vazio.");
    expect(mediaProblem(fileOf("a.mp4", "video/mp4", 61 * 1024 * 1024))).toBe(
      "O vídeo passa de 60 MB. Grave um vídeo mais curto.",
    );
    expect(mediaProblem(fileOf("a.jpg", "image/jpeg", 11 * 1024 * 1024))).toBeNull();
    expect(mediaProblem(fileOf("a.mp4", "video/mp4", 60 * 1024 * 1024))).toBeNull();
  });

  it("checks the 10 MB of a photo only after it is reduced", () => {
    expect(mediaProblem(fileOf("a.jpg", "image/jpeg", 25 * 1024 * 1024))).toBeNull();
    expect(reducedPhotoProblem(fileOf("foto.jpg", "image/jpeg", 10 * 1024 * 1024))).toBeNull();
    expect(reducedPhotoProblem(fileOf("foto.jpg", "image/jpeg", 10 * 1024 * 1024 + 1))).toBe("A foto passa de 10 MB.");
    expect(reducedPhotoProblem(fileOf("foto.jpg", "image/jpeg", 0))).toBe("O arquivo está vazio.");
  });

  it("gives a file a neutral name by its type, never the device's", () => {
    expect(neutralFileName("image/jpeg")).toBe("foto.jpg");
    expect(neutralFileName("video/quicktime")).toBe("video.mov");
    expect(neutralFileName("VIDEO/MP4")).toBe("video.mp4");
    expect(neutralFileName("")).toBe("arquivo");
  });

  it("keeps the long side at most 2,048 px and a small photo at its size", () => {
    expect(reducedSize(4_000, 3_000)).toEqual({ width: 2_048, height: 1_536 });
    expect(reducedSize(3_000, 4_000)).toEqual({ width: 1_536, height: 2_048 });
    expect(reducedSize(800, 600)).toEqual({ width: 800, height: 600 });
  });
});

describe("reducePhoto", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("decodes with the orientation, paints a white background, and encodes a JPEG", async () => {
    const close = vi.fn();
    const createImageBitmap = vi.fn(async () => ({ width: 4_000, height: 3_000, close }));
    vi.stubGlobal("createImageBitmap", createImageBitmap);
    const context = { fillStyle: "", fillRect: vi.fn(), drawImage: vi.fn() };
    const canvas = {
      width: 0,
      height: 0,
      getContext: vi.fn(() => context),
      toBlob: (callback: (blob: Blob | null) => void, type: string) =>
        callback(new Blob(["jpeg"], { type })),
    };
    const create = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation((tag: string) =>
      tag === "canvas" ? (canvas as unknown as HTMLCanvasElement) : create(tag),
    );

    const reduced = await reducePhoto(fileOf("IMG_0001.HEIC", "image/heic"));

    expect(createImageBitmap).toHaveBeenCalledWith(expect.any(File), { imageOrientation: "from-image" });
    expect(context.drawImage).toHaveBeenCalledWith(expect.anything(), 0, 0, 2_048, 1_536);
    expect(context.fillStyle).toBe("white");
    expect(context.fillRect).toHaveBeenCalledWith(0, 0, 2_048, 1_536);
    expect(reduced.type).toBe("image/jpeg");
    expect(reduced.name).toBe("foto.jpg");
    expect(close).toHaveBeenCalled();
    expect(canvas.width).toBe(0);
    expect(canvas.height).toBe(0);
  });

  it("decodes again without the orientation option on a browser that refuses it", async () => {
    const close = vi.fn();
    const createImageBitmap = vi.fn(async (_file: Blob, options?: ImageBitmapOptions) => {
      if (options) throw new TypeError("imageOrientation");
      return { width: 800, height: 600, close };
    });
    vi.stubGlobal("createImageBitmap", createImageBitmap);
    const canvas = {
      width: 0,
      height: 0,
      getContext: () => ({ fillStyle: "", fillRect: vi.fn(), drawImage: vi.fn() }),
      toBlob: (callback: (blob: Blob | null) => void, type: string) => callback(new Blob(["jpeg"], { type })),
    };
    const create = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation((tag: string) =>
      tag === "canvas" ? (canvas as unknown as HTMLCanvasElement) : create(tag),
    );

    const reduced = await reducePhoto(fileOf("a.jpg", "image/jpeg"));

    expect(createImageBitmap).toHaveBeenCalledTimes(2);
    expect(createImageBitmap.mock.calls[1]).toHaveLength(1);
    expect(reduced.type).toBe("image/jpeg");
    expect(close).toHaveBeenCalled();
  });

  it("says the photo cannot be read when the browser cannot decode it, and goes on with the next", async () => {
    vi.stubGlobal(
      "createImageBitmap",
      vi.fn(async () => {
        throw new Error("decode");
      }),
    );

    await expect(reducePhoto(fileOf("a.heic", "image/heic"))).rejects.toBeInstanceOf(PhotoReadError);
    await expect(reducePhoto(fileOf("b.heic", "image/heic"))).rejects.toThrow(
      "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.",
    );
  });

  it("reduces one photo at a time", async () => {
    const order: string[] = [];
    let release: () => void = () => undefined;
    vi.stubGlobal(
      "createImageBitmap",
      vi.fn(async (file: File, options?: ImageBitmapOptions) => {
        if (!options) throw new Error("stop");
        order.push(`start ${file.name}`);
        if (file.name === "a.jpg") await new Promise<void>((resolve) => (release = resolve));
        order.push(`end ${file.name}`);
        throw new Error("stop");
      }),
    );

    const first = reducePhoto(fileOf("a.jpg", "image/jpeg")).catch(() => undefined);
    const second = reducePhoto(fileOf("b.jpg", "image/jpeg")).catch(() => undefined);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(order).toEqual(["start a.jpg"]);
    release();
    await Promise.all([first, second]);
    expect(order).toEqual(["start a.jpg", "end a.jpg", "start b.jpg", "end b.jpg"]);
  });
});

describe("isPlayableVideo", () => {
  it("asks the browser whether it can play the type", () => {
    const spy = vi
      .spyOn(HTMLMediaElement.prototype, "canPlayType")
      .mockImplementation((type: string) => (type === "video/mp4" ? "maybe" : ""));
    expect(isPlayableVideo("video/mp4")).toBe(true);
    expect(isPlayableVideo("video/quicktime")).toBe(false);
    expect(isPlayableVideo(null)).toBe(false);
    spy.mockRestore();
  });
});
