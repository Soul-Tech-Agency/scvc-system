import { describe, expect, it, vi } from "vitest";

import { PDF_OPTIONS, findKeyInPdf, type PdfLoader } from "./pdf-key-reader";

type GetDocument = Awaited<ReturnType<PdfLoader>>["getDocument"];

function fakeLoader(getDocument: GetDocument): PdfLoader {
  return async () => ({ GlobalWorkerOptions: { workerSrc: "" }, getDocument });
}

describe("PDF key reader options", () => {
  it("turns off WebAssembly, XFA, system fonts and font faces", () => {
    expect(PDF_OPTIONS).toMatchObject({
      useWasm: false,
      enableXfa: false,
      useSystemFonts: false,
      disableFontFace: true,
    });
  });

  it("fetches nothing from the network: no wasm, cMap or standard font URL", () => {
    expect(PDF_OPTIONS).not.toHaveProperty("wasmUrl");
    expect(PDF_OPTIONS).not.toHaveProperty("cMapUrl");
    expect(PDF_OPTIONS).not.toHaveProperty("standardFontDataUrl");
  });

  it("passes the options to getDocument with the file's bytes", async () => {
    const getDocument = vi.fn<GetDocument>(() => ({
      promise: Promise.resolve({
        numPages: 1,
        getPage: async () => ({ getTextContent: async () => ({ items: [] }) }),
        destroy: async () => undefined,
      }),
      destroy: async () => undefined,
    }));

    const key = await findKeyInPdf(new Blob([new Uint8Array([37, 80, 68, 70])]), {
      loader: fakeLoader(getDocument),
    });

    expect(key).toBeNull();
    expect(getDocument).toHaveBeenCalledWith(
      expect.objectContaining({ ...PDF_OPTIONS, data: expect.any(Uint8Array) }),
    );
  });
});
