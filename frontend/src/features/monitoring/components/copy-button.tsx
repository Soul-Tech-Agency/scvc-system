"use client";

import { Check, CircleAlert, Copy } from "lucide-react";
import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";

export const COPY_TEXTS = {
  copy: "Copiar URL",
  copied: "Copiado",
  status: "URL copiada.",
  failed: "Não foi possível copiar. Selecione a URL e copie.",
};

export const COPIED_DURATION = 3_000;

export function CopyButton({
  value,
  accessibleName,
  label = COPY_TEXTS.copy,
  autoFocus = false,
}: {
  value: string;
  accessibleName: string;
  label?: string;
  autoFocus?: boolean;
}) {
  const [copied, setCopied] = useState(false);
  const [failed, setFailed] = useState(false);
  const [status, setStatus] = useState("");

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), COPIED_DURATION);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const copy = async () => {
    setStatus("");
    try {
      await navigator.clipboard.writeText(value);
    } catch {
      setCopied(false);
      setFailed(true);
      return;
    }
    setFailed(false);
    setCopied(true);
    setStatus(COPY_TEXTS.status);
  };

  return (
    <div className="flex flex-col gap-2">
      <Button
        type="button"
        variant="outline"
        aria-label={accessibleName}
        data-autofocus={autoFocus ? "" : undefined}
        className="max-sm:h-11 max-sm:w-full sm:self-start"
        onClick={() => void copy()}
      >
        {copied ? <Check aria-hidden="true" data-icon="inline-start" /> : <Copy aria-hidden="true" data-icon="inline-start" />}
        {copied ? COPY_TEXTS.copied : label}
      </Button>
      <p aria-live="polite" className="sr-only">
        {status}
      </p>
      {failed ? (
        <p role="alert" className="flex items-start gap-1.5 text-sm text-destructive">
          <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
          <span>{COPY_TEXTS.failed}</span>
        </p>
      ) : null}
    </div>
  );
}
