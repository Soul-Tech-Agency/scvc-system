"use client";

import { TriangleAlert } from "lucide-react";

import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

import type { ImportRowData } from "./api-types";
import { IMPORT_TEXTS, importButtonLabel } from "./import-texts";
import type { Confirmation } from "./row-model";

export function ImportConfirmDialog({
  open,
  count,
  confirmations,
  pending,
  running,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  count: number;
  confirmations: readonly Confirmation[];
  pending: readonly ImportRowData[];
  running: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <Dialog open={open} onOpenChange={(next) => (!next && !running ? onCancel() : undefined)}>
      <DialogContent
        className="grid-cols-[minmax(0,1fr)] max-sm:h-dvh max-sm:max-h-dvh max-sm:max-w-none max-sm:overflow-y-auto max-sm:rounded-none sm:max-w-lg"
        onEscapeKeyDown={(event) => running && event.preventDefault()}
        onInteractOutside={(event) => running && event.preventDefault()}
      >
        <DialogHeader>
          <DialogTitle>{count === 1 ? "Importar 1 nota?" : `Importar ${count} notas?`}</DialogTitle>
          <DialogDescription>
            {count === 1 ? "Será importada 1 nota." : `Serão importadas ${count} notas.`} {IMPORT_TEXTS.nothingChanges}
          </DialogDescription>
        </DialogHeader>
        {confirmations.length > 0 ? (
          <section className="flex min-w-0 flex-col gap-1">
            <h3 className="text-sm font-medium">{`Com sua confirmação (${confirmations.length})`}</h3>
            <ul className="list-disc pl-5 text-sm">
              {confirmations.map((item, index) => (
                <li key={`${item.row.id}-${index}`} className="wrap-anywhere">
                  {`${item.row.original_name}, ${item.text}`}
                </li>
              ))}
            </ul>
          </section>
        ) : null}
        {pending.length > 0 ? (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>
              <p>
                {pending.length === 1
                  ? "1 arquivo ainda espera sua decisão e fica de fora"
                  : `${pending.length} arquivos ainda esperam sua decisão e ficam de fora`}
              </p>
              <p className="wrap-anywhere">{pending.map((row) => row.original_name).join(" · ")}</p>
              <p>Depois de importar, este lote fecha. Para trazê-los, envie de novo em outro lote.</p>
            </AlertDescription>
          </Alert>
        ) : null}
        <DialogFooter className="max-sm:flex-col-reverse">
          <Button type="button" variant="outline" disabled={running} onClick={onCancel} className="max-md:h-11">
            Voltar
          </Button>
          <PendingButton type="button" pending={running} pendingLabel="Importando…" onClick={onConfirm} className="max-md:h-11">
            {importButtonLabel(count)}
          </PendingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
