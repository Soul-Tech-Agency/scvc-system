"use client";

import Link from "next/link";
import { Info, TriangleAlert } from "lucide-react";
import { useState } from "react";

import { CANCEL_LABEL, CLOSE_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ChoiceOption } from "@/components/shared/radio-field";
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
import { RadioGroup } from "@/components/ui/radio-group";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useLinkable, useLinkWithdrawal, useRefreshAfterLink, useUnlinkWithdrawal } from "../api/withdrawal-link";
import type { Linkable, LinkableContract } from "../api/types";
import { PARTNER_CONTRACT_LABEL, newPartnerContractPath, sacks } from "../lib/names";

export const LINK_TEXTS = {
  title: "Ligar a carga a um contrato de sócio",
  changeTitle: "Trocar o contrato de sócio",
  fixed: "Ligar não muda o estoque, a taxa da retirada nem as contas.",
  choose: "Escolha o contrato.",
  legend: "Contrato",
  link: "Ligar",
  linking: "Ligando…",
  reversed: "Esta carga foi estornada e não pode ser ligada.",
  loadError: "Não foi possível buscar os contratos.",
  retry: "Tentar de novo",
  refresh: "Atualizar",
  forbidden: "Você não tem permissão para ligar esta carga.",
  unlinked: "Carga desligada do contrato.",
  unlink: "Desligar",
  unlinking: "Desligando…",
};

export function unlinkTitle(number: string): string {
  return `Desligar a carga do contrato de sócio ${number}?`;
}

export function unlinkText(seller: string | null): string {
  return `A carga continua como retirada de ${seller ?? "sócio removido"}, com a taxa. Ela só deixa de contar como entregue no contrato.`;
}

function origin(code: string | null): string {
  return code ? `Ticket ${code}` : "Saída manual";
}

function optionLabel(contract: LinkableContract): string {
  return `${PARTNER_CONTRACT_LABEL} ${contract.number} · ${contract.buyer_name ?? "Comprador removido"}`;
}

function optionLine(contract: LinkableContract): string {
  return `${contract.harvest_name} · a entregar ${sacks(contract.to_deliver)}`;
}

function describe(linkable: Linkable): string {
  const { withdrawal } = linkable;
  return [
    withdrawal.seller_name ?? "Sócio removido",
    `${sacks(withdrawal.quantity)}${withdrawal.product_name ? ` de ${withdrawal.product_name}` : ""}`,
    formatCalendarDate(withdrawal.withdrawn_on),
    origin(withdrawal.ticket_scale_code),
  ].join(" · ");
}

function overText(grams: number): string {
  return `Com esta carga, o contrato fica ${sacks(grams)} acima do combinado.`;
}

function harvestText(load: string | null, contract: string): string {
  return `Esta carga foi lançada na safra ${load ?? "(sem safra)"}. O contrato é da safra ${contract}: a carga conta no contrato, e o estoque não muda.`;
}

function LinkBody({ linkable, onClose, onDone }: { linkable: Linkable; onClose: () => void; onDone: () => void }) {
  const canCreate = useCan("partner_contract:create");
  const link = useLinkWithdrawal();
  const { withdrawal, contracts } = linkable;
  const current = withdrawal.partner_contract?.id ?? null;
  const [picked, setPicked] = useState<string | null>(current ?? (contracts.length === 1 ? (contracts[0]?.id ?? null) : null));
  const [needsChoice, setNeedsChoice] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const refreshAfterLink = useRefreshAfterLink();
  const chosen = contracts.find((contract) => contract.id === picked) ?? null;

  if (linkable.reversed) {
    return (
      <>
        <p className="text-sm">{LINK_TEXTS.reversed}</p>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onClose} className="max-sm:h-11">
            {CLOSE_LABEL}
          </Button>
        </DialogFooter>
      </>
    );
  }

  if (contracts.length === 0) {
    return (
      <>
        <p className="text-sm">{`${withdrawal.seller_name ?? "O sócio"} não tem contrato de sócio aberto${withdrawal.product_name ? ` de ${withdrawal.product_name}` : ""}.`}</p>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onClose} className="max-sm:h-11">
            {CLOSE_LABEL}
          </Button>
          {canCreate ? (
            <Button asChild className="max-sm:h-11">
              <Link href={newPartnerContractPath({})}>Cadastrar contrato de sócio</Link>
            </Button>
          ) : null}
        </DialogFooter>
      </>
    );
  }

  const submit = async () => {
    if (!chosen) {
      setNeedsChoice(true);
      return;
    }
    setError(null);
    try {
      await link.mutateAsync({
        withdrawalId: withdrawal.id,
        version: withdrawal.version ?? 0,
        partnerContractId: chosen.id,
      });
    } catch (caught) {
      setError(caught);
      return;
    }
    notify.success(`Carga ligada ao contrato de sócio ${chosen.number}.`);
    onDone();
  };

  const differs = chosen !== null && (chosen.harvest_name ?? "") !== (withdrawal.harvest_name ?? "");
  const over = chosen !== null && chosen.id !== current && withdrawal.quantity > chosen.to_deliver ? withdrawal.quantity - chosen.to_deliver : 0;
  const stale = isApiError(error) && (error.code === "conflict" || error.code === "withdrawal_reversed");

  return (
    <>
      <fieldset className="flex flex-col gap-2">
        <legend className="mb-1 text-sm font-medium">{LINK_TEXTS.legend}</legend>
        <RadioGroup
          value={picked ?? ""}
          onValueChange={(value) => {
            setPicked(value);
            setNeedsChoice(false);
          }}
          aria-label={LINK_TEXTS.legend}
          className="gap-2"
        >
          {contracts.map((contract) => (
            <ChoiceOption
              key={contract.id}
              option={{
                value: contract.id,
                label: contract.id === current ? `${optionLabel(contract)} (atual)` : optionLabel(contract),
                description: optionLine(contract),
              }}
            />
          ))}
        </RadioGroup>
        {needsChoice ? (
          <p role="alert" className="text-sm text-destructive">
            {LINK_TEXTS.choose}
          </p>
        ) : null}
      </fieldset>
      {differs && chosen ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{harvestText(withdrawal.harvest_name, chosen.harvest_name)}</AlertDescription>
        </Alert>
      ) : null}
      {over > 0 ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{overText(over)}</AlertDescription>
        </Alert>
      ) : null}
      <p className="text-sm text-muted-foreground">{LINK_TEXTS.fixed}</p>
      {error ? (
        <Alert variant="destructive" role="alert">
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>
              {isApiError(error) && error.status === 403 ? LINK_TEXTS.forbidden : errorMessage(error)}
            </p>
            {stale ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => {
                  void refreshAfterLink();
                  onDone();
                }}
              >
                {LINK_TEXTS.refresh}
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} disabled={link.isPending} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <PendingButton
          type="button"
          pending={link.isPending}
          pendingLabel={LINK_TEXTS.linking}
          onClick={() => void submit()}
          className="max-sm:h-11"
        >
          {LINK_TEXTS.link}
        </PendingButton>
      </DialogFooter>
    </>
  );
}

export function PartnerContractLinkDialog({
  open,
  onOpenChange,
  withdrawalId,
  onDone,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  withdrawalId: string;
  onDone?: () => void;
}) {
  const linkable = useLinkable(open ? withdrawalId : null);
  const changing = linkable.data?.withdrawal.partner_contract != null;
  const close = () => onOpenChange(false);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{changing ? LINK_TEXTS.changeTitle : LINK_TEXTS.title}</DialogTitle>
          <DialogDescription className="wrap-anywhere">
            {linkable.data ? describe(linkable.data) : "Buscando os contratos do sócio…"}
          </DialogDescription>
        </DialogHeader>
        {linkable.isError ? (
          <>
            <Alert variant="destructive" role="alert">
              <AlertDescription className="flex flex-col items-start gap-2">
                <p>{LINK_TEXTS.loadError}</p>
                <Button type="button" variant="outline" size="sm" onClick={() => void linkable.refetch()}>
                  {LINK_TEXTS.retry}
                </Button>
              </AlertDescription>
            </Alert>
          </>
        ) : linkable.data ? (
          <LinkBody
            key={linkable.dataUpdatedAt}
            linkable={linkable.data}
            onClose={close}
            onDone={() => {
              close();
              onDone?.();
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}

export function UnlinkPartnerContractDialog({
  open,
  onOpenChange,
  withdrawalId,
  number,
  sellerName,
  version,
  onDone,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  withdrawalId: string;
  number: string;
  sellerName: string | null;
  version: number;
  onDone?: () => void;
}) {
  const unlink = useUnlinkWithdrawal();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={unlinkTitle(number)}
      description={unlinkText(sellerName)}
      confirmLabel={LINK_TEXTS.unlink}
      pendingLabel={LINK_TEXTS.unlinking}
      variant="default"
      onConfirm={async () => {
        await unlink.mutateAsync({ withdrawalId, version });
        notify.success(LINK_TEXTS.unlinked);
        onDone?.();
      }}
    />
  );
}
