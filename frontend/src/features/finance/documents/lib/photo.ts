import { fileExtension } from "@/lib/files";
import { PHOTO_QUALITY, REDUCED_PHOTO_NAME, reducePhoto, reducedPhotoProblem, reducedSize } from "@/lib/media";

import { readCaptureDate } from "./exif";
import { decodeHeic } from "./heic";

export type PhotoKind = "jpeg" | "png" | "heic";

const HEIC_BRANDS = new Set(["mif1", "msf1", "heic", "heix", "hevc", "hevx", "heim", "heis", "hevm", "hevs"]);
const PHOTO_EXTENSIONS = new Set([".jpg", ".jpeg", ".png", ".heic", ".heif"]);
const HEAD_BYTES = 16;
const JPEG_HEAD = [0xff, 0xd8, 0xff];
const PNG_HEAD = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

export const PHOTO_MESSAGES = {
  notWhatItSeems: "O arquivo não é do tipo que parece. Envie um PDF, JPG, PNG, HEIC ou XML.",
  unreadable: "Não foi possível ler esta foto. Envie um PDF, JPG, PNG, HEIC ou XML.",
} as const;

export class DocumentPhotoError extends Error {
  constructor(message: string = PHOTO_MESSAGES.unreadable) {
    super(message);
    this.name = "DocumentPhotoError";
  }
}

function startsWith(bytes: Uint8Array, head: readonly number[]): boolean {
  return head.every((value, index) => bytes[index] === value);
}

export async function sniffPhoto(file: Blob): Promise<PhotoKind | null> {
  const bytes = new Uint8Array(await file.slice(0, HEAD_BYTES).arrayBuffer());
  if (startsWith(bytes, JPEG_HEAD)) return "jpeg";
  if (startsWith(bytes, PNG_HEAD)) return "png";
  const ftyp = String.fromCharCode(...bytes.slice(4, 8));
  const brand = String.fromCharCode(...bytes.slice(8, 12));
  return ftyp === "ftyp" && HEIC_BRANDS.has(brand) ? "heic" : null;
}

export function namedLikeAPhoto(file: Pick<File, "type" | "name">): boolean {
  return file.type.toLowerCase().startsWith("image/") || PHOTO_EXTENSIONS.has(fileExtension(file.name));
}

export function jpegNameOf(name: string): string {
  const dot = name.lastIndexOf(".");
  const base = dot > 0 ? name.slice(0, dot) : name;
  return `${base === "" ? REDUCED_PHOTO_NAME.replace(/\.jpg$/, "") : base}.jpg`;
}

async function drawReduced(bitmap: ImageBitmap): Promise<Blob> {
  const canvas = document.createElement("canvas");
  try {
    const { width, height } = reducedSize(bitmap.width, bitmap.height);
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d");
    if (!context) throw new DocumentPhotoError();
    context.fillStyle = "white";
    context.fillRect(0, 0, width, height);
    context.drawImage(bitmap, 0, 0, width, height);
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/jpeg", PHOTO_QUALITY));
    if (!blob) throw new DocumentPhotoError();
    return blob;
  } finally {
    bitmap.close();
    canvas.width = 0;
    canvas.height = 0;
  }
}

async function reduced(file: File, kind: PhotoKind): Promise<Blob> {
  try {
    if (kind === "heic") return await drawReduced(await decodeHeic(file));
    return await reducePhoto(file);
  } catch (error) {
    throw error instanceof DocumentPhotoError ? error : new DocumentPhotoError();
  }
}

export type PreparedPhoto = { file: File; capturedAt: string | null };

export async function preparePhoto(file: File, kind: PhotoKind): Promise<PreparedPhoto> {
  const capturedAt = await readCaptureDate(file);
  const blob = await reduced(file, kind);
  const problem = reducedPhotoProblem(blob);
  if (problem) throw new DocumentPhotoError(problem);
  return { file: new File([blob], jpegNameOf(file.name), { type: "image/jpeg" }), capturedAt };
}

export async function prepareUpload(file: File): Promise<PreparedPhoto> {
  const kind = await sniffPhoto(file);
  if (kind) return preparePhoto(file, kind);
  if (namedLikeAPhoto(file)) throw new DocumentPhotoError(PHOTO_MESSAGES.notWhatItSeems);
  return { file, capturedAt: null };
}
