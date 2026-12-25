import { afterEach, describe, expect, it, vi } from "vitest";

import { DOWNLOAD_LIFETIME_MS, fileExtension, fileNameFromDisposition, formatFileSize, saveBlob } from "./files";

describe("formatFileSize", () => {
  it.each([
    [0, "0 KB"],
    [300, "1 KB"],
    [4_096, "4 KB"],
    [317_440, "310 KB"],
    [1_047_039, "1.022 KB"],
    [1_047_551, "1.023 KB"],
    [1_048_064, "1,0 MB"],
    [1_048_575, "1,0 MB"],
    [1_048_576, "1,0 MB"],
    [1_258_291, "1,2 MB"],
    [50_646_630, "48,3 MB"],
  ])("writes %i bytes as %s, in base 1.024", (bytes, text) => {
    expect(formatFileSize(bytes)).toBe(text);
  });
});

describe("fileExtension", () => {
  it("is the lowercase ending after the last dot", () => {
    expect(fileExtension("certificado.PFX")).toBe(".pfx");
    expect(fileExtension("nota.final.xml")).toBe(".xml");
    expect(fileExtension("sem-final")).toBe("");
    expect(fileExtension(".oculto")).toBe("");
  });
});

describe("fileNameFromDisposition", () => {
  it("reads the plain and the quoted names", () => {
    expect(fileNameFromDisposition('attachment; filename="nota-123.xml"')).toBe("nota-123.xml");
    expect(fileNameFromDisposition("attachment; filename=nota-123.pdf")).toBe("nota-123.pdf");
  });

  it("prefers the encoded name", () => {
    expect(
      fileNameFromDisposition(
        "attachment; filename=\"fazenda.zip\"; filename*=UTF-8''Fazenda%20S%C3%A3o%20Jo%C3%A3o.zip",
      ),
    ).toBe("Fazenda São João.zip");
  });

  it("gives nothing without a header or a name", () => {
    expect(fileNameFromDisposition(null)).toBeNull();
    expect(fileNameFromDisposition("attachment")).toBeNull();
  });
});

describe("saveBlob", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("keeps the file until the download can finish, then lets it go", () => {
    vi.useFakeTimers();
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => undefined);
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:file");
    const revoke = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);

    saveBlob(new Blob(["x"]), "nota.pdf");
    vi.advanceTimersByTime(DOWNLOAD_LIFETIME_MS - 1);
    expect(revoke).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(revoke).toHaveBeenCalledExactlyOnceWith("blob:file");
  });
});
