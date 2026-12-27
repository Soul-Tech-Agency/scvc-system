import { beforeEach, describe, expect, it, vi } from "vitest";

import { HEIC_LOAD_MESSAGE, HeicDecodeError, HeicLoadError, decodeHeic } from "./heic";
import { PhotoReadError, mediaKind, reducePhoto } from "./media";
import { prepareRecordFile, recordFileKind } from "./record-file";

const { heicTo, loadHeicTo } = vi.hoisted(() => ({ heicTo: vi.fn(), loadHeicTo: vi.fn() }));
vi.mock("./heic-loader", () => ({ loadHeicTo }));

const UNREADABLE = "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.";
const drawImage = vi.fn();
const close = vi.fn();
const bitmap = { width: 3_024, height: 4_032, close };

function photo(name: string, { brand = "heic", type = "image/heic" } = {}): File {
  return new File([`\0\0\0\x18ftyp${brand}\0\0\0\0`], name, { type });
}

beforeEach(() => {
  heicTo.mockReset().mockResolvedValue(bitmap);
  loadHeicTo.mockReset().mockResolvedValue(heicTo);
  drawImage.mockReset();
  close.mockReset();
  vi.stubGlobal("createImageBitmap", vi.fn(async () => Promise.reject(new Error("the browser cannot read it"))));
  const canvas = {
    width: 0,
    height: 0,
    getContext: () => ({ fillStyle: "", fillRect: vi.fn(), drawImage }),
    toBlob: (callback: (blob: Blob | null) => void, type: string) => callback(new Blob(["jpeg"], { type })),
  };
  const create = document.createElement.bind(document);
  vi.spyOn(document, "createElement").mockImplementation((tag: string) =>
    tag === "canvas" ? (canvas as unknown as HTMLCanvasElement) : create(tag),
  );
});

describe("HEIC photos the browser cannot read (#119)", () => {
  it("become a reduced JPEG, upright as decoded, with the extension changed", async () => {
    const file = photo("IMG_0001.HEIC");

    const { file: prepared, problem } = await prepareRecordFile(file);

    expect(problem).toBeNull();
    expect(prepared?.name).toBe("IMG_0001.jpg");
    expect(prepared?.type).toBe("image/jpeg");
    expect(heicTo).toHaveBeenCalledWith({ blob: file, type: "bitmap" });
    expect(drawImage).toHaveBeenCalledWith(bitmap, 0, 0, 1_536, 2_048);
    expect(close).toHaveBeenCalledOnce();
  });

  it("are measured after the conversion, never before", async () => {
    const file = photo("IMG_0001.HEIC");
    Object.defineProperty(file, "size", { value: 25 * 1_024 * 1_024 });

    expect((await prepareRecordFile(file)).problem).toBeNull();
  });

  it("are converted one at a time, and a damaged one doesn't stop the others", async () => {
    let running = 0;
    let most = 0;
    heicTo.mockImplementation(async ({ blob }: { blob: File }) => {
      running += 1;
      most = Math.max(most, running);
      await new Promise((resolve) => setTimeout(resolve, 0));
      running -= 1;
      if (blob.name === "b.heic") throw new Error("damaged");
      return bitmap;
    });

    const all = await Promise.all(["a.heic", "b.heic", "c.heic"].map((name) => prepareRecordFile(photo(name))));

    expect(all.map(({ file, problem }) => file?.name ?? problem)).toEqual(["a.jpg", UNREADABLE, "c.jpg"]);
    expect(most).toBe(1);
  });

  it("are told by their bytes when the name says JPG", async () => {
    await reducePhoto(photo("IMG_0001.jpg", { type: "image/jpeg" }));
    expect(heicTo).toHaveBeenCalledOnce();
  });

  it("are photos whatever type the browser reports", () => {
    expect(mediaKind({ name: "IMG_0001.HEIC", type: "application/octet-stream" })).toBe("photo");
    expect(mediaKind({ name: "IMG_0001.heif", type: "" })).toBe("photo");
  });
});

describe("the HEIC converter", () => {
  it("isn't loaded when the browser reads the photo", async () => {
    vi.stubGlobal("createImageBitmap", vi.fn(async () => bitmap));
    await reducePhoto(photo("IMG_0001.HEIC"));
    expect(loadHeicTo).not.toHaveBeenCalled();
  });

  it("isn't loaded for a damaged JPG nor for an AVIF, and AVIF and M4A stay refused", async () => {
    await expect(reducePhoto(new File(["x"], "a.jpg", { type: "image/jpeg" }))).rejects.toBeInstanceOf(PhotoReadError);
    await expect(reducePhoto(photo("a.heic", { brand: "avif" }))).rejects.toBeInstanceOf(PhotoReadError);
    expect(loadHeicTo).not.toHaveBeenCalled();
    expect(recordFileKind({ name: "a.avif", type: "image/avif" })).toBeNull();
    expect(recordFileKind({ name: "a.m4a", type: "audio/mp4" })).toBeNull();
  });

  it("gives up with an error when it never answers", async () => {
    heicTo.mockReturnValue(new Promise(() => undefined));
    await expect(decodeHeic(new Blob(["x"]), { timeoutMs: 20 })).rejects.toBeInstanceOf(HeicDecodeError);
  });

  it("is asked for again after a download that fails or takes too long, and the photo isn't called unreadable", async () => {
    loadHeicTo.mockRejectedValueOnce(new Error("offline"));
    expect(await prepareRecordFile(photo("a.heic"))).toEqual({ file: null, problem: HEIC_LOAD_MESSAGE, canRetry: true });

    loadHeicTo.mockReturnValueOnce(new Promise(() => undefined));
    await expect(decodeHeic(photo("a.heic"), { loadTimeoutMs: 20 })).rejects.toBeInstanceOf(HeicLoadError);

    expect((await prepareRecordFile(photo("a.heic"))).file?.name).toBe("a.jpg");
  });

  it("has a limit for the download apart from the one for the conversion", async () => {
    loadHeicTo.mockImplementationOnce(async () => {
      await new Promise((resolve) => setTimeout(resolve, 60));
      return heicTo;
    });
    expect(await decodeHeic(photo("a.heic"), { loadTimeoutMs: 5_000, timeoutMs: 20 })).toBe(bitmap);
  });

  it("drops a canceled conversion: the next photo doesn't wait for it, and its late result is freed", async () => {
    const late = { ...bitmap, close: vi.fn() };
    let finish: (value: typeof late) => void = () => undefined;
    heicTo.mockReturnValueOnce(new Promise<typeof late>((resolve) => (finish = resolve)));
    const canceling = new AbortController();
    const canceled = prepareRecordFile(photo("a.heic"), canceling.signal);
    const next = prepareRecordFile(photo("b.heic"));
    await vi.waitFor(() => expect(heicTo).toHaveBeenCalledOnce());

    canceling.abort();

    expect((await next).file?.name).toBe("b.jpg");
    expect((await canceled).file).toBeNull();
    finish(late);
    await vi.waitFor(() => expect(late.close).toHaveBeenCalledOnce());
    expect(drawImage).toHaveBeenCalledOnce();
  });
});
