import { Clock, FileText, FileX2 } from "lucide-react";

import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { cn } from "@/lib/utils";

import type { NoteCoverData } from "../api/types";
import { SPLIT_TEXTS } from "../lib/texts";

export function noteCoverText(note: NoteCoverData | null): string {
  if (!note) return SPLIT_TEXTS.noNote;
  const name = ["NF", note.number].filter(Boolean).join(" ");
  const basis = note.basis === "sacas" ? "por sacas" : "por ticket";
  return note.status === "processing" ? `${name} · ${basis} · ${SPLIT_TEXTS.processing}` : `${name} · ${basis}`;
}

export function invoicePath(id: string): string {
  return `/fiscal/notas/${id}`;
}

export function NoteCover({ note, className }: { note: NoteCoverData | null; className?: string }) {
  const canRead = useCan("invoice:read");
  const text = noteCoverText(note);
  if (!note) {
    return (
      <span className={cn("inline-flex items-start gap-1 text-muted-foreground", className)}>
        <FileX2 aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
        <span className="wrap-anywhere">{text}</span>
      </span>
    );
  }
  const Icon = note.status === "processing" ? Clock : FileText;
  return (
    <span className={cn("inline-flex items-start gap-1", className)}>
      <Icon aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      {canRead ? (
        <TextLink href={invoicePath(note.invoice_id)} className="wrap-anywhere">
          {text}
        </TextLink>
      ) : (
        <span className="wrap-anywhere">{text}</span>
      )}
    </span>
  );
}
