"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { FileInput } from "@/components/shared/file-input";
import { ApiError } from "@/lib/api/api-error";
import type { FileFieldValue } from "@/lib/form-schemas";
import { useFileUpload } from "@/lib/use-file-upload";

import { refreshAfterDocumentChange } from "../api/hooks";
import type { DuplicateHit } from "../api/types";
import { classifyAttachError } from "../lib/attach-errors";
import { ACCEPT_NO_XML, FILE_MESSAGES, FILE_MESSAGES_NO_XML, MAX_BYTES } from "../lib/labels";
import { DuplicateNotice, mergeHits } from "./duplicate-notice";
import { FieldBox } from "./field-box";
import { RECEIPT_TEXTS, ReceiptUploadRow, receiptSignature, uploadReceipt, useReceiptDraft } from "./receipt-part";

export const REFUND_PROOF_TEXTS = {
  label: "Comprovante da devolução",
  helper: `O comprovante de que o dinheiro voltou, não o do pagamento. ${RECEIPT_TEXTS.choose}.`,
  missing: "Anexe o comprovante para continuar.",
  duplicate: "Este arquivo já está anexado em outro lugar. Se é mesmo o comprovante da devolução, confirme o estorno de novo.",
  notReversed: "A baixa não foi estornada.",
} as const;

export const REFUND_PROOF_NOT_SENT = "refund_proof_not_sent";
export const REFUND_PROOF_CODES = [REFUND_PROOF_NOT_SENT, "refund_proof_required", "refund_proof_is_payment_proof"] as const;

export type RefundProof = {
  field: ReactNode;
  preparing: boolean;
  send: () => Promise<void>;
  reset: () => void;
};

export function useRefundProof(settlementId: string | null, companyId: string | undefined): RefundProof {
  const queryClient = useQueryClient();
  const upload = useFileUpload("finance_document", companyId);
  const draft = useReceiptDraft(upload.companyId);
  const input = useRef<HTMLInputElement>(null);
  const sent = useRef<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<{ message: string } | null>(null);
  const [hits, setHits] = useState<DuplicateHit[] | null>(null);

  useEffect(() => {
    if (failure) input.current?.focus();
  }, [failure]);

  const choose = (value: FileFieldValue) => {
    setFailure(null);
    setHits(null);
    void draft.chooseFile(value);
  };

  const refuse = (message: string): never => {
    setFailure({ message });
    throw new ApiError({ status: 422, code: REFUND_PROOF_NOT_SENT, message: REFUND_PROOF_TEXTS.notReversed });
  };

  const send = async () => {
    if (!settlementId) return;
    setFailure(null);
    if (!draft.file) return refuse(draft.fileError ?? REFUND_PROOF_TEXTS.missing);
    const file = receiptSignature(draft, settlementId);
    if (sent.current === file) return;
    const confirmDuplicate = hits !== null;
    setBusy(true);
    try {
      const { signal } = upload.start(draft.file.size);
      await uploadReceipt(settlementId, draft, draft.ring.keyFor(`${file}:${confirmDuplicate}`), {
        signal,
        companyId: upload.companyId,
        onUpload: upload.onUpload,
        confirmDuplicate,
        refund: true,
      });
      sent.current = file;
      void refreshAfterDocumentChange(queryClient);
    } catch (error) {
      const problem = classifyAttachError(error);
      if (problem.kind === "key_reused") draft.ring.reset();
      if (problem.kind !== "duplicate") refuse(problem.message);
      else {
        setHits(problem.hits);
        refuse(REFUND_PROOF_TEXTS.duplicate);
      }
    } finally {
      upload.reset();
      setBusy(false);
    }
  };

  const reset = () => {
    setFailure(null);
    setHits(null);
    sent.current = null;
    void draft.chooseFile(null);
  };

  const field = !settlementId ? null : upload.view && draft.file ? (
    <ReceiptUploadRow file={draft.file} upload={upload} />
  ) : (
    <div className="flex flex-col gap-3">
      <FieldBox label={REFUND_PROOF_TEXTS.label} error={failure?.message ?? draft.fileError} helper={REFUND_PROOF_TEXTS.helper}>
        {(props) => (
          <FileInput
            {...props}
            ref={input}
            aria-required
            value={draft.fileError && !draft.file ? { invalid: draft.fileError } : draft.file}
            onChange={choose}
            accept={ACCEPT_NO_XML}
            maxBytes={MAX_BYTES}
            messages={{ type: FILE_MESSAGES_NO_XML.type, tooLarge: FILE_MESSAGES.tooLarge, empty: FILE_MESSAGES.empty }}
            disabled={busy || draft.preparing}
          />
        )}
      </FieldBox>
      {draft.preparing ? <p role="status" className="text-sm">{RECEIPT_TEXTS.preparing}</p> : null}
      {busy ? <p role="status" className="text-sm">{RECEIPT_TEXTS.sending}</p> : null}
      <DuplicateNotice hits={mergeHits(hits ?? [], draft.hits)} restrictedCount={draft.restrictedCount} />
    </div>
  );

  return { field, preparing: draft.preparing, send, reset };
}
