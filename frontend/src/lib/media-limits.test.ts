import { afterEach, describe, expect, it, vi } from "vitest";

import {
  ACCEPT_GALLERY,
  ACCEPT_MEDIA_FILES,
  ACCEPT_PHOTOS,
  ACCEPT_VIDEOS,
  MEDIA_MESSAGES,
  PHOTO_MAX_BYTES,
  PHOTO_MAX_SIDE,
  PhotoReadError,
  VIDEO_MAX_BYTES,
  isPlayableVideo,
  mediaKind,
  mediaProblem,
  reducePhoto,
  reducedPhotoProblem,
  reducedSize,
} from "./media";

function fileOf(name: string, type: string, size: number): File {
  const file = new File(["x"], name, { type });
  Object.defineProperty(file, "size", { value: size });
  return file;
}

const MEGABYTE = 1_024 * 1_024;

describe("the limits of a photo and a video on the device (6.17)", () => {
  it("keeps the limits of the API: 10 MB a photo, 60 MB a video, 2,048 px", () => {
    expect(PHOTO_MAX_BYTES).toBe(10 * MEGABYTE);
    expect(VIDEO_MAX_BYTES).toBe(60 * MEGABYTE);
    expect(PHOTO_MAX_SIDE).toBe(2_048);
  });

  it("accepts a video of exactly 60 MB and refuses one byte more", () => {
    expect(mediaProblem(fileOf("a.mp4", "video/mp4", VIDEO_MAX_BYTES))).toBeNull();
    expect(mediaProblem(fileOf("a.mp4", "video/mp4", VIDEO_MAX_BYTES + 1))).toBe(
      "O vídeo passa de 60 MB. Grave um vídeo mais curto.",
    );
  });

  it("accepts a reduced photo of exactly 10 MB and refuses one byte more, and never refuses a photo before its reduction", () => {
    expect(reducedPhotoProblem(fileOf("foto.jpg", "image/jpeg", PHOTO_MAX_BYTES))).toBeNull();
    expect(reducedPhotoProblem(fileOf("foto.jpg", "image/jpeg", PHOTO_MAX_BYTES + 1))).toBe("A foto passa de 10 MB.");
    expect(mediaProblem(fileOf("a.jpg", "image/jpeg", PHOTO_MAX_BYTES + 1))).toBeNull();
  });

  it("refuses an empty file of either kind before looking at its size", () => {
    expect(mediaProblem(fileOf("a.jpg", "image/jpeg", 0))).toBe("O arquivo está vazio.");
    expect(mediaProblem(fileOf("a.mp4", "video/mp4", 0))).toBe("O arquivo está vazio.");
  });

  it("refuses another type with the type message, even an empty or huge one", () => {
    expect(mediaProblem(fileOf("a.pdf", "application/pdf", 0))).toBe(MEDIA_MESSAGES.type);
    expect(mediaProblem(fileOf("a.gif", "image/gif", 10 * MEGABYTE * 20))).toBe(MEDIA_MESSAGES.type);
    expect(mediaProblem(fileOf("a.bmp", "", 10))).toBe(MEDIA_MESSAGES.type);
  });

  it("trusts the browser's type over the extension, and the extension only when the type is empty", () => {
    expect(mediaKind(fileOf("a.jpg", "application/pdf", 1))).toBeNull();
    expect(mediaKind(fileOf("a.pdf", "image/png", 1))).toBe("photo");
    expect(mediaKind(fileOf("FOTO.JPG", "", 1))).toBe("photo");
    expect(mediaKind(fileOf("VIDEO.MOV", "", 1))).toBe("video");
    expect(mediaKind(fileOf("noextension", "", 1))).toBeNull();
    expect(mediaKind(fileOf("IMAGE/JPEG.txt", "IMAGE/JPEG", 1))).toBe("photo");
  });

  it("accepts the six types of the API and HEIC in the picker, and nothing else", () => {
    expect(ACCEPT_MEDIA_FILES.split(",").sort()).toEqual(
      ["image/jpeg", "image/png", "image/webp", "image/heic", "image/heif", ".heic", ".heif", "video/mp4", "video/quicktime", "video/webm"].sort(),
    );
    expect(ACCEPT_PHOTOS).toBe("image/*");
    expect(ACCEPT_VIDEOS).toBe("video/*");
    expect(ACCEPT_GALLERY).toBe("image/*,video/*");
  });
});

describe("the size of a reduced photo (6.17)", () => {
  it("never passes 2,048 px on the long side, in either orientation", () => {
    for (const [width, height] of [
      [4_032, 3_024],
      [3_024, 4_032],
      [8_000, 6_000],
      [2_049, 2_049],
      [12_000, 12_000],
      [5_000, 1_000],
    ] as const) {
      const reduced = reducedSize(width, height);
      expect(Math.max(reduced.width, reduced.height)).toBe(2_048);
      expect(Math.abs(reduced.width / reduced.height - width / height)).toBeLessThan(0.01);
    }
  });

  it("leaves a photo of 2,048 px or less alone, never enlarging it", () => {
    expect(reducedSize(2_048, 1_536)).toEqual({ width: 2_048, height: 1_536 });
    expect(reducedSize(640, 480)).toEqual({ width: 640, height: 480 });
    expect(reducedSize(1, 1)).toEqual({ width: 1, height: 1 });
  });

  it("keeps at least one pixel on the short side of a very thin photo", () => {
    expect(reducedSize(20_000, 1)).toEqual({ width: 2_048, height: 1 });
    expect(reducedSize(1, 20_000)).toEqual({ width: 1, height: 2_048 });
  });
});

describe("reducePhoto failures", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  function stubCanvas(canvas: unknown) {
    const create = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation((tag: string) =>
      tag === "canvas" ? (canvas as HTMLCanvasElement) : create(tag),
    );
  }

  it("says the photo cannot be read when the canvas gives no 2d context, and still frees the bitmap", async () => {
    const close = vi.fn();
    vi.stubGlobal("createImageBitmap", vi.fn(async () => ({ width: 100, height: 100, close })));
    stubCanvas({ width: 0, height: 0, getContext: () => null });

    await expect(reducePhoto(new Blob(["x"], { type: "image/jpeg" }))).rejects.toBeInstanceOf(PhotoReadError);
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("says the photo cannot be read when the canvas cannot encode it, and still frees the bitmap", async () => {
    const close = vi.fn();
    vi.stubGlobal("createImageBitmap", vi.fn(async () => ({ width: 100, height: 100, close })));
    stubCanvas({
      width: 0,
      height: 0,
      getContext: () => ({ fillStyle: "", fillRect: vi.fn(), drawImage: vi.fn() }),
      toBlob: (callback: (blob: Blob | null) => void) => callback(null),
    });

    await expect(reducePhoto(new Blob(["x"], { type: "image/jpeg" }))).rejects.toThrow(
      MEDIA_MESSAGES.unreadablePhoto,
    );
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("keeps a small photo at its own size and encodes it as a JPEG named foto.jpg", async () => {
    const close = vi.fn();
    vi.stubGlobal("createImageBitmap", vi.fn(async () => ({ width: 800, height: 600, close })));
    const drawImage = vi.fn();
    const canvas = {
      width: 0,
      height: 0,
      getContext: () => ({ fillStyle: "", fillRect: vi.fn(), drawImage }),
      toBlob: (callback: (blob: Blob | null) => void, type: string, quality: number) => {
        expect([canvas.width, canvas.height]).toEqual([800, 600]);
        expect(type).toBe("image/jpeg");
        expect(quality).toBeGreaterThan(0.7);
        expect(quality).toBeLessThanOrEqual(0.92);
        callback(new Blob(["jpeg"], { type }));
      },
    };
    stubCanvas(canvas);

    const reduced = await reducePhoto(new Blob(["x"], { type: "image/png" }));

    expect(drawImage).toHaveBeenCalledWith(expect.anything(), 0, 0, 800, 600);
    expect([canvas.width, canvas.height]).toEqual([0, 0]);
    expect(reduced).toBeInstanceOf(File);
    expect(reduced.name).toBe("foto.jpg");
    expect(reduced.type).toBe("image/jpeg");
  });

  it("never carries the camera's file name into the reduced photo", async () => {
    vi.stubGlobal("createImageBitmap", vi.fn(async () => ({ width: 10, height: 10, close: vi.fn() })));
    stubCanvas({
      width: 0,
      height: 0,
      getContext: () => ({ fillStyle: "", fillRect: vi.fn(), drawImage: vi.fn() }),
      toBlob: (callback: (blob: Blob | null) => void, type: string) => callback(new Blob(["j"], { type })),
    });

    const reduced = await reducePhoto(fileOf("IMG_20261017_153012.jpg", "image/jpeg", 10));

    expect(reduced.name).not.toContain("IMG_");
  });
});

describe("isPlayableVideo", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("is false for an empty type and for a type the browser cannot play", () => {
    vi.spyOn(HTMLMediaElement.prototype, "canPlayType").mockReturnValue("");
    expect(isPlayableVideo("")).toBe(false);
    expect(isPlayableVideo(undefined)).toBe(false);
    expect(isPlayableVideo("video/quicktime")).toBe(false);
  });

  it("is true for probably and maybe", () => {
    const spy = vi.spyOn(HTMLMediaElement.prototype, "canPlayType");
    spy.mockReturnValue("probably");
    expect(isPlayableVideo("video/mp4")).toBe(true);
    spy.mockReturnValue("maybe");
    expect(isPlayableVideo("video/webm")).toBe(true);
  });
});
