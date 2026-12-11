"use client";

import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";

export const OVER_BACK = "Voltar";

export function OverContractDialog({
  sentences,
  title,
  confirmLabel,
  pending,
  onBack,
  onConfirm,
}: {
  sentences: readonly string[] | null;
  title: string;
  confirmLabel: string;
  pending: boolean;
  onBack: () => void;
  onConfirm: () => void | Promise<void>;
}) {
  return (
    <AlertDialog
      open={sentences !== null}
      onOpenChange={(open) => {
        if (!open && !pending) onBack();
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          <AlertDialogDescription asChild>
            <div className="flex flex-col gap-2">
              {(sentences ?? []).map((sentence) => (
                <p key={sentence}>{sentence}</p>
              ))}
            </div>
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel disabled={pending}>{OVER_BACK}</AlertDialogCancel>
          <Button type="button" disabled={pending} onClick={() => void onConfirm()}>
            {confirmLabel}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
