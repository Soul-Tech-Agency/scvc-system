"use client";

import { CircleAlert } from "lucide-react";
import { useState } from "react";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useUpdateContract, type Contract } from "../api/contracts";
import { isNotFound } from "../lib/page-errors";
import { BUYERS_TEXTS, ContractBuyersEditor, type BuyerInfo } from "./contract-buyers-editor";
import { additionalBuyerIdsOf } from "../lib/contracts";

export const BUYERS_DIALOG_TEXTS = {
  change: "Mudar os compradores",
  title: "Compradores do contrato",
  submit: "Salvar",
  pending: "Salvando…",
  saved: "Compradores salvos.",
  discardTitle: "Descartar as alterações?",
  discardBody: "As mudanças nos compradores ainda não foram salvas.",
  discard: "Descartar",
};

type Failure = { code: string; message: string; field: string | null };

function sameSet(left: string[], right: string[]): boolean {
  return left.length === right.length && left.every((id) => right.includes(id));
}

function BuyersForm({ contract, onClose, onGone }: { contract: Contract; onClose: () => void; onGone: () => void }) {
  const update = useUpdateContract(contract.id);
  const saved = additionalBuyerIdsOf(contract);
  const [value, setValue] = useState(saved);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [discarding, setDiscarding] = useState(false);
  const changed = !sameSet(value, saved);
  const principalBuyer = contract.buyers?.find((buyer) => buyer.principal);
  const principal: BuyerInfo = {
    id: contract.partner_id,
    name: principalBuyer?.name ?? contract.partner_name,
    document: principalBuyer?.document ?? null,
  };
  const known = contract.buyers?.map((buyer) => ({ id: buyer.partner_id, name: buyer.name, document: buyer.document }));

  const cancel = () => {
    if (changed) setDiscarding(true);
    else onClose();
  };

  const save = async () => {
    setFailure(null);
    if (!changed) {
      notify.success(BUYERS_DIALOG_TEXTS.saved);
      onClose();
      return;
    }
    try {
      await update.mutateAsync({ additional_buyer_ids: value });
    } catch (error) {
      if (isNotFound(error)) {
        onGone();
        return;
      }
      if (isApiError(error)) {
        setFailure({ code: error.code, message: error.message, field: error.field ?? null });
        return;
      }
      throw error;
    }
    notify.success(BUYERS_DIALOG_TEXTS.saved);
    onClose();
  };

  const topAlert = failure && (failure.code === "barter_several_buyers" || (failure.code !== "contract_buyer_in_use" && failure.field !== "additional_buyer_ids"));
  const listError = failure && failure.field === "additional_buyer_ids" && failure.code !== "contract_buyer_in_use" ? failure.message : null;

  return (
    <div className="flex flex-col gap-4">
      {topAlert ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{failure.message}</AlertDescription>
        </Alert>
      ) : null}
      {failure?.code === "contract_buyer_in_use" ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            {failure.message}
            <Button
              type="button"
              variant="outline"
              onClick={() => {
                setValue(saved);
                setFailure(null);
              }}
            >
              {BUYERS_TEXTS.reload}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <ContractBuyersEditor
        value={value}
        principal={principal}
        known={known}
        onChange={(next) => {
          setValue(next);
          setFailure(null);
        }}
        invalid={listError !== null}
        describedBy={listError !== null ? "contract-buyers-dialog-error" : undefined}
      />
      {listError !== null ? <FieldErrorMessage id="contract-buyers-dialog-error" message={listError} /> : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={cancel} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <Button type="button" onClick={() => void save()} disabled={update.isPending} className="max-sm:h-11">
          {update.isPending ? BUYERS_DIALOG_TEXTS.pending : BUYERS_DIALOG_TEXTS.submit}
        </Button>
      </DialogFooter>
      <ConfirmDialog
        open={discarding}
        onOpenChange={setDiscarding}
        title={BUYERS_DIALOG_TEXTS.discardTitle}
        description={BUYERS_DIALOG_TEXTS.discardBody}
        confirmLabel={BUYERS_DIALOG_TEXTS.discard}
        variant="default"
        onConfirm={onClose}
      />
    </div>
  );
}

export function ContractBuyersDialog({
  open,
  onOpenChange,
  contract,
  onGone,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contract: Contract | null;
  onGone: () => void;
}) {
  const [opening, setOpening] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpening((count) => count + 1);
  }
  return (
    <Dialog open={open && contract !== null} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-dvh overflow-y-auto sm:max-w-lg">
        {contract ? (
          <>
            <DialogHeader>
              <DialogTitle>{BUYERS_DIALOG_TEXTS.title}</DialogTitle>
              <DialogDescription className="sr-only">{BUYERS_TEXTS.helper(contract.partner_name ?? "")}</DialogDescription>
            </DialogHeader>
            <BuyersForm
              key={`${contract.id}-${opening}`}
              contract={contract}
              onClose={() => onOpenChange(false)}
              onGone={() => {
                onOpenChange(false);
                onGone();
              }}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
