import type { components } from "@/lib/api/schema";
import { fileExtension } from "@/lib/files";
import { HeicLoadError } from "@/lib/heic";
import { ACCEPT_HEIC, MEDIA_MESSAGES, mediaKind, reducePhoto, reducedPhotoProblem } from "@/lib/media";

export type RecordFileKind = components["schemas"]["TaskFileKindData"];

export const RECORD_FILE_MAX_BYTES = 20 * 1_024 * 1_024;

export const RECORD_FILE_KIND_LABELS: Record<RecordFileKind, string> = {
  photo: "Foto",
  pdf: "PDF",
  word: "Word",
  excel: "Excel",
};

export const RECORD_FILE_MESSAGES = {
  type: "Envie PDF, foto (JPG, PNG ou WEBP), Word (DOCX) ou Excel (XLSX).",
  tooLarge: "O arquivo passa de 20 MB.",
} as const;

export const RECORD_FILE_ACCEPT =
  `image/jpeg,image/png,image/webp,${ACCEPT_HEIC},application/pdf,.jpg,.jpeg,.png,.webp,.pdf,.docx,.xlsx`;

const KINDS: Readonly<Record<string, RecordFileKind>> = { ".pdf": "pdf", ".docx": "word", ".xlsx": "excel" };

export function recordFileKind(file: Pick<File, "type" | "name">): RecordFileKind | null {
  if (mediaKind(file) === "photo") return "photo";
  const extension = fileExtension(file.name);
  return Object.hasOwn(KINDS, extension) ? KINDS[extension] : null;
}

export type PreparedRecordFile = { file: File; problem: null } | { file: null; problem: string; canRetry: boolean };

function refused(problem: string, canRetry = false): PreparedRecordFile {
  return { file: null, problem, canRetry };
}

export async function prepareRecordFile(file: File, signal?: AbortSignal): Promise<PreparedRecordFile> {
  const kind = recordFileKind(file);
  if (!kind) return refused(RECORD_FILE_MESSAGES.type);
  if (file.size === 0) return refused(MEDIA_MESSAGES.empty);
  if (kind !== "photo") {
    return file.size > RECORD_FILE_MAX_BYTES ? refused(RECORD_FILE_MESSAGES.tooLarge) : { file, problem: null };
  }
  try {
    const reduced = await reducePhoto(file, signal);
    const problem = reducedPhotoProblem(reduced);
    if (problem) return refused(problem);
    const name = file.name.replace(/\.[^.]*$/, "");
    return { file: new File([reduced], `${name}.jpg`, { type: reduced.type }), problem: null };
  } catch (error) {
    if (error instanceof HeicLoadError) return refused(error.message, true);
    return refused(MEDIA_MESSAGES.unreadablePhoto);
  }
}
