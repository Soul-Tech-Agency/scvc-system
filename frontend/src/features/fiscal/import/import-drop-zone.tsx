"use client";

import { Upload } from "lucide-react";
import { useId, useState, type DragEvent } from "react";

import { Button } from "@/components/ui/button";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { IMPORT_TEXTS } from "./import-texts";

export function filesFromDrop(event: DragEvent): { files: File[]; hadFolder: boolean } {
  const files: File[] = [];
  let hadFolder = false;
  const items = Array.from(event.dataTransfer.items ?? []);
  if (items.length > 0) {
    for (const item of items) {
      if (item.kind !== "file") continue;
      const entry = typeof item.webkitGetAsEntry === "function" ? item.webkitGetAsEntry() : null;
      if (entry?.isDirectory) {
        hadFolder = true;
        continue;
      }
      const file = item.getAsFile();
      if (file) files.push(file);
    }
    return { files, hadFolder };
  }
  return { files: Array.from(event.dataTransfer.files), hadFolder };
}

export function ImportDropZone({
  compact = false,
  disabled = false,
  onFiles,
  onFolder,
}: {
  compact?: boolean;
  disabled?: boolean;
  onFiles: (files: File[]) => void;
  onFolder: () => void;
}) {
  const inputId = useId();
  const [over, setOver] = useState(false);
  const coarse = useMediaQuery("(pointer: coarse)", false);

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setOver(false);
    if (disabled) return;
    const { files, hadFolder } = filesFromDrop(event);
    if (hadFolder) onFolder();
    if (files.length > 0) onFiles(files);
  };

  const choose = (
    <>
      <input
        id={inputId}
        type="file"
        multiple
        accept=".xml,.pdf,.zip"
        disabled={disabled}
        aria-label={IMPORT_TEXTS.choose}
        className="peer sr-only"
        onChange={(event) => {
          const chosen = Array.from(event.target.files ?? []);
          event.target.value = "";
          if (chosen.length > 0) onFiles(chosen);
        }}
      />
      <Button
        asChild
        variant="outline"
        className={cn(
          "peer-focus-visible:ring-2 peer-focus-visible:ring-ring peer-focus-visible:ring-offset-2 max-md:h-11",
          disabled && "pointer-events-none opacity-50",
          coarse && "w-full",
        )}
      >
        <label htmlFor={inputId}>{IMPORT_TEXTS.choose}</label>
      </Button>
    </>
  );

  if (compact) {
    return (
      <div
        data-testid="drop-zone"
        onDragOver={(event) => event.preventDefault()}
        onDragEnter={() => setOver(true)}
        onDragLeave={() => setOver(false)}
        onDrop={handleDrop}
        className={cn("flex flex-wrap items-center gap-2 rounded-lg border border-dashed p-3 text-sm", over && "border-primary bg-accent")}
      >
        <span>{over ? IMPORT_TEXTS.dropOver : coarse ? null : IMPORT_TEXTS.dropMore}</span>
        {choose}
      </div>
    );
  }

  return (
    <div
      data-testid="drop-zone"
      onDragOver={(event) => event.preventDefault()}
      onDragEnter={() => setOver(true)}
      onDragLeave={() => setOver(false)}
      onDrop={handleDrop}
      className={cn(
        "flex flex-col items-center gap-3 rounded-lg border border-dashed p-6 text-center",
        over && "border-primary bg-accent",
      )}
    >
      {coarse ? null : (
        <p className="flex items-center gap-2 font-medium">
          <Upload aria-hidden="true" className="size-5" />
          {over ? IMPORT_TEXTS.dropOver : IMPORT_TEXTS.dropHere}
        </p>
      )}
      {choose}
      <p className="text-sm text-muted-foreground">{IMPORT_TEXTS.limits}</p>
    </div>
  );
}
