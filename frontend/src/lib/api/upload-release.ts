import type { UploadPurpose } from "./upload-paths";

export const RELEASED_PURPOSES: ReadonlySet<UploadPurpose> = new Set<UploadPurpose>();

export function isReleased(purpose: UploadPurpose): boolean {
  return RELEASED_PURPOSES.has(purpose);
}
