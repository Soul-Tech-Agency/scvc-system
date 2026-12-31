import { timesSessionWasLeft } from "@/lib/active-company";

import type { ChosenMedia } from "./chosen-media";

const kept = new Map<string, { session: number; files: ChosenMedia[] }>();

export function keepFilesToSend(observationId: string, files: ChosenMedia[]): void {
  kept.set(observationId, { session: timesSessionWasLeft(), files });
}

export function filesToSend(observationId: string): ChosenMedia[] {
  const found = kept.get(observationId);
  return found?.session === timesSessionWasLeft() ? found.files : [];
}

export function forgetFilesToSend(observationId: string): void {
  kept.delete(observationId);
}
