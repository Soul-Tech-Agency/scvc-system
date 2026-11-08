import { findImportKey } from "./access-key";

export const PDF_READ_TIMEOUT_MS = 10_000;
export const PDF_PAGES_READ = 2;

export const PDF_OPTIONS = {
  isEvalSupported: false,
  enableXfa: false,
  useSystemFonts: false,
  disableFontFace: true,
  stopAtErrors: false,
} as const;

type TextItem = { str: string; hasEOL?: boolean };

type PdfTextPage = { getTextContent: () => Promise<{ items: unknown[] }> };

type PdfDocument = {
  numPages: number;
  getPage: (number: number) => Promise<PdfTextPage>;
  destroy: () => Promise<void>;
};

type PdfLoadingTask = { promise: Promise<PdfDocument>; destroy: () => Promise<void> };

type PdfModule = {
  GlobalWorkerOptions: { workerSrc: string };
  getDocument: (source: Record<string, unknown>) => PdfLoadingTask;
};

export type PdfLoader = () => Promise<PdfModule>;

async function loadPdfjs(): Promise<PdfModule> {
  const pdfjs = (await import("pdfjs-dist")) as unknown as PdfModule;
  pdfjs.GlobalWorkerOptions.workerSrc = new URL(
    "pdfjs-dist/build/pdf.worker.min.mjs",
    import.meta.url,
  ).toString();
  return pdfjs;
}

function isTextItem(item: unknown): item is TextItem {
  return typeof item === "object" && item !== null && typeof (item as TextItem).str === "string";
}

export function pageText(items: readonly unknown[]): string {
  let text = "";
  for (const item of items) {
    if (!isTextItem(item)) continue;
    text += item.str;
    text += item.hasEOL ? "\n" : " ";
  }
  return text;
}

async function readKey(data: Uint8Array, loader: PdfLoader): Promise<string | null> {
  const pdfjs = await loader();
  const task = pdfjs.getDocument({ data, ...PDF_OPTIONS });
  try {
    const document = await task.promise;
    const pages = Math.min(document.numPages, PDF_PAGES_READ);
    for (let number = 1; number <= pages; number += 1) {
      const page = await document.getPage(number);
      const content = await page.getTextContent();
      const text = pageText(content.items);
      const key = findImportKey(text) ?? findImportKey(text.replace(/\n/g, " "));
      if (key) return key;
    }
    return null;
  } finally {
    void task.destroy().catch(() => undefined);
  }
}

export async function findKeyInPdf(
  blob: Blob,
  { signal, loader = loadPdfjs, timeoutMs = PDF_READ_TIMEOUT_MS }: {
    signal?: AbortSignal;
    loader?: PdfLoader;
    timeoutMs?: number;
  } = {},
): Promise<string | null> {
  try {
    const data = new Uint8Array(await blob.arrayBuffer());
    let timer: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<null>((resolve) => {
      timer = setTimeout(() => resolve(null), timeoutMs);
      signal?.addEventListener("abort", () => resolve(null), { once: true });
    });
    try {
      return await Promise.race([readKey(data, loader), timeout]);
    } finally {
      clearTimeout(timer);
    }
  } catch {
    return null;
  }
}
