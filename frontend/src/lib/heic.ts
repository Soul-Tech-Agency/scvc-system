import { loadHeicTo } from "./heic-loader";

export const HEIC_LOAD_TIMEOUT_MS = 60_000;
export const HEIC_DECODE_TIMEOUT_MS = 30_000;
export const HEIC_LOAD_MESSAGE =
  "A internet está fraca e a foto não foi preparada. Tente de novo. Se não der, recarregue a página.";

const HEIC_BRANDS = new Set(["mif1", "msf1", "heic", "heix", "hevc", "hevx", "heim", "heis", "hevm", "hevs"]);

export async function isHeic(file: Blob): Promise<boolean> {
  const head = String.fromCharCode(...new Uint8Array(await file.slice(4, 12).arrayBuffer()));
  return head.startsWith("ftyp") && HEIC_BRANDS.has(head.slice(4));
}

export class HeicDecodeError extends Error {
  constructor() {
    super("heic decode failed");
    this.name = "HeicDecodeError";
  }
}

export class HeicLoadError extends Error {
  constructor() {
    super(HEIC_LOAD_MESSAGE);
    this.name = "HeicLoadError";
  }
}

function within<T>(work: Promise<T>, ms: number, signal?: AbortSignal): Promise<T> {
  return new Promise((resolve, reject) => {
    const stop = () => {
      clearTimeout(timer);
      reject(new HeicDecodeError());
    };
    const timer = setTimeout(stop, ms);
    if (signal?.aborted) stop();
    signal?.addEventListener("abort", stop, { once: true });
    void work.then(resolve, reject).finally(() => {
      clearTimeout(timer);
      signal?.removeEventListener("abort", stop);
    });
  });
}

type DecodeOptions = { signal?: AbortSignal; loadTimeoutMs?: number; timeoutMs?: number };

async function converter({ signal, loadTimeoutMs = HEIC_LOAD_TIMEOUT_MS }: DecodeOptions) {
  try {
    return await within(loadHeicTo(), loadTimeoutMs, signal);
  } catch {
    if (signal?.aborted) throw new HeicDecodeError();
    throw new HeicLoadError();
  }
}

export async function decodeHeic(file: Blob, options: DecodeOptions = {}): Promise<ImageBitmap> {
  const heicTo = await converter(options);
  const decoding = heicTo({ blob: file, type: "bitmap" });
  try {
    return await within(decoding, options.timeoutMs ?? HEIC_DECODE_TIMEOUT_MS, options.signal);
  } catch {
    void decoding.then(
      (late) => late.close(),
      () => undefined,
    );
    throw new HeicDecodeError();
  }
}
