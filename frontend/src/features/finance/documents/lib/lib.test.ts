import { describe, expect, it, vi } from "vitest";

import { accessKeyCheckDigit, accessKeyProblem, groupAccessKey, isValidAccessKey, normalizeAccessKey } from "./access-key";
import { deriveFromLine, dueDateFromFactor, isValidBankLine, isValidUtilityLine, lineProblem, maskLine } from "./digitable-line";
import { captureDateFromBytes, isPlausibleCaptureDate } from "./exif";
import { changedFields, derivedNames, emptyValues, toApiFields, validateFields } from "./field-specs";
import { matchesName, normalizeForSearch } from "./normalize";
import { documentInfoOf, missingReceiptCount } from "./info";
import { documentFilterParams } from "./filters";
import { createKeyRing } from "./idempotency";
import { DocumentPhotoError, jpegNameOf, namedLikeAPhoto, prepareUpload, sniffPhoto } from "./photo";
import { classifyAttachError } from "./attach-errors";
import { ApiError } from "@/lib/api/api-error";

vi.mock("@/lib/heic-loader", () => ({ loadHeicTo: () => Promise.reject(new Error("offline")) }));

const ALPHANUMERIC_KEY = "35261012ABC345000155001000004821112345678008";
const NUMERIC_BODY = "3526101234567800015555001000004821112345678";

describe("access key (Amendment 6)", () => {
  it("accepts a key with letters in the CNPJ root and checks it over ASCII - 48", () => {
    expect(isValidAccessKey(ALPHANUMERIC_KEY)).toBe(true);
    expect(accessKeyProblem(ALPHANUMERIC_KEY)).toBeNull();
  });

  it("upper-cases and strips spaces and dots", () => {
    const typed = "3526 1012.abc3 4500 0155 0010 0000 4821 1123 4567 8008";
    expect(normalizeAccessKey(typed)).toBe(ALPHANUMERIC_KEY);
    expect(groupAccessKey(ALPHANUMERIC_KEY)).toBe("3526 1012 ABC3 4500 0155 0010 0000 4821 1123 4567 8008");
  });

  it("refuses a wrong check digit and a letter outside positions 7 to 18", () => {
    expect(accessKeyProblem(`${ALPHANUMERIC_KEY.slice(0, 43)}9`)).toBe("Chave de acesso inválida. Confira os caracteres.");
    expect(isValidAccessKey(`A${ALPHANUMERIC_KEY.slice(1)}`)).toBe(false);
    expect(accessKeyProblem("3526")).toBe("A chave de acesso tem 44 caracteres.");
  });

  it("gives the same digit as before for an all-digit key", () => {
    const digit = accessKeyCheckDigit(NUMERIC_BODY);
    expect(isValidAccessKey(`${NUMERIC_BODY}${digit}`)).toBe(true);
  });
});

describe("digitable line", () => {
  const BANK = "00190000090114971860168524522114675860000102656";
  const UTILITY_MOD10 = "836400000011330001380014000000000018123456789015";
  const UTILITY_MOD11 = "818400000010250001380019000000000019123456789010";

  it("validates a bank line and rejects a changed digit", () => {
    expect(isValidBankLine(BANK)).toBe(true);
    expect(lineProblem(BANK)).toBeNull();
    expect(isValidBankLine(`${BANK.slice(0, 9)}0${BANK.slice(10)}`)).toBe(false);
    expect(lineProblem("1234")).toBe("A linha digitável tem 47 ou 48 números.");
  });

  it("validates utility slips by mod-10 and mod-11", () => {
    expect(isValidUtilityLine(UTILITY_MOD10)).toBe(true);
    expect(isValidUtilityLine(UTILITY_MOD11)).toBe(true);
    expect(isValidUtilityLine(`${UTILITY_MOD10.slice(0, 11)}0${UTILITY_MOD10.slice(12)}`)).toBe(false);
  });

  it("derives the amount and the due date from the factor, with the 2025 reset", () => {
    expect(deriveFromLine(BANK, new Date("2018-07-01")).amount).toBe(102_656);
    expect(deriveFromLine(UTILITY_MOD10).amount).toBe(13_300);
    expect(deriveFromLine(UTILITY_MOD10).due_on).toBeNull();
    expect(dueDateFromFactor(1_000, new Date("2025-03-01"))).toBe("2025-02-22");
    expect(dueDateFromFactor(0, new Date("2025-03-01"))).toBeNull();
  });

  it("masks by the bank's groups", () => {
    expect(maskLine(BANK)).toBe("00190.00009 01149.718601 68524.522114 6 75860000102656");
  });
});

function jpegWithExif(taken: string, offset?: string): ArrayBuffer {
  const encoder = new TextEncoder();
  const text = encoder.encode(`${taken}\0`);
  const offsetText = offset ? encoder.encode(`${offset}\0`) : null;
  const tiff: number[] = [];
  const u16 = (value: number) => tiff.push((value >> 8) & 0xff, value & 0xff);
  const u32 = (value: number) => tiff.push((value >> 24) & 0xff, (value >> 16) & 0xff, (value >> 8) & 0xff, value & 0xff);
  tiff.push(0x4d, 0x4d);
  u16(42);
  u32(8);
  u16(1);
  u16(0x8769);
  u16(4);
  u32(1);
  u32(26);
  u32(0);
  const entries = offsetText ? 2 : 1;
  u16(entries);
  const dataStart = 26 + 2 + entries * 12 + 4;
  u16(0x9003);
  u16(2);
  u32(text.length);
  u32(dataStart);
  if (offsetText) {
    u16(0x9011);
    u16(2);
    u32(offsetText.length);
    u32(dataStart + text.length);
  }
  u32(0);
  tiff.push(...text);
  if (offsetText) tiff.push(...offsetText);
  const payload = [0x45, 0x78, 0x69, 0x66, 0, 0, ...tiff];
  const length = payload.length + 2;
  return new Uint8Array([0xff, 0xd8, 0xff, 0xe1, length >> 8, length & 0xff, ...payload, 0xff, 0xd9]).buffer;
}

describe("capture date from EXIF", () => {
  it("reads DateTimeOriginal and the offset when present", () => {
    expect(captureDateFromBytes(jpegWithExif("2026:10:14 09:30:05", "-03:00"))).toBe("2026-10-14T09:30:05-03:00");
    expect(captureDateFromBytes(jpegWithExif("2026:10:14 09:30:05", "+01:00"))).toBe("2026-10-14T09:30:05+01:00");
  });

  it("falls back to Brasília time without an offset", () => {
    expect(captureDateFromBytes(jpegWithExif("2026:10:14 09:30:05"))).toBe("2026-10-14T09:30:05-03:00");
  });

  it("returns null for a file with no EXIF, a truncated block or an implausible date", () => {
    expect(captureDateFromBytes(new Uint8Array([0xff, 0xd8, 0xff, 0xd9]).buffer)).toBeNull();
    expect(captureDateFromBytes(jpegWithExif("2026:10:14 09:30:05").slice(0, 40))).toBeNull();
    expect(captureDateFromBytes(jpegWithExif("1999:01:01 00:00:00"))).toBeNull();
    expect(isPlausibleCaptureDate("2999-01-01T00:00:00-03:00")).toBe(false);
  });

  it("finds the block in a HEIC-like container by its Exif marker", () => {
    const jpeg = new Uint8Array(jpegWithExif("2026:10:14 09:30:05"));
    const marker = jpeg.indexOf(0x45);
    const heic = new Uint8Array([0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70, ...jpeg.slice(marker)]);
    expect(captureDateFromBytes(heic.buffer)).toBe("2026-10-14T09:30:05-03:00");
  });
});

describe("photo detection by magic bytes", () => {
  const blob = (bytes: number[]) => new Blob([new Uint8Array(bytes)]);
  const ftyp = (brand: string) => [0, 0, 0, 24, 0x66, 0x74, 0x79, 0x70, ...[...brand].map((c) => c.charCodeAt(0)), 0, 0, 0, 0];

  it("swaps the extension to .jpg", () => {
    expect(jpegNameOf("IMG_1234.HEIC")).toBe("IMG_1234.jpg");
  });

  it("decides by the bytes, whatever the name or the reported type", async () => {
    expect(await sniffPhoto(blob([0xff, 0xd8, 0xff, 0xe0, 0, 0]))).toBe("jpeg");
    expect(await sniffPhoto(blob([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0]))).toBe("png");
    expect(await sniffPhoto(blob(ftyp("heic")))).toBe("heic");
    expect(await sniffPhoto(blob(ftyp("mif1")))).toBe("heic");
    expect(await sniffPhoto(blob(ftyp("mp42")))).toBeNull();
    expect(await sniffPhoto(new Blob(["%PDF-1.4"]))).toBeNull();
    expect(await sniffPhoto(new Blob([]))).toBeNull();
  });

  it("refuses a file named like a photo whose bytes are something else, and passes PDFs and XML through", async () => {
    const fake = new File(["%PDF-1.4"], "foto.jpg", { type: "image/pjpeg" });
    await expect(prepareUpload(fake)).rejects.toThrow("O arquivo não é do tipo que parece.");
    expect(namedLikeAPhoto({ name: "x", type: "image/pjpeg" })).toBe(true);
    expect(namedLikeAPhoto({ name: "x.JPG", type: "application/octet-stream" })).toBe(true);
    const pdf = new File(["%PDF-1.4"], "a.pdf", { type: "application/pdf" });
    expect((await prepareUpload(pdf)).file).toBe(pdf);
  });
});

describe("unreadable photo", () => {
  it("names the formats the documents dialog takes, never WEBP", () => {
    const error = new DocumentPhotoError();
    expect(error.message).toBe("Não foi possível ler esta foto. Envie um PDF, JPG, PNG, HEIC ou XML.");
    expect(error.message).not.toContain("WEBP");
  });

  it("isn't what a HEIC is called when the converter could not be downloaded", async () => {
    const photo = new File(["\0\0\0\x18ftypheic\0\0\0\0"], "IMG_1.HEIC", { type: "image/heic" });
    const refused = prepareUpload(photo);
    await expect(refused).rejects.toBeInstanceOf(DocumentPhotoError);
    await expect(refused).rejects.toThrow(
      "A internet está fraca e a foto não foi preparada. Tente de novo. Se não der, recarregue a página.",
    );
  });
});

describe("idempotency keys", () => {
  it("keeps the key while the request is the same and renews it when anything changes", () => {
    const ring = createKeyRing();
    const first = ring.keyFor("a");
    expect(ring.keyFor("a")).toBe(first);
    const second = ring.keyFor("b");
    expect(second).not.toBe(first);
    ring.reset();
    expect(ring.keyFor("b")).not.toBe(second);
  });
});

describe("hostile EXIF", () => {
  const wrap = (tiff: number[]) => {
    const payload = [0x45, 0x78, 0x69, 0x66, 0, 0, ...tiff];
    const length = payload.length + 2;
    return new Uint8Array([0xff, 0xd8, 0xff, 0xe1, length >> 8, length & 0xff, ...payload, 0xff, 0xd9]).buffer;
  };

  it("survives an entry count far beyond the data", () => {
    expect(captureDateFromBytes(wrap([0x4d, 0x4d, 0, 42, 0, 0, 0, 8, 0xff, 0xff]))).toBeNull();
  });

  it("survives an IFD that points at itself", () => {
    const tiff = [0x4d, 0x4d, 0, 42, 0, 0, 0, 8, 0, 1, 0x87, 0x69, 0, 4, 0, 0, 0, 1, 0, 0, 0, 8, 0, 0, 0, 0];
    expect(captureDateFromBytes(wrap(tiff))).toBeNull();
  });

  it("survives JPEG segments of length 0 and 1", () => {
    expect(captureDateFromBytes(new Uint8Array([0xff, 0xd8, 0xff, 0xe1, 0, 0, 0xff, 0xd9]).buffer)).toBeNull();
    expect(captureDateFromBytes(new Uint8Array([0xff, 0xd8, 0xff, 0xe1, 0, 1, 0xff, 0xd9]).buffer)).toBeNull();
  });
});

describe("fields", () => {
  it("validates and converts the nota fiscal fields", () => {
    const values = { ...emptyValues("nota_fiscal"), access_key: ALPHANUMERIC_KEY, number: "4821", total: 2_196_000, issued_on: "2026-10-14", issuer_document: "12ABC345000195" };
    expect(validateFields("nota_fiscal", values)).toEqual({});
    expect(toApiFields("nota_fiscal", values)).toEqual({
      access_key: ALPHANUMERIC_KEY,
      number: "4821",
      total: 2_196_000,
      issued_on: "2026-10-14",
      issuer_document: "12ABC345000195",
    });
    expect(validateFields("nota_fiscal", { ...values, issued_on: "31/02" }).issued_on).toBe("Data inválida. Use dd/mm/aaaa.");
    expect(validateFields("comprovante", { ...emptyValues("comprovante"), amount: 0 }).amount).toBe("Informe um valor maior que zero.");
  });

  it("does not send the due date and the amount a boleto line gives", () => {
    const line = "00190000090114971860168524522114675860000102656";
    const values = { ...emptyValues("boleto"), digitable_line: line, beneficiary_name: "CPFL" };
    expect(derivedNames("boleto", values).has("amount")).toBe(true);
    expect(toApiFields("boleto", values, derivedNames("boleto", values))).toEqual({ digitable_line: line, beneficiary_name: "CPFL" });
  });

  it("sends only the changed fields of an edit, a cleared one as null", () => {
    const before = { ...emptyValues("comprovante"), bank: "Sicredi", amount: 100 };
    const after = { ...before, bank: "", amount: 200 };
    expect(changedFields("comprovante", before, after)).toEqual({ bank: null, amount: 200 });
  });
});

describe("search and indicators", () => {
  it("ignores case, accents, separators and the extension", () => {
    expect(normalizeForSearch("Recibo_João-123.PDF")).toBe("recibo joao 123 pdf");
    expect(matchesName("recibo joao", ["Recibo_João-123.pdf"])).toBe(true);
    expect(matchesName("xyz", ["Recibo_João-123.pdf", null])).toBe(false);
  });

  it("reads the document fields of a title defensively", () => {
    expect(documentInfoOf({}).indicators.missing_receipt).toBe(false);
    const info = documentInfoOf({ indicators: { missing_receipt: true, missing_invoice: false, receipt_mismatch: true }, documents_restricted: true, documents_count: null });
    expect(info.documents_restricted).toBe(true);
    expect(info.indicators.receipt_mismatch).toBe(true);
    expect(missingReceiptCount([{ receipt_missing: true }, { receipt_missing: false }])).toBe(1);
    expect(missingReceiptCount([{}])).toBeNull();
  });

  it("maps the URL filters to the API parameters", () => {
    expect(documentFilterParams({ comprovante: "sem", nota: "com", divergencia: "com" })).toEqual({ receipt: "without", invoice: "with", mismatch: true });
    expect(documentFilterParams({ comprovante: null, nota: null, divergencia: null })).toEqual({});
  });
});

describe("attach errors", () => {
  const error = (status: number, code: string, details: Record<string, unknown> = {}, field: string | null = null) =>
    new ApiError({ status, code, message: "msg", field, details });

  it("keeps the duplicates of a 409 and routes the other codes", () => {
    const hits = [{ document_id: "d1", file_name: "x", reason: "same_file", targets: [] }];
    expect(classifyAttachError(error(409, "possible_duplicate", { duplicates: hits }))).toEqual({ kind: "duplicate", message: "msg", hits });
    expect(classifyAttachError(error(422, "signature_not_verified")).kind).toBe("unverified");
    expect(classifyAttachError(error(409, "conflicting_content")).kind).toBe("conflicting_content");
    expect(classifyAttachError(error(409, "verified_xml_available")).kind).toBe("verified_xml_available");
    expect(classifyAttachError(error(409, "conflict")).kind).toBe("conflict");
    expect(classifyAttachError(error(409, "restricted_note"))).toEqual({
      kind: "restricted_note",
      message: "Nota já registrada em conta restrita.",
    });
    expect(classifyAttachError(error(403, "forbidden")).kind).toBe("forbidden");
    expect(classifyAttachError(error(422, "invalid", {}, "access_key"))).toEqual({ kind: "field", field: "access_key", message: "msg" });
    expect(classifyAttachError(error(422, "attachment_limit")).kind).toBe("field");
  });
});
