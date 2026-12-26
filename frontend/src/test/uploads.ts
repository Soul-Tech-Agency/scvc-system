import { PART_RETRY_DELAYS_MS } from "@/lib/api/chunked-upload";

export function shortenPartRetries(): void {
  (PART_RETRY_DELAYS_MS as number[]).splice(0, PART_RETRY_DELAYS_MS.length, 5, 5, 5);
}

export function fileOf(size: number, name: string, type = "application/pdf", seed = 1): File {
  const bytes = new Uint8Array(size);
  for (let index = 0; index < size; index += 1) bytes[index] = (index * 31 + seed) & 0xff;
  return new File([bytes], name, { type });
}

export function gate(): { wait: Promise<void>; open: () => void } {
  let open = () => undefined as void;
  const wait = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { wait, open: () => open() };
}
