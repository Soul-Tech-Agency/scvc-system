import { fileExtension } from "@/lib/files";
import { MEDIA_MESSAGES, reducePhoto, reducedPhotoProblem } from "@/lib/media";

import { readCaptureDate } from "./exif";

const HEIC_TYPES = new Set(["image/heic", "image/heif", "image/heic-sequence", "image/heif-sequence"]);
const HEIC_EXTENSIONS = new Set([".heic", ".heif"]);
const PHOTO_EXTENSIONS = new Set([".jpg", ".jpeg", ".png", ".heic", ".heif"]);
const INTERMEDIATE_QUALITY = 0.92;

export class DocumentPhotoError extends Error {
  constructor(message: string = MEDIA_MESSAGES.unreadablePhoto) {
    super(message);
    this.name = "DocumentPhotoError";
  }
}

export function isHeicFile(file: Pick<File, "type" | "name">): boolean {
  const type = file.type.toLowerCase();
  if (type !== "") return HEIC_TYPES.has(type);
  return HEIC_EXTENSIONS.has(fileExtension(file.name));
}

export function isPhotoFile(file: Pick<File, "type" | "name">): boolean {
  const type = file.type.toLowerCase();
  if (type === "image/jpeg" || type === "image/png" || HEIC_TYPES.has(type)) return true;
  return type === "" && PHOTO_EXTENSIONS.has(fileExtension(file.name));
}

export function jpegNameOf(name: string): string {
  const dot = name.lastIndexOf(".");
  const base = dot > 0 ? name.slice(0, dot) : name;
  return `${base === "" ? "foto" : base}.jpg`;
}

async function decodeHeic(file: Blob): Promise<Blob> {
  const { heicTo } = await import("heic-to/csp");
  try {
    return await heicTo({ blob: file, type: "image/jpeg", quality: INTERMEDIATE_QUALITY });
  } catch {
    throw new DocumentPhotoError();
  }
}

export type PreparedPhoto = { file: File; capturedAt: string | null };

/**
 * A photo goes to the API as a JPEG with no metadata at all: the capture date is read first and sent
 * as `captured_at`; the re-encoding through a canvas drops EXIF (location, serial, thumbnail).
 * HEIC is decoded on the device, because Chrome and Edge cannot and the server refuses raw HEIC.
 */
export async function preparePhoto(file: File): Promise<PreparedPhoto> {
  const capturedAt = await readCaptureDate(file);
  const source = isHeicFile(file) ? await decodeHeic(file) : file;
  const reduced = await reducePhoto(source);
  const problem = reducedPhotoProblem(reduced);
  if (problem) throw new DocumentPhotoError(problem);
  return { file: new File([reduced], jpegNameOf(file.name), { type: "image/jpeg" }), capturedAt };
}
