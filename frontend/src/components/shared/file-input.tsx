"use client";

import { Camera, FileUp, ImagePlus, Info, Video, X, type LucideIcon } from "lucide-react";
import { useId, useState, type ChangeEvent, type Ref } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button, buttonVariants } from "@/components/ui/button";
import { formatFileSize, fileExtension } from "@/lib/files";
import { isInvalidNumber, type FileFieldValue } from "@/lib/form-schemas";
import {
  ACCEPT_GALLERY,
  ACCEPT_HEIC,
  ACCEPT_MEDIA_FILES,
  ACCEPT_PHOTOS,
  ACCEPT_VIDEOS,
  mediaKind,
  type MediaKind,
} from "@/lib/media";
import { useForwardedInput } from "@/lib/use-mask-caret";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

export const FILE_INPUT_TEXTS = {
  choose: "Escolher arquivo",
  replace: "Trocar arquivo",
  none: "Nenhum arquivo escolhido",
  remove: "Remover o arquivo",
} as const;

export type FileInputMessages = {
  type: string;
  tooLarge: string;
  empty: string;
};

export const MEDIA_INPUT_TEXTS = {
  legend: "Adicionar fotos e vídeos",
  takePhoto: "Tirar foto",
  recordVideo: "Gravar vídeo",
  gallery: "Escolher da galeria",
  chooseFiles: "Escolher arquivos",
} as const;

export const COARSE_POINTER_QUERY = "(pointer: coarse)";

export type SingleFileInputProps = {
  multiple?: false;
  id?: string;
  name?: string;
  value: FileFieldValue;
  onChange: (value: FileFieldValue) => void;
  onBlur?: () => void;
  accept: string;
  maxBytes: number;
  messages: FileInputMessages;
  disabled?: boolean;
  autoFocus?: boolean;
  ref?: Ref<HTMLInputElement>;
  "aria-invalid"?: true | undefined;
  "aria-describedby"?: string | undefined;
  "aria-required"?: true | undefined;
  className?: string;
};

function acceptedExtensions(accept: string): string[] {
  return accept
    .split(",")
    .map((item) => item.trim().toLowerCase())
    .filter((item) => item.startsWith("."));
}

export function fileProblem(
  file: File,
  { accept, maxBytes, messages }: Pick<SingleFileInputProps, "accept" | "maxBytes" | "messages">,
): string | null {
  const extensions = acceptedExtensions(accept);
  if (extensions.length > 0 && !extensions.includes(fileExtension(file.name))) return messages.type;
  if (file.size > maxBytes) return messages.tooLarge;
  if (file.size === 0) return messages.empty;
  return null;
}

export function chosenFileAnnouncement(file: File): string {
  return `Arquivo escolhido: ${file.name}, ${formatFileSize(file.size)}`;
}

function SingleFileInput({
  id,
  name,
  value,
  onChange,
  onBlur,
  accept,
  maxBytes,
  messages,
  disabled,
  autoFocus,
  ref,
  className,
  ...aria
}: SingleFileInputProps) {
  const input = useForwardedInput(ref);
  const fallbackId = useId();
  const inputId = id ?? fallbackId;
  const [announcement, setAnnouncement] = useState("");
  const file = value instanceof File ? value : null;

  const choose = (event: ChangeEvent<HTMLInputElement>) => {
    const chosen = event.target.files?.[0] ?? null;
    event.target.value = "";
    if (!chosen) return;
    const problem = fileProblem(chosen, { accept, maxBytes, messages });
    if (problem) {
      setAnnouncement("");
      onChange({ invalid: problem });
      return;
    }
    setAnnouncement(chosenFileAnnouncement(chosen));
    onChange(chosen);
  };

  const remove = () => {
    setAnnouncement("");
    onChange(null);
    input.current?.focus();
  };

  return (
    <div className={cn("flex flex-wrap items-center gap-x-3 gap-y-2", className)}>
      <input
        {...aria}
        ref={input}
        id={inputId}
        name={name}
        type="file"
        accept={accept}
        disabled={disabled}
        autoFocus={autoFocus}
        onChange={choose}
        onBlur={onBlur}
        className="peer sr-only"
      />
      <label
        htmlFor={inputId}
        className={cn(
          buttonVariants({ variant: "outline" }),
          "cursor-pointer peer-focus-visible:ring-2 peer-focus-visible:ring-ring peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-background max-md:w-full",
          isInvalidNumber(value) && "border-destructive",
          disabled && "pointer-events-none opacity-50",
        )}
      >
        {file ? FILE_INPUT_TEXTS.replace : FILE_INPUT_TEXTS.choose}
      </label>
      {file ? (
        <span className="flex min-w-0 items-center gap-2 text-sm">
          <span title={file.name} className="min-w-0 truncate">
            {file.name}
          </span>
          <span className="shrink-0 text-muted-foreground tabular-nums">
            ({formatFileSize(file.size)})
          </span>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            aria-label={FILE_INPUT_TEXTS.remove}
            disabled={disabled}
            onClick={remove}
            className="shrink-0 max-md:size-11"
          >
            <X aria-hidden="true" />
          </Button>
        </span>
      ) : (
        <span className="text-sm text-muted-foreground">{FILE_INPUT_TEXTS.none}</span>
      )}
      <p role="status" className="sr-only">
        {announcement}
      </p>
    </div>
  );
}

export type MediaLimitMessages = {
  photoLimit: string;
  videoLimit: string;
  photoOverflow: string;
  videoOverflow: string;
};

export type MultipleFileInputProps = {
  multiple: true;
  kinds?: readonly MediaKind[];
  maxPhotos: number;
  maxVideos: number;
  existing: { photos: number; videos: number };
  onFiles: (files: File[]) => void;
  messages: MediaLimitMessages;
  disabled?: boolean;
  className?: string;
};

export const DOCUMENTS_INPUT_TEXTS = {
  legend: "Adicionar vias assinadas",
  takePhoto: "Fotografar o contrato",
  choose: "Escolher PDF ou foto",
  chooseFiles: "Escolher arquivos",
} as const;

export const ACCEPT_DOCUMENTS =
  "application/pdf,image/jpeg,image/png,image/webp,.pdf,.jpg,.jpeg,.png,.webp";

export type DocumentsFileInputProps = {
  multiple: true;
  variant: "documents";
  maxFiles: number;
  existing: number;
  onFiles: (files: File[]) => void;
  messages: { limit: string; overflow: string };
  texts?: Partial<Record<keyof typeof DOCUMENTS_INPUT_TEXTS, string>>;
  accept?: string;
  disabled?: boolean;
  className?: string;
};

export type FileInputProps =
  | SingleFileInputProps
  | MultipleFileInputProps
  | DocumentsFileInputProps;

export type MediaChoice = {
  kept: File[];
  photoOverflow: boolean;
  videoOverflow: boolean;
};

export function chooseMedia(
  files: readonly File[],
  { photos, videos }: { photos: number; videos: number },
): MediaChoice {
  const kept: File[] = [];
  let photoSlots = Math.max(0, photos);
  let videoSlots = Math.max(0, videos);
  let photoOverflow = false;
  let videoOverflow = false;
  for (const file of files) {
    const kind = mediaKind(file);
    if (kind === "photo") {
      if (photoSlots === 0) {
        photoOverflow = true;
        continue;
      }
      photoSlots -= 1;
    } else if (kind === "video") {
      if (videoSlots === 0) {
        videoOverflow = true;
        continue;
      }
      videoSlots -= 1;
    }
    kept.push(file);
  }
  return { kept, photoOverflow, videoOverflow };
}

export function addedAnnouncement(count: number): string {
  return count === 1 ? "1 arquivo adicionado." : `${count} arquivos adicionados.`;
}

function MediaButton({
  id,
  label,
  icon: Icon,
  accept,
  capture,
  multiple,
  disabled,
  variant,
  className,
  onChoose,
}: {
  id: string;
  label: string;
  icon: LucideIcon;
  accept: string;
  capture?: "environment";
  multiple?: boolean;
  disabled: boolean;
  variant: "outline" | "ghost";
  className?: string;
  onChoose: (files: File[]) => void;
}) {
  return (
    <span className={cn("flex", className)}>
      <input
        id={id}
        type="file"
        accept={accept}
        capture={capture}
        multiple={multiple}
        disabled={disabled}
        onChange={(event) => {
          const chosen = Array.from(event.target.files ?? []);
          event.target.value = "";
          if (chosen.length > 0) onChoose(chosen);
        }}
        className="peer sr-only"
      />
      <label
        htmlFor={id}
        className={cn(
          buttonVariants({ variant }),
          "h-11 w-full cursor-pointer peer-focus-visible:ring-2 peer-focus-visible:ring-ring peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-background",
          disabled && "pointer-events-none opacity-50",
        )}
      >
        <Icon aria-hidden="true" />
        {label}
      </label>
    </span>
  );
}

function MultipleFileInput({
  kinds = ["photo", "video"],
  maxPhotos,
  maxVideos,
  existing,
  onFiles,
  messages,
  disabled = false,
  className,
}: MultipleFileInputProps) {
  const id = useId();
  const isPhone = useMediaQuery(COARSE_POINTER_QUERY);
  const [announcement, setAnnouncement] = useState("");
  const [overflow, setOverflow] = useState<string[]>([]);
  const takesPhotos = kinds.includes("photo");
  const takesVideos = kinds.includes("video");
  const photoSlots = takesPhotos ? Math.max(0, maxPhotos - existing.photos) : 0;
  const videoSlots = takesVideos ? Math.max(0, maxVideos - existing.videos) : 0;
  const photosFull = takesPhotos && photoSlots === 0;
  const videosFull = takesVideos && videoSlots === 0;

  const choose = (files: File[]) => {
    const result = chooseMedia(files, { photos: photoSlots, videos: videoSlots });
    setOverflow([
      ...(result.photoOverflow ? [messages.photoOverflow] : []),
      ...(result.videoOverflow ? [messages.videoOverflow] : []),
    ]);
    setAnnouncement(result.kept.length > 0 ? addedAnnouncement(result.kept.length) : "");
    if (result.kept.length > 0) onFiles(result.kept);
  };

  const accepted = [
    ...(photoSlots > 0 ? ["image/jpeg", "image/png", "image/webp", ACCEPT_HEIC] : []),
    ...(videoSlots > 0 ? ["video/mp4", "video/quicktime", "video/webm"] : []),
  ];
  const galleryAccept = [
    ...(photoSlots > 0 ? [ACCEPT_PHOTOS] : []),
    ...(videoSlots > 0 ? [ACCEPT_VIDEOS] : []),
  ].join(",");
  const nothingFits = photoSlots === 0 && videoSlots === 0;

  return (
    <fieldset className={cn("flex flex-col gap-2", className)}>
      <legend className="sr-only">{MEDIA_INPUT_TEXTS.legend}</legend>
      {isPhone ? (
        <div className="flex flex-col gap-2">
          <div className="flex gap-2">
            {takesPhotos ? (
              <MediaButton
                id={`${id}-photo`}
                label={MEDIA_INPUT_TEXTS.takePhoto}
                icon={Camera}
                accept={ACCEPT_PHOTOS}
                capture="environment"
                disabled={disabled || photosFull}
                variant="outline"
                className="flex-1"
                onChoose={choose}
              />
            ) : null}
            {takesVideos ? (
              <MediaButton
                id={`${id}-video`}
                label={MEDIA_INPUT_TEXTS.recordVideo}
                icon={Video}
                accept={ACCEPT_VIDEOS}
                capture="environment"
                disabled={disabled || videosFull}
                variant="outline"
                className="flex-1"
                onChoose={choose}
              />
            ) : null}
          </div>
          <MediaButton
            id={`${id}-gallery`}
            label={MEDIA_INPUT_TEXTS.gallery}
            icon={ImagePlus}
            accept={galleryAccept || ACCEPT_GALLERY}
            multiple
            disabled={disabled || nothingFits}
            variant="ghost"
            onChoose={choose}
          />
        </div>
      ) : (
        <MediaButton
          id={`${id}-files`}
          label={MEDIA_INPUT_TEXTS.chooseFiles}
          icon={ImagePlus}
          accept={accepted.join(",") || ACCEPT_MEDIA_FILES}
          multiple
          disabled={disabled || nothingFits}
          variant="outline"
          className="md:w-fit"
          onChoose={choose}
        />
      )}
      {photosFull ? <p className="text-sm text-muted-foreground">{messages.photoLimit}</p> : null}
      {videosFull ? <p className="text-sm text-muted-foreground">{messages.videoLimit}</p> : null}
      {overflow.length > 0 ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription>
            {overflow.map((text) => (
              <span key={text} className="block">
                {text}
              </span>
            ))}
          </AlertDescription>
        </Alert>
      ) : null}
      <p role="status" className="sr-only">
        {announcement}
      </p>
    </fieldset>
  );
}

function documentsTexts(overrides: DocumentsFileInputProps["texts"]) {
  return {
    legend: overrides?.legend ?? DOCUMENTS_INPUT_TEXTS.legend,
    takePhoto: overrides?.takePhoto ?? DOCUMENTS_INPUT_TEXTS.takePhoto,
    choose: overrides?.choose ?? DOCUMENTS_INPUT_TEXTS.choose,
    chooseFiles: overrides?.chooseFiles ?? DOCUMENTS_INPUT_TEXTS.chooseFiles,
  };
}

function DocumentsFileInput({
  maxFiles,
  existing,
  onFiles,
  messages,
  texts: textOverrides,
  accept = ACCEPT_DOCUMENTS,
  disabled = false,
  className,
}: DocumentsFileInputProps) {
  const texts = documentsTexts(textOverrides);
  const id = useId();
  const isPhone = useMediaQuery(COARSE_POINTER_QUERY);
  const [announcement, setAnnouncement] = useState("");
  const [overflow, setOverflow] = useState(false);
  const slots = Math.max(0, maxFiles - existing);
  const full = slots === 0;

  const choose = (files: File[]) => {
    const kept = files.slice(0, slots);
    setOverflow(files.length > kept.length);
    setAnnouncement(kept.length > 0 ? addedAnnouncement(kept.length) : "");
    if (kept.length > 0) onFiles(kept);
  };

  return (
    <fieldset className={cn("flex flex-col gap-2", className)}>
      <legend className="sr-only">{texts.legend}</legend>
      {isPhone ? (
        <div className="flex flex-col gap-2">
          <MediaButton
            id={`${id}-photo`}
            label={texts.takePhoto}
            icon={Camera}
            accept={ACCEPT_PHOTOS}
            capture="environment"
            disabled={disabled || full}
            variant="outline"
            onChoose={choose}
          />
          <MediaButton
            id={`${id}-files`}
            label={texts.choose}
            icon={FileUp}
            accept={accept}
            multiple
            disabled={disabled || full}
            variant="outline"
            onChoose={choose}
          />
        </div>
      ) : (
        <MediaButton
          id={`${id}-files`}
          label={texts.chooseFiles}
          icon={FileUp}
          accept={accept}
          multiple
          disabled={disabled || full}
          variant="outline"
          className="md:w-fit"
          onChoose={choose}
        />
      )}
      {full ? <p className="text-sm text-muted-foreground">{messages.limit}</p> : null}
      {overflow ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription>{messages.overflow}</AlertDescription>
        </Alert>
      ) : null}
      <p role="status" className="sr-only">
        {announcement}
      </p>
    </fieldset>
  );
}

export function FileInput(props: FileInputProps) {
  if (props.multiple) {
    if ("variant" in props) return <DocumentsFileInput {...props} />;
    return <MultipleFileInput {...props} />;
  }
  return <SingleFileInput {...props} />;
}
