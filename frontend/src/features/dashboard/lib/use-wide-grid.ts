import { useMediaQuery } from "@/lib/use-media-query";

export function useWideGrid(): boolean {
  return useMediaQuery("(min-width: 64rem)", true);
}
