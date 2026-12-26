import { fileExtension } from "@/lib/files";
import { MEDIA_MESSAGES, mediaKind, reducePhoto, reducedPhotoProblem } from "@/lib/media";

import type { TaskFile } from "../api/files";

export type TaskFileKind = TaskFile["kind"];

export const TASK_FILES_LIMIT = 20;
export const TASK_FILE_MAX_BYTES = 20 * 1_024 * 1_024;

export const TASK_FILE_KIND_LABELS: Record<TaskFileKind, string> = {
  photo: "Foto",
  pdf: "PDF",
  word: "Word",
  excel: "Excel",
};

export const TASK_FILE_MESSAGES = {
  type: "Envie PDF, foto (JPG, PNG ou WEBP), Word (DOCX) ou Excel (XLSX).",
  tooLarge: "O arquivo passa de 20 MB.",
} as const;

export const TASK_FILE_ACCEPT =
  "image/jpeg,image/png,image/webp,application/pdf,.jpg,.jpeg,.png,.webp,.pdf,.docx,.xlsx";

const KINDS: Readonly<Record<string, TaskFileKind>> = { ".pdf": "pdf", ".docx": "word", ".xlsx": "excel" };

export function taskFileKind(file: Pick<File, "type" | "name">): TaskFileKind | null {
  if (mediaKind(file) === "photo") return "photo";
  const extension = fileExtension(file.name);
  return Object.hasOwn(KINDS, extension) ? KINDS[extension] : null;
}

export type PreparedTaskFile = { file: File; problem: null } | { file: null; problem: string };

function refused(problem: string): PreparedTaskFile {
  return { file: null, problem };
}

export async function prepareTaskFile(file: File): Promise<PreparedTaskFile> {
  const kind = taskFileKind(file);
  if (!kind) return refused(TASK_FILE_MESSAGES.type);
  if (file.size === 0) return refused(MEDIA_MESSAGES.empty);
  if (kind !== "photo") {
    return file.size > TASK_FILE_MAX_BYTES ? refused(TASK_FILE_MESSAGES.tooLarge) : { file, problem: null };
  }
  try {
    const reduced = await reducePhoto(file);
    const problem = reducedPhotoProblem(reduced);
    if (problem) return refused(problem);
    const name = file.name.replace(/\.[^.]*$/, "");
    return { file: new File([reduced], `${name}.jpg`, { type: reduced.type }), problem: null };
  } catch {
    return refused(MEDIA_MESSAGES.unreadablePhoto);
  }
}
