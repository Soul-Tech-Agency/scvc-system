"use client";

import { X } from "lucide-react";
import { useId, useState, type ChangeEvent, type Ref } from "react";

import { Button, buttonVariants } from "@/components/ui/button";
import { formatFileSize, fileExtension } from "@/lib/files";
import { isInvalidNumber, type FileFieldValue } from "@/lib/form-schemas";
import { useForwardedInput } from "@/lib/use-mask-caret";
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

export type FileInputProps = {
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
  { accept, maxBytes, messages }: Pick<FileInputProps, "accept" | "maxBytes" | "messages">,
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

export function FileInput({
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
}: FileInputProps) {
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
          "cursor-pointer peer-focus-visible:ring-2 peer-focus-visible:ring-ring peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-background max-md:h-11 max-md:w-full",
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
