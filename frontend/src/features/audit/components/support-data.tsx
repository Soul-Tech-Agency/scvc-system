"use client";

import { ChevronRight } from "lucide-react";
import { useEffect, useId, useState } from "react";

import { EmptyValue } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { notify } from "@/lib/notify";

import type { ChangeRecord } from "../api/types";

export const SUPPORT_TITLE = "Dados completos (para o suporte)";
export const COPY_LABEL = "Copiar";
export const COPIED_LABEL = "Copiado";
export const COPIED_FOR_MS = 3_000;
export const COPY_FAILED_MESSAGE = "Não foi possível copiar. Selecione o texto e copie.";

function CopyButton({ value, label }: { value: string; label: string }) {
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), COPIED_FOR_MS);
    return () => clearTimeout(timer);
  }, [copied]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
    } catch {
      setCopied(false);
      notify.error(COPY_FAILED_MESSAGE);
    }
  };

  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      aria-label={`${copied ? COPIED_LABEL : COPY_LABEL} ${label}`}
      onClick={() => void copy()}
      className="max-md:h-11"
    >
      {copied ? COPIED_LABEL : COPY_LABEL}
    </Button>
  );
}

function Identifier({ label, value }: { label: string; value: string | null }) {
  return (
    <LabeledValue
      label={label}
      value={value ? <span className="font-mono text-sm break-all select-text">{value}</span> : <EmptyValue />}
      action={value ? <CopyButton value={value} label={label} /> : null}
    />
  );
}

function JsonBlock({ title, value }: { title: string; value: unknown }) {
  const headingId = useId();
  return (
    <div className="flex flex-col gap-2">
      <h3 id={headingId} className="text-base font-semibold">
        {title}
      </h3>
      {value === null || value === undefined ? (
        <EmptyValue />
      ) : (
        <pre
          role="region"
          aria-labelledby={headingId}
          tabIndex={0}
          className="max-h-96 overflow-auto rounded-md border bg-muted p-3 font-mono text-sm select-text focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none"
        >
          {JSON.stringify(value, null, 2)}
        </pre>
      )}
    </div>
  );
}

export function SupportData({ record }: { record: ChangeRecord }) {
  const [open, setOpen] = useState(false);
  return (
    <Collapsible open={open} onOpenChange={setOpen} className="flex flex-col gap-4">
      <h2 className="text-lg font-semibold tracking-tight">
        <CollapsibleTrigger asChild>
          <Button
            type="button"
            variant="ghost"
            className="-ml-2.5 h-auto py-2 text-lg font-semibold whitespace-normal max-md:min-h-11"
          >
            <ChevronRight
              aria-hidden="true"
              className={open ? "rotate-90 transition-transform motion-reduce:transition-none" : "transition-transform motion-reduce:transition-none"}
            />
            {SUPPORT_TITLE}
          </Button>
        </CollapsibleTrigger>
      </h2>
      <CollapsibleContent className="flex flex-col gap-6">
        <LabeledValueList>
          <Identifier label="Alteração" value={record.id} />
          <Identifier label="Requisição" value={record.request_id} />
          <Identifier label="Quem fez" value={record.actor_id} />
          <Identifier label="Registro" value={record.entity_id} />
        </LabeledValueList>
        <JsonBlock title="Antes" value={record.before} />
        <JsonBlock title="Depois" value={record.after} />
      </CollapsibleContent>
    </Collapsible>
  );
}
