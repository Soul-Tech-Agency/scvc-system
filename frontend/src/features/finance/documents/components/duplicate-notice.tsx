"use client";

import { Copy } from "lucide-react";
import Link from "next/link";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { titleHref } from "@/features/finance/lib/paths";

import type { DuplicateHit, DuplicateReason, DuplicateTargetRef } from "../api/types";

export const DUPLICATE_TEXTS = {
  heading: "Possível duplicidade.",
  sameFile: "Este arquivo já está anexado em",
  sameKey: "A chave de acesso já está anexada em",
  sameTransaction: "O número de transação já está anexado em",
  restricted: (count: number) =>
    count === 1 ? "Também há 1 documento que você não pode ver." : `Também há ${count} documentos que você não pode ver.`,
  linkSame: "Vincular o mesmo documento",
  attachAnyway: "Anexar mesmo assim",
  more: (count: number) => `e mais ${count}`,
  found: "Possível duplicidade encontrada.",
} as const;

const REASON_TEXT: Readonly<Record<DuplicateReason, string>> = {
  same_file: DUPLICATE_TEXTS.sameFile,
  same_access_key: DUPLICATE_TEXTS.sameKey,
  same_transaction: DUPLICATE_TEXTS.sameTransaction,
};

export function targetHref(target: DuplicateTargetRef): string | null {
  return target.title_id ? titleHref(target.title_id, target.title_kind ?? "payable") : null;
}

export function mergeHits(...lists: readonly DuplicateHit[][]): DuplicateHit[] {
  const seen = new Set<string>();
  const merged: DuplicateHit[] = [];
  for (const hit of lists.flat()) {
    const key = `${hit.document_id}:${hit.reason}`;
    if (seen.has(key)) continue;
    seen.add(key);
    merged.push(hit);
  }
  return merged;
}

export function DuplicateNotice({
  hits,
  restrictedCount = 0,
  onLinkSame,
  onAttachAnyway,
  disabled = false,
  plainText = false,
}: {
  hits: readonly DuplicateHit[];
  restrictedCount?: number;
  onLinkSame?: (hit: DuplicateHit) => void;
  onAttachAnyway?: () => void;
  disabled?: boolean;
  plainText?: boolean;
}) {
  if (hits.length === 0 && restrictedCount === 0) return null;
  const first = hits.find((hit) => hit.reason === "same_file") ?? hits[0];
  return (
    <Alert variant="warning" role="group" aria-label="Possível duplicidade">
      <Copy aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p className="font-medium">{DUPLICATE_TEXTS.heading}</p>
        {hits.map((hit) => {
          const shown = hit.targets.slice(0, 3);
          const rest = hit.targets.length - shown.length;
          return (
            <p key={`${hit.document_id}:${hit.reason}`}>
              {`${REASON_TEXT[hit.reason]} `}
              {shown.map((target, index) => {
                const href = plainText ? null : targetHref(target);
                const label = target.label ?? (target.target === "settlement" ? "uma baixa" : "outra conta");
                return (
                  <span key={`${target.title_id}-${target.settlement_id}-${index}`}>
                    {index > 0 ? ", " : ""}
                    {href ? (
                      <Link href={href} className="font-medium underline">
                        {label}
                      </Link>
                    ) : (
                      label
                    )}
                  </span>
                );
              })}
              {rest > 0 ? ` ${DUPLICATE_TEXTS.more(rest)}` : ""}
              {"."}
            </p>
          );
        })}
        {restrictedCount > 0 ? <p>{DUPLICATE_TEXTS.restricted(restrictedCount)}</p> : null}
        {first && (onLinkSame || onAttachAnyway) ? (
          <div className="flex flex-wrap gap-2 max-sm:w-full max-sm:flex-col">
            {onLinkSame ? (
              <Button type="button" variant="outline" disabled={disabled} className="max-sm:h-11" onClick={() => onLinkSame(first)}>
                {DUPLICATE_TEXTS.linkSame}
              </Button>
            ) : null}
            {onAttachAnyway ? (
              <Button type="button" variant="outline" disabled={disabled} className="max-sm:h-11" onClick={onAttachAnyway}>
                {DUPLICATE_TEXTS.attachAnyway}
              </Button>
            ) : null}
          </div>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}
