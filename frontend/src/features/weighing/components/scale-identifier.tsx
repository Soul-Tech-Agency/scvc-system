"use client";

import { Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";

import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";

import { IDENTIFIER_COPIED, copyIdentifier } from "../lib/clipboard";
import { TextLink } from "@/components/shared/text-link";

export const COPY_LABEL = "Copiar";
export const COPIED_LABEL = "Copiado";
export const IDENTIFIER_NAME = "o identificador da balança";
const COPIED_MS = 3_000;

export function ScaleIdentifier({ id }: { id: string }) {
  const canCreateKey = useCan("integration_key:create");
  const [copied, setCopied] = useState(false);
  const [status, setStatus] = useState("");

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), COPIED_MS);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const copy = async () => {
    setStatus("");
    if (await copyIdentifier(id)) {
      setCopied(true);
      setStatus(IDENTIFIER_COPIED);
    }
  };

  const label = copied ? COPIED_LABEL : COPY_LABEL;

  return (
    <section aria-labelledby="para-a-automacao" className="flex flex-col gap-3">
      <h2 id="para-a-automacao" className="text-lg font-semibold tracking-tight">
        Para a automação da balança
      </h2>
      <LabeledValueList>
        <LabeledValue
          label="Identificador da balança"
          value={<span className="font-mono break-all select-all">{id}</span>}
          action={
            <Button
              type="button"
              variant="outline"
              size="sm"
              aria-label={`${label} ${IDENTIFIER_NAME}`}
              onClick={() => void copy()}
              className="max-sm:h-11 max-sm:w-full"
            >
              {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
              {label}
            </Button>
          }
        />
      </LabeledValueList>
      <p role="status" className="sr-only">
        {status}
      </p>
      <p className="max-w-prose text-sm text-muted-foreground">
        A automação envia este identificador com cada ticket. Ela também precisa de uma chave de integração que
        possa criar tickets.
      </p>
      {canCreateKey ? (
        <TextLink href="/chaves-de-integracao/nova" className="self-start max-md:py-3">
          Criar chave de integração
        </TextLink>
      ) : null}
    </section>
  );
}
