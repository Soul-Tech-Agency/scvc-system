import { afterPointerRelease } from "@/lib/after-pointer-release";

export function rowBlur(onBlur: () => void, isLive: () => boolean): () => void {
  return () =>
    afterPointerRelease(() => {
      if (isLive()) onBlur();
    });
}
