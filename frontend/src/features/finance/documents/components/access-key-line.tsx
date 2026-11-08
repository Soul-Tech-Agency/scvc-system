"use client";

import { Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";

import { groupAccessKey } from "../lib/access-key";

export const KEY_TEXTS = {
  copy: "Copiar",
  copied: "Copiado",
  name: "chave de acesso",
  status: "Chave de acesso copiada.",
} as const;

const COPIED_MS = 3_000;

export function AccessKeyLine({ value }: { value: string }) {
  const [copied, setCopied] = useState(false);
  const [status, setStatus] = useState("");

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), COPIED_MS);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const copy = async () => {
    setStatus("");
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      setStatus(KEY_TEXTS.status);
    } catch {
      setCopied(false);
    }
  };

  const label = copied ? KEY_TEXTS.copied : KEY_TEXTS.copy;
  return (
    <span className="inline-flex flex-wrap items-center gap-2 text-sm">
      <span className="font-mono tabular-nums select-all">{groupAccessKey(value)}</span>
      <Button type="button" variant="outline" size="sm" aria-label={`${label} ${KEY_TEXTS.name}`} onClick={() => void copy()} className="max-md:h-11">
        {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
        {label}
      </Button>
      <span role="status" className="sr-only">
        {status}
      </span>
    </span>
  );
}
