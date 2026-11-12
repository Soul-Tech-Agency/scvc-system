"use client";

import type { RefObject } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { maskDocument } from "@/lib/masks";
import { PARTNER_TYPE_LABELS, type Partner } from "@/lib/records/partners";

import { PARTNER_INCOMPLETE_TEXTS } from "./partner-labels";

export const DUPLICATE_LIST_LIMIT = 3;

export function duplicateLine(partner: Partner): string {
  const document = partner.document
    ? maskDocument(partner.document)
    : PARTNER_INCOMPLETE_TEXTS.noDocument;
  const types = partner.types.map((type) => PARTNER_TYPE_LABELS[type]).join(", ");
  return `${partner.name} · ${document} · ${types}`;
}

export function PartnerDuplicateDialog({
  matches,
  onBack,
  onContinue,
  returnFocusTo,
}: {
  matches: readonly Partner[] | null;
  onBack: () => void;
  onContinue: () => void;
  returnFocusTo: RefObject<HTMLElement | null>;
}) {
  const shown = (matches ?? []).slice(0, DUPLICATE_LIST_LIMIT);
  const more = (matches?.length ?? 0) - shown.length;
  return (
    <ConfirmDialog
      open={matches !== null}
      onOpenChange={(open) => {
        if (!open) onBack();
      }}
      variant="default"
      title={PARTNER_INCOMPLETE_TEXTS.duplicateTitle}
      description={
        <span className="block">
          <span role="list" className="flex flex-col gap-1">
            {shown.map((partner) => (
              <span key={partner.id} role="listitem">{duplicateLine(partner)}</span>
            ))}
            {more > 0 ? <span role="listitem">{`e mais ${more}`}</span> : null}
          </span>
        </span>
      }
      cancelLabel={PARTNER_INCOMPLETE_TEXTS.duplicateBack}
      confirmLabel={PARTNER_INCOMPLETE_TEXTS.duplicateContinue}
      onConfirm={onContinue}
      onCloseAutoFocus={(event) => {
        const target = returnFocusTo.current;
        if (!target?.isConnected) return;
        event.preventDefault();
        target.focus();
      }}
    />
  );
}
