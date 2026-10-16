"use client";

import { Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";

import { EmptyValue } from "@/components/shared/formatted-values";
import { Button } from "@/components/ui/button";
import { groupAccessKey } from "@/lib/fiscal-formats";
import { cn } from "@/lib/utils";

export const COPY_LABEL = "Copiar";
export const COPIED_LABEL = "Copiado";
export const ACCESS_KEY_NAME = "chave de acesso";
export const ACCESS_KEY_COPIED_STATUS = "Chave de acesso copiada.";
const COPIED_MS = 3_000;

export function AccessKey({
  value,
  emptyText,
  className,
}: {
  value: string | null | undefined;
  emptyText?: string;
  className?: string;
}) {
  const [copied, setCopied] = useState(false);
  const [status, setStatus] = useState("");

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), COPIED_MS);
    return () => window.clearTimeout(timer);
  }, [copied]);

  if (!value) return <EmptyValue hiddenText={emptyText} className={className} />;

  const copy = async () => {
    setStatus("");
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      setStatus(ACCESS_KEY_COPIED_STATUS);
    } catch {
      setCopied(false);
    }
  };

  const label = copied ? COPIED_LABEL : COPY_LABEL;

  return (
    <span className={cn("inline-flex flex-wrap items-center gap-2", className)}>
      <span className="font-mono break-all tabular-nums select-all">{groupAccessKey(value)}</span>
      <Button
        type="button"
        variant="outline"
        size="sm"
        aria-label={`${label} ${ACCESS_KEY_NAME}`}
        onClick={() => void copy()}
        className="max-md:h-11"
      >
        {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
        {label}
      </Button>
      <span role="status" className="sr-only">
        {status}
      </span>
    </span>
  );
}
