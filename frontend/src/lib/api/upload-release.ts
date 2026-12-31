import type { UploadPurpose } from "./upload-paths";

export const RELEASED_PURPOSES: ReadonlySet<UploadPurpose> = new Set<UploadPurpose>([
  "tasks_task_file",
  "procurement_quote_file",
  "tasks_observation_attachment",
]);

export function isReleased(purpose: UploadPurpose): boolean {
  return RELEASED_PURPOSES.has(purpose);
}
