import { fileExtension } from "@/lib/files";
import { HeicLoadError, decodeHeic, isHeic } from "@/lib/heic";

export type MediaKind = "photo" | "video";

const MEGABYTE = 1_024 * 1_024;

export const PHOTO_MAX_BYTES = 10 * MEGABYTE;
export const VIDEO_MAX_BYTES = 60 * MEGABYTE;
export const PHOTO_MAX_SIDE = 2_048;
export const PHOTO_QUALITY = 0.85;
export const REDUCED_PHOTO_NAME = "foto.jpg";

export const MEDIA_MESSAGES = {
  type: "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM).",
  empty: "O arquivo está vazio.",
  photoTooLarge: "A foto passa de 10 MB.",
  videoTooLarge: "O vídeo passa de 60 MB. Grave um vídeo mais curto.",
  unreadablePhoto: "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.",
  unreadableVideo: "Não foi possível ler este vídeo. Escolha de novo ou grave outro.",
};

const PHOTO_TYPES = new Set(["image/jpeg", "image/png", "image/webp", "image/heic", "image/heif"]);
const VIDEO_TYPES = new Set(["video/mp4", "video/quicktime", "video/webm"]);

const HEIC_EXTENSIONS = new Set([".heic", ".heif"]);
const PHOTO_EXTENSIONS = new Set([".jpg", ".jpeg", ".png", ".webp"]);
const VIDEO_EXTENSIONS = new Set([".mp4", ".mov", ".webm"]);

const ANY_SUBTYPE = "*";

export const ACCEPT_PHOTOS = `image/${ANY_SUBTYPE}`;
export const ACCEPT_VIDEOS = `video/${ANY_SUBTYPE}`;
export const ACCEPT_GALLERY = `${ACCEPT_PHOTOS},${ACCEPT_VIDEOS}`;
export const ACCEPT_HEIC = "image/heic,image/heif,.heic,.heif";
export const ACCEPT_MEDIA_FILES =
  `image/jpeg,image/png,image/webp,${ACCEPT_HEIC},video/mp4,video/quicktime,video/webm`;

export function mediaKind(file: Pick<File, "type" | "name">): MediaKind | null {
  const extension = fileExtension(file.name);
  if (HEIC_EXTENSIONS.has(extension)) return "photo";
  const type = file.type.toLowerCase();
  if (type !== "") {
    if (PHOTO_TYPES.has(type)) return "photo";
    if (VIDEO_TYPES.has(type)) return "video";
    return null;
  }
  if (PHOTO_EXTENSIONS.has(extension)) return "photo";
  if (VIDEO_EXTENSIONS.has(extension)) return "video";
  return null;
}

export function mediaProblem(file: Pick<File, "type" | "name" | "size">): string | null {
  const kind = mediaKind(file);
  if (kind === null) return MEDIA_MESSAGES.type;
  if (file.size === 0) return MEDIA_MESSAGES.empty;
  if (kind === "video" && file.size > VIDEO_MAX_BYTES) return MEDIA_MESSAGES.videoTooLarge;
  return null;
}

export function reducedPhotoProblem(file: Pick<File, "size">): string | null {
  if (file.size === 0) return MEDIA_MESSAGES.empty;
  return file.size > PHOTO_MAX_BYTES ? MEDIA_MESSAGES.photoTooLarge : null;
}

const UPLOAD_NAMES: Readonly<Record<string, string>> = {
  "image/jpeg": "foto.jpg",
  "image/png": "foto.png",
  "image/webp": "foto.webp",
  "image/heic": "foto.heic",
  "image/heif": "foto.heif",
  "video/mp4": "video.mp4",
  "video/quicktime": "video.mov",
  "video/webm": "video.webm",
};

export const NEUTRAL_UPLOAD_NAME = "arquivo";

export function neutralFileName(type: string): string {
  const key = type.toLowerCase();
  return Object.hasOwn(UPLOAD_NAMES, key) ? UPLOAD_NAMES[key] : NEUTRAL_UPLOAD_NAME;
}

export class PhotoReadError extends Error {
  constructor() {
    super(MEDIA_MESSAGES.unreadablePhoto);
    this.name = "PhotoReadError";
  }
}

export function reducedSize(width: number, height: number): { width: number; height: number } {
  const longSide = Math.max(width, height);
  if (longSide <= PHOTO_MAX_SIDE) return { width, height };
  const scale = PHOTO_MAX_SIDE / longSide;
  return {
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
  };
}

function canvasBlob(canvas: HTMLCanvasElement): Promise<Blob | null> {
  return new Promise((resolve) => canvas.toBlob(resolve, "image/jpeg", PHOTO_QUALITY));
}

async function decodeOnlyHeic(file: Blob, signal?: AbortSignal): Promise<ImageBitmap> {
  try {
    if (await isHeic(file)) return await decodeHeic(file, { signal });
  } catch (error) {
    if (error instanceof HeicLoadError) throw error;
  }
  throw new PhotoReadError();
}

async function decode(file: Blob, signal?: AbortSignal): Promise<ImageBitmap> {
  try {
    return await createImageBitmap(file, { imageOrientation: "from-image" });
  } catch {
    try {
      return await createImageBitmap(file);
    } catch {
      return decodeOnlyHeic(file, signal);
    }
  }
}

async function reduce(file: Blob, signal?: AbortSignal): Promise<File> {
  if (signal?.aborted) throw new PhotoReadError();
  const bitmap = await decode(file, signal);
  let canvas: HTMLCanvasElement | null = null;
  try {
    if (signal?.aborted) throw new PhotoReadError();
    const { width, height } = reducedSize(bitmap.width, bitmap.height);
    canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d");
    if (!context) throw new PhotoReadError();
    context.fillStyle = "white";
    context.fillRect(0, 0, width, height);
    context.drawImage(bitmap, 0, 0, width, height);
    const blob = await canvasBlob(canvas);
    if (!blob) throw new PhotoReadError();
    return new File([blob], REDUCED_PHOTO_NAME, { type: "image/jpeg" });
  } finally {
    bitmap.close();
    if (canvas) {
      canvas.width = 0;
      canvas.height = 0;
    }
  }
}

let queue: Promise<unknown> = Promise.resolve();

export function reducePhoto(file: Blob, signal?: AbortSignal): Promise<File> {
  const run = queue.then(
    () => reduce(file, signal),
    () => reduce(file, signal),
  );
  queue = run.catch(() => undefined);
  return run;
}

export function isPlayableVideo(type: string | null | undefined): boolean {
  if (!type || typeof document === "undefined") return false;
  const video = document.createElement("video");
  if (typeof video.canPlayType !== "function") return false;
  return video.canPlayType(type) !== "";
}
