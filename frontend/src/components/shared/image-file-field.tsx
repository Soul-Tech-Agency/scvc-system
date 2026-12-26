"use client";

import type { ChangeEvent, ReactNode, Ref } from "react";

import { fileProblem, type FileInputMessages } from "@/components/shared/file-input";
import { buttonVariants } from "@/components/ui/button";
import { readImageSize, type ImageSize } from "@/lib/image-size";
import { cn } from "@/lib/utils";

const ACCEPT = "image/png,image/jpeg,.png,.jpg,.jpeg";
const MAX_SIDE = 4096;

export type ImageFileMessages = FileInputMessages & { tooManyPixels: string; unreadable: string };
export type ChosenImage = { file: File; url: string; size: ImageSize };

export function ImageFileField({
  id,
  label,
  maxBytes,
  messages,
  invalid = false,
  describedBy,
  disabled = false,
  className,
  ref,
  onStart,
  onChoose,
  onProblem,
}: {
  id: string;
  label: string;
  maxBytes: number;
  messages: ImageFileMessages;
  invalid?: boolean;
  describedBy?: string;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLInputElement>;
  onStart: () => void;
  onChoose: (image: ChosenImage) => void;
  onProblem: (message: string) => void;
}) {
  const choose = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    onStart();
    const problem = fileProblem(file, { accept: ACCEPT, maxBytes, messages });
    if (problem) {
      onProblem(problem);
      return;
    }
    const url = URL.createObjectURL(file);
    const size = await readImageSize(url).catch(() => null);
    if (!size || Math.max(size.width, size.height) > MAX_SIDE) {
      URL.revokeObjectURL(url);
      onProblem(size ? messages.tooManyPixels : messages.unreadable);
      return;
    }
    onChoose({ file, url, size });
  };

  return (
    <>
      <input
        ref={ref}
        id={id}
        type="file"
        accept={ACCEPT}
        disabled={disabled}
        aria-invalid={invalid ? true : undefined}
        aria-describedby={describedBy}
        onChange={(event) => void choose(event)}
        className="peer sr-only"
      />
      <label
        htmlFor={id}
        className={cn(
          buttonVariants({ variant: "outline" }),
          "cursor-pointer peer-focus-visible:ring-2 peer-focus-visible:ring-ring peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-background",
          className,
          invalid && "border-destructive",
          disabled && "pointer-events-none opacity-50",
        )}
      >
        {label}
      </label>
    </>
  );
}

export function PaperBox({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <div className={cn("flex shrink-0 items-center justify-center overflow-hidden rounded-md border bg-paper p-2 text-paper-foreground", className)}>
      {children}
    </div>
  );
}
