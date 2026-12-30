"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import { useId, useRef, useState, type FormEvent } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PartnerCombobox, PARTNERS_NO_PERMISSION } from "@/components/shared/partner-combobox";
import { PendingButton } from "@/components/shared/pending-button";
import { ProductCombobox, PRODUCTS_NO_PERMISSION } from "@/components/shared/product-combobox";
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
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { useCan } from "@/lib/account/active-company-context";
import {
  NETWORK_ERROR_CODE,
  errorMessage,
  isApiError,
  isHandledByTheShell,
} from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { partnerKeys, type PartnerType } from "@/lib/records/partners";
import { productKeys, type Product } from "@/lib/records/products";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  useUpdateParticipantAlias,
  useUpdateProductAlias,
  participantAliasQueryOptions,
  productAliasQueryOptions,
  type ParticipantAlias,
  type ProductAlias,
} from "../api/aliases";
import { participantAliasKeys, productAliasKeys, ticketKeys } from "../api/keys";
import {
  NETWORK_TEXT,
  OWN_STOCK_LABEL,
  PARTNER_TYPE_LABELS,
  REFRESH_LABEL,
  codeName,
} from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { LinkLeftBehind } from "./link-left-behind";

export const OWN_STOCK_VALUE = "estoque-da-companhia";

export type ParticipantCode = {
  kind: "participant";
  id: string;
  name: string | null;
  external_id: string | null;
  partner_type: PartnerType;
  scale_name: string | null;
  partner_id: string | null;
  partner_name: string | null;
  own_stock: boolean;
};

export type ProductCode = {
  kind: "product";
  id: string;
  name: string | null;
  external_id: string | null;
  scale_name: string | null;
  product_id: string | null;
  product_name: string | null;
  no_stock: boolean;
};

export type LinkCode = ParticipantCode | ProductCode;

export const LINK_DESCRIPTION = "Escolha quem, no cadastro do sistema, corresponde a este código da balança.";
export const OWN_STOCK_HELP =
  "Escolha «Estoque da companhia» se este produtor é a própria companhia, como nas vendas de grão da casa.";
export const PRODUCT_HELP = "A balança pesa em quilos: só dá para escolher produtos medidos em quilos.";
export const LINK_INFO_FULL =
  "O vínculo vale para todos os tickets deste código, os de agora e os próximos. Os que esperavam este vínculo entram no estoque em cerca de 1 minuto. Os que já estão no estoque não mudam: para corrigir um, desfaça o lançamento dele e relance.";
export const LINK_INFO_SHORT = "O vínculo vale para todos os tickets deste código, os de agora e os próximos.";

export function participantCodeOf(alias: ParticipantAlias): ParticipantCode {
  return { kind: "participant", ...alias };
}

export function productCodeOf(alias: ProductAlias): ProductCode {
  return { kind: "product", ...alias };
}

export function isLinked(code: LinkCode): boolean {
  return code.kind === "participant" ? code.partner_id !== null || code.own_stock : code.product_id !== null || code.no_stock;
}

function blocksStock(code: LinkCode): boolean {
  return code.kind === "product" || code.partner_type === "producer";
}

function linkedName(code: LinkCode): string {
  if (code.kind === "participant") {
    if (code.own_stock) return OWN_STOCK_LABEL;
    return code.partner_name ?? "um parceiro removido";
  }
  return code.product_name ?? "um produto removido";
}

function movesStock(code: LinkCode): boolean {
  return blocksStock(code) || (code.kind === "participant" && code.partner_type === "customer");
}

function quoted(code: LinkCode): string {
  return code.name === null ? `do código ${code.external_id ?? ""}`.trim() : `de «${code.name}»`;
}

export function linkTitle(code: LinkCode): string {
  if (isLinked(code)) return `Trocar o vínculo ${quoted(code)}`;
  if (code.name === null) return `Vincular o código ${code.external_id ?? ""}`.trim();
  return code.kind === "product" ? `Vincular o produto «${code.name}»` : `Vincular «${code.name}»`;
}

export function changeWarning(code: LinkCode): string {
  if (code.kind === "participant" && code.own_stock) {
    return "Este código está vinculado ao estoque da companhia. Os tickets que já estão no estoque continuam com o estoque da companhia como dono.";
  }
  const name = linkedName(code);
  return code.kind === "product"
    ? `Este código está vinculado a ${name}. Os tickets que já estão no estoque continuam com o produto ${name}.`
    : `Este código está vinculado a ${name}. Os tickets que já estão no estoque continuam com ${name} como dono.`;
}

function unitNote(product: Product) {
  if (product.unit === "kilogram") return undefined;
  const unit = product.unit === "liter" ? "litros" : "unidades";
  return { disabled: true, note: `Medido em ${unit}: a balança pesa em quilos.` };
}

type Problem = { message: string; refresh: boolean };

function useUpdateCode() {
  const participant = useUpdateParticipantAlias();
  const product = useUpdateProductAlias();
  return {
    pending: participant.isPending || product.isPending,
    link: (code: LinkCode, value: string | null) =>
      code.kind === "participant"
        ? participant.mutateAsync({
            id: code.id,
            body:
              value === null
                ? { partner_id: null, own_stock: false }
                : value === OWN_STOCK_VALUE
                  ? { own_stock: true }
                  : { partner_id: value },
          })
        : product.mutateAsync({ id: code.id, body: { product_id: value } }),
  };
}

export function LinkAliasDialog({
  code,
  open,
  onOpenChange,
  onLinked,
  onCloseAutoFocus,
}: {
  code: LinkCode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onLinked?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const queryClient = useQueryClient();
  const fieldId = useId();
  const helpId = `${fieldId}-help`;
  const errorId = `${fieldId}-error`;
  const trigger = useRef<HTMLButtonElement>(null);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const update = useUpdateCode();
  const isProduct = code.kind === "product";
  const canPick = useCan(isProduct ? "product:read" : "partner:read");
  const linked = isLinked(code);
  const [value, setValue] = useState<string | null>(null);
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const pending = update.pending;

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setValue(null);
      setFieldError(null);
      setProblem(null);
    }
  }

  const changeOpen = (next: boolean) => {
    if (pending) return;
    onOpenChange(next);
  };

  const refreshLists = () =>
    Promise.all([
      queryClient.invalidateQueries({
        queryKey: isProduct ? productAliasKeys.all : participantAliasKeys.all,
      }),
      queryClient.invalidateQueries({ queryKey: ticketKeys.all }),
    ]);

  const checkCodeStillExists = async () => {
    try {
      if (isProduct) {
        await queryClient.fetchQuery({ ...productAliasQueryOptions(code.id), staleTime: 0 });
      } else {
        await queryClient.fetchQuery({ ...participantAliasQueryOptions(code.id), staleTime: 0 });
      }
    } catch (error) {
      if (isNotFound(error)) onOpenChange(false);
    }
  };

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (pending || !canPick) return;
    setProblem(null);
    if (value === null) {
      setFieldError(isProduct ? "Escolha o produto." : "Escolha o parceiro.");
      trigger.current?.focus();
      return;
    }
    setFieldError(null);
    try {
      await update.link(code, value);
      notify.success(linked ? "Vínculo trocado." : "Código vinculado.");
      onLinked?.();
      onOpenChange(false);
    } catch (error) {
      if (!isApiError(error)) {
        notify.error(errorMessage(error));
        return;
      }
      if (isHandledByTheShell(error)) return;
      if (error.code === "product_not_in_kilograms" || (error.code === "invalid" && error.field !== null)) {
        setFieldError(error.message);
        void queryClient.invalidateQueries({ queryKey: productKeys.lists() });
        trigger.current?.focus();
        return;
      }
      if (isNotFound(error)) {
        setFieldError(isProduct ? "Este produto não existe mais. Escolha outro." : "Este parceiro não existe mais. Escolha outro.");
        void queryClient.invalidateQueries({ queryKey: isProduct ? productKeys.lists() : partnerKeys.lists() });
        void refreshLists();
        void checkCodeStillExists();
        trigger.current?.focus();
        return;
      }
      if (error.code === "own_stock_not_producer" || error.code === "no_stock_with_product") {
        setProblem({ message: error.message, refresh: false });
        void refreshLists();
        return;
      }
      if (error.code === "conflict") {
        setProblem({ message: error.message, refresh: true });
        return;
      }
      if (error.code === NETWORK_ERROR_CODE) {
        setProblem({ message: NETWORK_TEXT, refresh: false });
        return;
      }
      if (error.status === 403 || error.code === "invalid") {
        setProblem({ message: error.message, refresh: false });
        return;
      }
      notify.error(error.message);
    }
  };

  const fieldLabel = isProduct ? (linked ? "Novo produto" : "Produto") : linked ? "Novo parceiro" : "Parceiro";
  const help = isProduct ? PRODUCT_HELP : code.partner_type === "producer" ? OWN_STOCK_HELP : null;
  const describedBy = fieldError ? errorId : help ? helpId : undefined;
  const pickerProps = {
    id: fieldId,
    ref: trigger,
    value,
    label: fieldLabel,
    onChange: (next: string | null) => {
      setValue(next);
      setFieldError(null);
    },
    "aria-invalid": fieldError ? true : undefined,
    "aria-describedby": describedBy,
    "aria-required": true,
  } as const;

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        showCloseButton={!pending}
        className="sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          if (!trigger.current) return;
          event.preventDefault();
          trigger.current.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <form noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-6">
          <DialogHeader>
            <DialogTitle>{linkTitle(code)}</DialogTitle>
            <DialogDescription>{LINK_DESCRIPTION}</DialogDescription>
          </DialogHeader>
          <LabeledValueList>
            <LabeledValue
              label="Na balança"
              value={
                <span className={code.name === null ? "text-muted-foreground" : undefined}>
                  {codeName(code.name, code.external_id)}
                </span>
              }
            />
            <LabeledValue label="Código" value={code.external_id} />
            {code.kind === "participant" ? (
              <LabeledValue label="Papel" value={PARTNER_TYPE_LABELS[code.partner_type]} />
            ) : null}
            <LabeledValue label="Balança" value={code.scale_name} />
            {linked ? <LabeledValue label="Vinculado a" value={linkedName(code)} /> : null}
          </LabeledValueList>
          {linked ? (
            <Alert variant="warning" role="status">
              <TriangleAlert aria-hidden="true" />
              <AlertDescription>{changeWarning(code)}</AlertDescription>
            </Alert>
          ) : null}
          {open && linked && movesStock(code) && !(code.kind === "product" && code.no_stock) ? (
            <LinkLeftBehind
              kind={code.kind}
              aliasId={code.id}
              keeps={code.kind === "participant" && code.own_stock ? "o estoque da companhia" : linkedName(code)}
            />
          ) : null}
          {problem ? (
            <Alert variant="destructive" role="alert">
              <CircleAlert aria-hidden="true" />
              <AlertDescription className="flex flex-col items-start gap-3">
                <p>{problem.message}</p>
                {problem.refresh ? (
                  <Button
                    type="button"
                    variant="outline"
                    className="text-foreground"
                    onClick={() => {
                      void refreshLists();
                      onOpenChange(false);
                    }}
                  >
                    {REFRESH_LABEL}
                  </Button>
                ) : null}
              </AlertDescription>
            </Alert>
          ) : null}
          {!canPick ? (
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription>{isProduct ? PRODUCTS_NO_PERMISSION : PARTNERS_NO_PERMISSION}</AlertDescription>
            </Alert>
          ) : null}
          <fieldset disabled={pending} className="flex flex-col gap-4">
            <Field data-invalid={fieldError ? true : undefined}>
              <FieldLabel htmlFor={fieldId}>{fieldLabel}</FieldLabel>
              {isProduct ? (
                <ProductCombobox {...pickerProps} optionState={unitNote} createInNewTab />
              ) : (
                <PartnerCombobox
                  {...pickerProps}
                  createInNewTab
                  leadingOptions={
                    code.partner_type === "producer" ? [{ value: OWN_STOCK_VALUE, label: OWN_STOCK_LABEL }] : []
                  }
                />
              )}
              {fieldError ? (
                <FieldErrorMessage id={errorId} message={fieldError} />
              ) : help && canPick ? (
                <FieldDescription id={helpId}>{help}</FieldDescription>
              ) : null}
            </Field>
          </fieldset>
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>{blocksStock(code) ? LINK_INFO_FULL : LINK_INFO_SHORT}</AlertDescription>
          </Alert>
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
            >
              Cancelar
            </Button>
            <PendingButton
              type="submit"
              pending={pending}
              pendingLabel={linked ? "Trocando…" : "Vinculando…"}
              disabled={!canPick}
            >
              {linked ? "Trocar vínculo" : "Vincular"}
            </PendingButton>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

export function unlinkText(code: LinkCode): string {
  if (blocksStock(code)) {
    return "Os próximos tickets com este código esperam um novo vínculo para entrar no estoque. Os tickets que já estão no estoque não mudam.";
  }
  return `Os tickets deste código deixam de aparecer quando você filtra por ${linkedName(code)}.`;
}

export function unlinkTitle(code: LinkCode): string {
  return code.name === null
    ? `Desfazer o vínculo do código ${code.external_id ?? ""}?`
    : `Desfazer o vínculo de «${code.name}»?`;
}

export function UnlinkAliasDialog({
  code,
  open,
  onOpenChange,
  onUnlinked,
  onCloseAutoFocus,
}: {
  code: LinkCode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onUnlinked?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const update = useUpdateCode();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={unlinkTitle(code)}
      description={unlinkText(code)}
      confirmLabel="Desfazer vínculo"
      pendingLabel="Desfazendo…"
      codes={["conflict"]}
      onConfirm={async () => {
        await update.link(code, null);
        notify.success("Vínculo desfeito.");
        onUnlinked?.();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export const NO_STOCK_LABEL = "Não vai ao estoque";
export const NO_STOCK_MARK_TEXT =
  "Os tickets deste código que esperam vínculo passam a «Fora do estoque», sem alerta, e ficam de fora do total de sacas; o peso líquido deles é mantido. Os próximos tickets chegam assim também. Os que já foram lançados no estoque não mudam.";
export const NO_STOCK_UNMARK_TEXT =
  "Os próximos tickets deste código voltam a esperar um vínculo. Os que já ficaram «Fora do estoque» continuam como estão.";

function noStockTitle(code: LinkCode, verb: string): string {
  return code.name === null
    ? `${verb} o código ${code.external_id ?? ""} como «não vai ao estoque»?`.replace("  ", " ")
    : `${verb} «${code.name}» como «não vai ao estoque»?`;
}

export function markNoStockTitle(code: LinkCode): string {
  return noStockTitle(code, "Marcar");
}

export function unmarkNoStockTitle(code: LinkCode): string {
  return code.name === null
    ? `Desmarcar o código ${code.external_id ?? ""} de «não vai ao estoque»?`
    : `Desmarcar «${code.name}» de «não vai ao estoque»?`;
}

export function NoStockDialog({
  code,
  mark,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  code: ProductCode;
  mark: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const update = useUpdateProductAlias();
  const queryClient = useQueryClient();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={mark ? markNoStockTitle(code) : unmarkNoStockTitle(code)}
      description={mark ? NO_STOCK_MARK_TEXT : NO_STOCK_UNMARK_TEXT}
      confirmLabel={mark ? "Marcar" : "Desmarcar"}
      pendingLabel={mark ? "Marcando…" : "Desmarcando…"}
      variant="default"
      codes={["conflict", "no_stock_with_product"]}
      onError={(error) => {
        if (isApiError(error) && error.code === "no_stock_with_product") {
          void queryClient.invalidateQueries({ queryKey: productAliasKeys.all });
        }
      }}
      onConfirm={async () => {
        await update.mutateAsync({ id: code.id, body: { no_stock: mark } });
        notify.success(mark ? "Código marcado como não vai ao estoque." : "Marca «não vai ao estoque» removida.");
        onDone?.();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
