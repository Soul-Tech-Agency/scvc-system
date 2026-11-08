export const HEIC_DECODE_TIMEOUT_MS = 30_000;

export class HeicDecodeError extends Error {
  constructor() {
    super("heic decode failed");
    this.name = "HeicDecodeError";
  }
}

function timeoutAfter(ms: number): { promise: Promise<never>; cancel: () => void } {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const promise = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new HeicDecodeError()), ms);
  });
  // The limit can fire before anyone races it (a slow loader import); the races still see the rejection.
  promise.catch(() => undefined);
  return { promise, cancel: () => clearTimeout(timer) };
}

export async function decodeHeic(file: Blob, timeoutMs: number = HEIC_DECODE_TIMEOUT_MS): Promise<ImageBitmap> {
  const limit = timeoutAfter(timeoutMs);
  try {
    const { loadHeicTo } = await import("./heic-loader");
    const heicTo = await Promise.race([loadHeicTo(), limit.promise]);
    return await Promise.race([heicTo({ blob: file, type: "bitmap" }), limit.promise]);
  } catch {
    throw new HeicDecodeError();
  } finally {
    limit.cancel();
  }
}
