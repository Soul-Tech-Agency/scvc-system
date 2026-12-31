"use client";

import { CircleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { FocusedAlertAction } from "@/components/shared/focused-alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useUpdateContract, type Contract } from "../api/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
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
  refresh: "Atualizar",
  refreshed: "A lista foi atualizada.",
};

type Failure = {
  code: string;
  message: string;
  field: string | null;
  status: number;
};

function sameSet(left: string[], right: string[]): boolean {
  return left.length === right.length && left.every((id) => right.includes(id));
}

type CloseGuard = { current: (() => void) | null };

function BuyersForm({
  contract,
  onClose,
  onRefresh,
  guardRef,
}: {
  contract: Contract;
  onClose: () => void;
  onRefresh: () => void;
  guardRef: CloseGuard;
}) {
  const update = useUpdateContract(contract.id);
  const saved = additionalBuyerIdsOf(contract);
  const [value, setValue] = useState(saved);
  const [base, setBase] = useState(saved);
  const [reloading, setReloading] = useState(false);
  const [refreshed, setRefreshed] = useState(false);
  if (!sameSet(saved, base)) {
    setBase(saved);
    if (reloading || sameSet(value, base)) {
      setValue(saved);
      setReloading(false);
    }
  }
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
    if (update.isPending) return;
    if (changed) setDiscarding(true);
    else onClose();
  };
  useEffect(() => {
    guardRef.current = cancel;
    return () => {
      guardRef.current = null;
    };
  });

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
      if (isApiError(error)) {
        if (error.status === 404) onRefresh();
        setFailure({ code: error.code, message: error.message, field: error.field ?? null, status: error.status });
        return;
      }
      setFailure({
        code: "internal",
        message: errorMessage(error),
        field: null,
        status: 0,
      });
      return;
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
          <AlertDescription className="flex flex-col items-start gap-2">
            {failure.message}
            {failure.status === 409 ? (
              <FocusedAlertAction
                onClick={() => {
                  setReloading(true);
                  setValue(saved);
                  setRefreshed(true);
                  onRefresh();
                  setFailure(null);
                }}
              >
                {BUYERS_DIALOG_TEXTS.refresh}
              </FocusedAlertAction>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {failure?.code === "contract_buyer_in_use" ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            {failure.message}
            <FocusedAlertAction
              onClick={() => {
                setValue(saved);
                setFailure(null);
              }}
            >
              {BUYERS_TEXTS.reload}
            </FocusedAlertAction>
          </AlertDescription>
        </Alert>
      ) : null}
      <ContractBuyersEditor
        value={value}
        listClassName="rounded-lg border"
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
      {refreshed ? <p className="text-sm text-muted-foreground">{BUYERS_DIALOG_TEXTS.refreshed}</p> : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={cancel} disabled={update.isPending}>
          {CANCEL_LABEL}
        </Button>
        <Button type="button" onClick={() => void save()} disabled={update.isPending}>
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
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contract: Contract | null;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const guardRef = useRef<(() => void) | null>(null);
  const [opening, setOpening] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpening((count) => count + 1);
  }
  return (
    <Dialog
      open={open && contract !== null}
      onOpenChange={(next) => {
        if (!next && guardRef.current) guardRef.current();
        else onOpenChange(next);
      }}
    >
      <DialogContent className="max-h-dvh overflow-y-auto sm:max-w-lg" onCloseAutoFocus={onCloseAutoFocus}>
        {contract ? (
          <>
            <DialogHeader>
              <DialogTitle>{BUYERS_DIALOG_TEXTS.title}</DialogTitle>
              <DialogDescription className="sr-only">
                {BUYERS_TEXTS.helper(contract.partner_name ?? REMOVED_PARTNER_LABEL)}
              </DialogDescription>
            </DialogHeader>
            <BuyersForm
              key={`${contract.id}-${opening}`}
              contract={contract}
              guardRef={guardRef}
              onClose={() => onOpenChange(false)}
              onRefresh={onGone}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
