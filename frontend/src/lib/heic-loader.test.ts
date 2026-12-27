import { expect, it, vi } from "vitest";

import { HEIC_CONVERTER_FILE, heicConverterUrl, loadHeicTo } from "./heic-loader";

vi.mock("/vendor/heic-to/1.6.7/heic-to.js", () => {
  throw new Error("offline");
});

it("keeps the converter's address while it downloads, and changes it only when the download fails", async () => {
  const loading = loadHeicTo();
  expect(heicConverterUrl()).toBe(HEIC_CONVERTER_FILE);

  await expect(loading).rejects.toThrow();
  expect(heicConverterUrl()).toBe(`${HEIC_CONVERTER_FILE}?tentativa=1`);
});
