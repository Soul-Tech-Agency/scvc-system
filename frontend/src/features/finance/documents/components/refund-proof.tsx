"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { FileInput } from "@/components/shared/file-input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { ApiError, isApiError } from "@/lib/api/api-error";
import type { FileFieldValue } from "@/lib/form-schemas";
import { useFileUpload } from "@/lib/use-file-upload";

import { refreshAfterDocumentChange } from "../api/hooks";
import type { DuplicateHit } from "../api/types";
import { classifyAttachError } from "../lib/attach-errors";
import { emptyValues } from "../lib/field-specs";
import { ACCEPT_NO_XML, FILE_MESSAGES, FILE_MESSAGES_NO_XML, MAX_BYTES } from "../lib/labels";
import { DuplicateNotice, mergeHits } from "./duplicate-notice";
import { FieldBox } from "./field-box";
import { RECEIPT_TEXTS, ReceiptData, ReceiptUploadRow, receiptSignature, uploadReceipt, useReceiptDraft } from "./receipt-part";

export const REFUND_PROOF_TEXTS = {
  label: "Comprovante da devolução",
  helper: `O comprovante de que o dinheiro voltou, não o do pagamento. ${RECEIPT_TEXTS.choose}.`,
  missing: "Anexe o comprovante para continuar.",
  duplicate: "Este arquivo já está anexado em outro lugar. Se é mesmo o comprovante da devolução, confirme o estorno de novo.",
  data: "Confira os dados do comprovante da devolução.",
  notReversed: "A baixa não foi estornada.",
} as const;

export const REFUND_CHOICE_TEXTS = {
  legend: "O que aconteceu com o dinheiro",
  givenBack: "O dinheiro foi devolvido",
  mistake: "Foi digitado por engano: nenhum dinheiro saiu nem entrou",
  wrongData: "O pagamento existe, lancei com dado errado",
} as const;

export const REFUND_PROOF_NOT_SENT = "refund_proof_not_sent";
export const REFUND_PROOF_REQUIRED = "refund_proof_required";
const AMOUNT_DIFFERS = "refund_proof_amount_differs";
export const REFUND_PROOF_CODES = [REFUND_PROOF_NOT_SENT, REFUND_PROOF_REQUIRED, AMOUNT_DIFFERS, "refund_proof_is_payment_proof"] as const;

export type MoneyOutcome = "given_back" | "kept" | "mistake" | "wrong_data";

export const MONEY_STATEMENTS: Partial<Record<MoneyOutcome, { no_money_moved: true } | { wrong_data: true }>> = {
  mistake: { no_money_moved: true },
  wrong_data: { wrong_data: true },
};

export function MoneyChoice({
  legend,
  options,
  value,
  onChange,
  children,
}: {
  legend: string;
  options: readonly { value: MoneyOutcome; label: string }[];
  value: MoneyOutcome;
  onChange: (value: MoneyOutcome) => void;
  children?: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-3">
      <RadioGroup aria-label={legend} value={value} onValueChange={(next) => onChange(next as MoneyOutcome)}>
        {options.map((option) => (
          <label key={option.value} className="flex min-h-11 items-center gap-2 text-sm">
            <RadioGroupItem value={option.value} />
            {option.label}
          </label>
        ))}
      </RadioGroup>
      {children}
    </div>
  );
}

export type RefundProof = {
  field: ReactNode;
  preparing: boolean;
  sent: string | null;
  sentId: () => string | null;
  send: () => Promise<boolean>;
  refused: (error: unknown) => void;
  reset: () => void;
};

export function useRefundProof(
  settlementId: string | null,
  companyId: string | undefined,
  texts: Record<keyof typeof REFUND_PROOF_TEXTS, string> = REFUND_PROOF_TEXTS,
): RefundProof {
  const queryClient = useQueryClient();
  const upload = useFileUpload("finance_document", companyId);
  const draft = useReceiptDraft(upload.companyId);
  const input = useRef<HTMLInputElement>(null);
  const [sent, setSent] = useState<{ file: File; id: string } | null>(null);
  const sentId = useRef<string | null>(null);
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
    throw new ApiError({ status: 422, code: REFUND_PROOF_NOT_SENT, message: texts.notReversed });
  };

  const send = async () => {
    if (!settlementId) return false;
    setFailure(null);
    if (!draft.file) return refuse(draft.fileError ?? REFUND_PROOF_TEXTS.missing);
    const file = receiptSignature(draft, settlementId);
    if (sent?.file === draft.file) return false;
    if (!draft.validate()) {
      throw new ApiError({ status: 422, code: REFUND_PROOF_NOT_SENT, message: REFUND_PROOF_TEXTS.data });
    }
    const confirmDuplicate = hits !== null;
    setBusy(true);
    try {
      const { signal } = upload.start(draft.file.size);
      const document = await uploadReceipt(settlementId, draft, draft.ring.keyFor(`${file}:${confirmDuplicate}`), {
        signal,
        companyId: upload.companyId,
        onUpload: upload.onUpload,
        confirmDuplicate,
        refund: true,
      });
      sentId.current = document.id;
      setSent({ file: draft.file, id: document.id });
      void refreshAfterDocumentChange(queryClient);
      return true;
    } catch (error) {
      const problem = classifyAttachError(error);
      if (problem.kind === "key_reused") draft.ring.reset();
      if (problem.kind !== "duplicate") return refuse(problem.message);
      setHits(problem.hits);
      return refuse(texts.duplicate);
    } finally {
      upload.reset();
      setBusy(false);
    }
  };

  const refused = (error: unknown) => {
    if (!isApiError(error) || error.code !== REFUND_PROOF_REQUIRED) return;
    setSent(null);
    draft.ring.reset();
  };

  const reset = () => {
    setFailure(null);
    setHits(null);
    setSent(null);
    for (const [name, value] of Object.entries(emptyValues("comprovante"))) draft.setValue(name, value);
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
      <ReceiptData draft={draft} disabled={busy || (sent !== null && sent.file === draft.file)} />
    </div>
  );

  return { field, preparing: draft.preparing, sent: sent?.id ?? null, sentId: () => sentId.current, send, refused, reset };
}

export function useRefundConfirmation(proof?: RefundProof) {
  const confirmed = useRef(false);

  const reverse = async (call: (confirmation: { confirm_refund_amount?: true }) => Promise<unknown>) => {
    if (await proof?.send()) confirmed.current = false;
    try {
      await call(confirmed.current ? { confirm_refund_amount: true } : {});
    } catch (error) {
      if (isApiError(error) && error.code === AMOUNT_DIFFERS) confirmed.current = true;
      proof?.refused(error);
      throw error;
    }
  };

  const reset = () => {
    confirmed.current = false;
    proof?.reset();
  };

  return { reverse, reset };
}
