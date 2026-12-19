"use client";

import { TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Alert } from "@/components/ui/alert";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useSetEnvironment } from "../api/fiscal-profile";
import { NUMBERING_TEXTS, nextProductionNoteText } from "../lib/numbering-texts";

export const PRODUCTION_TEXTS = {
  title: "Passar a emitir notas com valor fiscal?",
  description:
    "A partir de agora, cada nota emitida vale de verdade e vai para a SEFAZ de produção. Antes de continuar, confira as regras fiscais com o seu contador.",
  word: "PRODUÇÃO",
  cancel: "Cancelar",
  confirm: "Passar para produção",
  pending: "Alterando…",
  success: "Ambiente alterado para produção.",
} as const;

const INCOMPLETE = "fiscal_profile_incomplete";
const PRODUCTION_NUMBER_MISSING = "production_number_missing";

function MissingNumberDialog({
  open,
  onOpenChange,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent onCloseAutoFocus={onCloseAutoFocus}>
        <AlertDialogHeader>
          <AlertDialogTitle>{PRODUCTION_TEXTS.title}</AlertDialogTitle>
        </AlertDialogHeader>
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDialogDescription className="text-warning">
            {NUMBERING_TEXTS.productionNumberMissing}
          </AlertDialogDescription>
        </Alert>
        <AlertDialogFooter>
          <AlertDialogCancel>{NUMBERING_TEXTS.close}</AlertDialogCancel>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

export function ProductionDialog({
  open,
  onOpenChange,
  nextProductionNumber,
  onChanged,
  onIncomplete,
  onCloseAutoFocus,
  onFillProductionNumber,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  nextProductionNumber: number | null;
  onChanged: () => void;
  onIncomplete: () => void;
  onCloseAutoFocus?: (event: Event) => void;
  onFillProductionNumber: (event: Event) => void;
}) {
  const change = useSetEnvironment();
  const [wasOpen, setWasOpen] = useState(open);
  const [shown, setShown] = useState<number | null>(nextProductionNumber);
  const refusedMissing = useRef(false);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setShown(nextProductionNumber);
  }

  if (shown === null) {
    return <MissingNumberDialog open={open} onOpenChange={onOpenChange} onCloseAutoFocus={onFillProductionNumber} />;
  }

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={PRODUCTION_TEXTS.title}
      description={
        <>
          {PRODUCTION_TEXTS.description}
          <span className="mt-2 block">{nextProductionNoteText(shown)}</span>
        </>
      }
      confirmText={PRODUCTION_TEXTS.word}
      ignoreAccents
      confirmLabel={PRODUCTION_TEXTS.confirm}
      pendingLabel={PRODUCTION_TEXTS.pending}
      cancelLabel={PRODUCTION_TEXTS.cancel}
      variant="default"
      codes={[INCOMPLETE]}
      blockingCodes={{ [PRODUCTION_NUMBER_MISSING]: null }}
      onConfirm={async () => {
        await change.mutateAsync("production");
        notify.success(PRODUCTION_TEXTS.success);
        onChanged();
      }}
      onError={(error) => {
        if (!isApiError(error)) return;
        if (error.code === PRODUCTION_NUMBER_MISSING) refusedMissing.current = true;
        if (error.code === INCOMPLETE || error.code === PRODUCTION_NUMBER_MISSING) onIncomplete();
      }}
      onCloseAutoFocus={(event) => {
        if (refusedMissing.current) {
          refusedMissing.current = false;
          onFillProductionNumber(event);
          return;
        }
        onCloseAutoFocus?.(event);
      }}
    />
  );
}
