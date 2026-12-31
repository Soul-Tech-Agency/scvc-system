"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import Link from "next/link";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useForm, useWatch, type Resolver } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { QuantityInput } from "@/components/shared/quantity-input";
import { SubmitButton } from "@/components/shared/submit-button";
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
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { harvestText } from "@/lib/records/harvests";
import { useInitialFocus } from "@/lib/use-initial-focus";
import { useReturnFocus } from "@/lib/use-return-focus";
import { cn } from "@/lib/utils";

import {
  useContractLinks,
  useRegisterContractLink,
  useUpdateContractLink,
  type ContractLink,
} from "../api/contract-links";
import { useContractCandidates, type Contract } from "../api/contracts";
import { contractKeys, contractLinkKeys } from "../api/keys";
import { CONTRACT_KIND_TEXTS, contractWithPartner, kindOfContract, otherKind, type ContractKind } from "../lib/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { newContractPath } from "../lib/paths";
import { usePoliteText } from "../lib/use-polite-text";
import {
  contractLinkFormSchema,
  type ContractLinkFormInput,
  type ContractLinkFormValues,
} from "../schemas/contract-link-schema";
import { QUANTITY_UNITS } from "../schemas/contract-schema";
import { MARGIN_TEXTS, SackAbbr, leftOfText, sacks } from "./contract-parts";
import { CONTRACT_SELECT_TEXTS, ContractSelect, selectableContracts } from "./contract-select";
import { RefreshAlert } from "./detail-parts";
import { LINK_CLASS } from "@/components/shared/text-link";
import { smallerOf, valueOf } from "@/lib/grain-value";

export const LINK_TEXTS = {
  quantity: "Quantidade ligada",
  useMax: "Usar o máximo",
  create: "Ligar contratos",
  creating: "Ligando…",
  edit: "Salvar",
  editing: "Salvando…",
  editTitle: "Alterar a quantidade da ligação",
  linked: "Contratos ligados.",
  saved: "Alterações salvas.",
  planning: "A ligação é só de planejamento: não muda estoque, compras, vendas nem contas.",
  waitingPrice: "A margem aparece quando os dois lados tiverem preço.",
  seeLinks: "Ver ligações",
};

export type LinkSource = Pick<
  Contract,
  | "id"
  | "kind"
  | "number"
  | "partner_name"
  | "product_id"
  | "product_name"
  | "harvest_id"
  | "harvest_name"
  | "quantity"
  | "uncovered"
  | "pricing"
  | "price_per_sack"
>;

type Priced = { pricing: string; price: number | null };
function freeOf(uncovered: number | null, ownQuantity: number): number | null {
  return uncovered === null ? null : uncovered + ownQuantity;
}

type Side = Priced & { name: string | null; free: number | null };

const API_ERRORS: ApiErrorOptions<ContractLinkFormInput> = {
  codes: {
    link_exceeds_contract: "quantity",
    contracts_not_linkable: "none",
    contract_link_exists: "none",
    conflict: "none",
    not_found: "none",
    network: "alert",
  },
  fields: {
    quantity: "quantity",
    purchase_contract_id: "contract",
    sale_contract_id: "contract",
  },
};

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

export function linkDialogTitle(kind: ContractKind): string {
  return `Ligar a contrato de ${CONTRACT_KIND_TEXTS[otherKind(kind)].word}`;
}

export function linkDescription(contract: Pick<Contract, "kind" | "number" | "partner_name" | "harvest_name">): string {
  return [contractWithPartner(contract), contract.harvest_name].filter(Boolean).join(" · ");
}

function shortName(contract: { number: string | null; partner_name: string | null }): string {
  const partner = contract.partner_name ?? REMOVED_PARTNER_LABEL;
  return contract.number ? `${contract.number} · ${partner}` : partner;
}

export function noCandidateText(contract: Pick<Contract, "product_name" | "harvest_name">): string {
  const product = contract.product_name ? `de ${contract.product_name}` : "deste produto";
  const harvest = contract.harvest_name ? `na ${harvestText(contract.harvest_name)}` : "nesta safra";
  return `Nenhum contrato aberto ${product} ${harvest} com quantidade livre.`;
}

export function marginPreview(
  kind: ContractKind,
  here: Priced,
  there: Priced,
  quantity: number | null,
): { text: string; negative: boolean } {
  if (here.pricing !== "fixed" || there.pricing !== "fixed" || here.price === null || there.price === null) {
    return { text: LINK_TEXTS.waitingPrice, negative: false };
  }
  const sale = kind === "sale" ? here.price : there.price;
  const purchase = kind === "sale" ? there.price : here.price;
  const difference = sale - purchase;
  const perSack = `${MARGIN_TEXTS.label} prevista: ${formatMoney(difference)} por saca`;
  if (quantity === null || quantity <= 0) return { text: `${perSack}.`, negative: difference < 0 };
  return { text: `${perSack}, ${formatMoney(valueOf(quantity, difference))} no total.`, negative: difference < 0 };
}

function MarginLine({ preview }: { preview: { text: string; negative: boolean } | null }) {
  const polite = usePoliteText(preview?.text ?? "");
  return (
    <Alert variant="info">
      <Info aria-hidden="true" />
      <AlertDescription className="text-sm">
        {preview ? <p className={cn("tabular-nums", preview.negative && "text-destructive")}>{preview.text}</p> : null}
        <p>{MARGIN_TEXTS.help}</p>
        <p>{LINK_TEXTS.planning}</p>
        <span role="status" className="sr-only">
          {polite}
        </span>
      </AlertDescription>
    </Alert>
  );
}

type Blocking = { message: string; action: "refresh" | "links" };

type Mutations = {
  register: ReturnType<typeof useRegisterContractLink>;
  update: ReturnType<typeof useUpdateContractLink>;
};

function LinkForm({
  contract,
  link,
  mutations,
  onDone,
  onCancel,
  onShowLinks,
}: {
  contract: LinkSource;
  link: ContractLink | null;
  mutations: Mutations;
  onDone: () => void;
  onCancel: () => void;
  onShowLinks: () => void;
}) {
  const queryClient = useQueryClient();
  const kind = kindOfContract(contract.kind);
  const other = otherKind(kind);
  const otherWord = CONTRACT_KIND_TEXTS[other].word;
  const canReadContracts = useCan("contract:read");
  const canCreateContracts = useCan("contract:create");
  const creating = link === null;
  const links = useContractLinks(contract, { enabled: creating });
  const candidates = useContractCandidates(
    { kind: other, productId: contract.product_id, harvestId: contract.harvest_id },
    { enabled: creating && canReadContracts },
  );
  const linkedIds = new Set(
    (links.data?.data ?? []).map((each) => (kind === "sale" ? each.purchase_contract_id : each.sale_contract_id)),
  );
  const include = (candidate: Contract) =>
    (candidate.uncovered ?? 0) > 0 &&
    candidate.id !== contract.id &&
    candidate.product_id === contract.product_id &&
    candidate.harvest_id === contract.harvest_id &&
    !linkedIds.has(candidate.id);
  const options = selectableContracts(candidates.data?.data, include);
  const loadingCandidates = creating && canReadContracts && (candidates.isPending || links.isPending);
  const onlyOne = creating && !loadingCandidates && options.length === 1 ? (options[0] ?? null) : null;
  const noCandidate = creating && canReadContracts && !loadingCandidates && !candidates.isError && options.length === 0;
  const linkedOther = link ? (kind === "sale" ? link.purchase_contract : link.sale_contract) : null;
  const ownQuantity = link?.quantity ?? 0;
  const freeHere = freeOf(contract.uncovered, ownQuantity);

  const schemaRef = useRef(contractLinkFormSchema({ freeHere, freeThere: null }));
  const resolver: Resolver<ContractLinkFormInput, unknown, ContractLinkFormValues> = (values, context, options) =>
    zodResolver(schemaRef.current)(values, context, options);
  const form = useForm<ContractLinkFormInput, unknown, ContractLinkFormValues>({
    resolver,
    mode: "onTouched",
    defaultValues: { contract: linkedOther?.id ?? null, quantity: link?.quantity ?? null, unit: "sc" },
  });
  const values = useWatch({ control: form.control });
  const chosenId = values.contract ?? null;
  const chosen = chosenId ? (options.find((each) => each.id === chosenId) ?? null) : null;
  const there: Side | null = linkedOther
    ? {
        name: linkedOther.partner_name,
        free: freeOf(linkedOther.uncovered, ownQuantity),
        pricing: linkedOther.pricing,
        price: linkedOther.price_per_sack,
      }
    : chosen
      ? { name: chosen.partner_name, free: chosen.uncovered, pricing: chosen.pricing, price: chosen.price_per_sack }
      : null;
  const freeThere = there?.free ?? null;
  const maximum = freeHere === null || freeThere === null ? freeHere : smallerOf(freeHere, freeThere);
  const typed = useRef(link !== null);
  const preset = useRef(false);
  const [blocking, setBlocking] = useState<Blocking | null>(null);
  const quantity = typeof values.quantity === "number" ? values.quantity : null;
  const preview = there
    ? marginPreview(kind, { pricing: contract.pricing, price: contract.price_per_sack }, there, quantity)
    : null;
  const blocked = creating && (!canReadContracts || noCandidate);

  useEffect(() => {
    schemaRef.current = contractLinkFormSchema({ freeHere, freeThere });
  }, [freeHere, freeThere]);

  useEffect(() => {
    if (preset.current || !onlyOne || form.getValues("contract") !== null) return;
    preset.current = true;
    form.setValue("contract", onlyOne.id);
  }, [onlyOne, form]);

  useEffect(() => {
    if (typed.current || freeHere === null || freeThere === null) return;
    form.setValue("quantity", smallerOf(freeHere, freeThere));
  }, [freeHere, freeThere, chosenId, form]);

  useInitialFocus(!loadingCandidates, () => form.setFocus(link || onlyOne ? "quantity" : "contract"));

  const refreshCandidates = async () => {
    setBlocking(null);
    await Promise.all([
      queryClient.invalidateQueries({ queryKey: contractKeys.all }),
      queryClient.invalidateQueries({ queryKey: contractLinkKeys.all }),
    ]);
  };

  const onSubmit = async (valid: ContractLinkFormValues) => {
    setBlocking(null);
    try {
      if (link) {
        if (valid.quantity !== link.quantity) {
          await mutations.update.mutateAsync({ id: link.id, quantity: valid.quantity });
        }
      } else {
        await mutations.register.mutateAsync({
          sale_contract_id: kind === "sale" ? contract.id : valid.contract,
          purchase_contract_id: kind === "sale" ? valid.contract : contract.id,
          quantity: valid.quantity,
        });
      }
    } catch (error) {
      if (isApiError(error)) {
        if (error.code === "link_exceeds_contract") void refreshCandidates();
        if (error.code === "contract_link_exists") setBlocking({ message: error.message, action: "links" });
        if (error.code === "contracts_not_linkable" || error.code === "conflict" || error.status === 404) {
          setBlocking({ message: error.message, action: "refresh" });
        }
      }
      throw error;
    }
    notify.success(link ? LINK_TEXTS.saved : LINK_TEXTS.linked);
    onDone();
  };

  let contractField;
  if (link && linkedOther) {
    const otherName = shortName(linkedOther);
    const ownName = shortName(contract);
    contractField = (
      <LabeledValueList>
        <LabeledValue label="Contrato de venda" value={kind === "sale" ? ownName : otherName} />
        <LabeledValue label="Contrato de compra" value={kind === "purchase" ? ownName : otherName} />
      </LabeledValueList>
    );
  } else if (loadingCandidates) {
    contractField = (
      <div role="status" aria-busy="true" className="flex flex-col gap-2">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-4 w-40" />
        {Array.from({ length: 3 }, (_, index) => (
          <Skeleton key={index} data-testid="picker-skeleton" className="h-8" />
        ))}
      </div>
    );
  } else if (noCandidate) {
    contractField = (
      <div className="flex flex-col items-start gap-1">
        <p className="text-sm font-medium">{`Contrato de ${otherWord}`}</p>
        <p className="text-sm text-muted-foreground wrap-anywhere">{noCandidateText(contract)}</p>
        {canCreateContracts ? (
          <Link
            href={newContractPath({ kind: other, product: contract.product_id, harvest: contract.harvest_id })}
            className={cn(LINK_CLASS, "max-md:inline-flex max-md:min-h-11 max-md:items-center")}
          >
            {CONTRACT_SELECT_TEXTS.create}
          </Link>
        ) : null}
      </div>
    );
  } else {
    contractField = (
      <FormField
        control={form.control}
        name="contract"
        label={`Contrato de ${otherWord}`}
        note={there ? <span className="tabular-nums">{`Livre no contrato de ${otherWord}: ${sacks(there.free)}.`}</span> : undefined}
        render={({ field, controlProps }) => (
          <ContractSelect
            {...controlProps}
            ref={field.ref}
            kind={other}
            productId={contract.product_id}
            harvestId={contract.harvest_id}
            include={include}
            value={field.value}
            onChange={(next) => {
              typed.current = false;
              field.onChange(next);
            }}
            onBlur={field.onBlur}
          />
        )}
      />
    );
  }

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {blocking ? (
        <RefreshAlert
          message={blocking.message}
          actionLabel={blocking.action === "links" ? LINK_TEXTS.seeLinks : undefined}
          onRefresh={blocking.action === "links" ? onShowLinks : () => void refreshCandidates()}
        />
      ) : null}
      {contractField}
      <FormField
        control={form.control}
        name="quantity"
        label={LINK_TEXTS.quantity}
        errorHint={(type) => (type === "link_exceeds_contract" ? `Livre: ${sacks(maximum)}.` : null)}
        note={
          maximum === null ? undefined : (
            <Button
              type="button"
              variant="link"
              className="h-auto p-0 max-md:min-h-11"
              aria-label={`${LINK_TEXTS.useMax}: ${sacks(maximum)}`}
              onClick={() => {
                typed.current = true;
                form.setValue("quantity", maximum, { shouldValidate: form.formState.isSubmitted });
              }}
            >
              {LINK_TEXTS.useMax}
            </Button>
          )
        }
        render={({ field, controlProps }) => (
          <QuantityInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={(next) => {
              typed.current = true;
              field.onChange(next);
            }}
            onBlur={field.onBlur}
            unit={values.unit ?? "sc"}
            units={QUANTITY_UNITS}
            onUnitChange={(unit) => form.setValue("unit", unit === "kg" ? "kg" : "sc")}
          />
        )}
      />
      <MarginLine preview={preview} />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={link ? LINK_TEXTS.editing : LINK_TEXTS.creating} disabled={blocked}>
          {link ? LINK_TEXTS.edit : LINK_TEXTS.create}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export type ContractLinkDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contract: LinkSource | null;
  link?: ContractLink | null;
  onSaved?: () => void;
  onShowLinks?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function ContractLinkDialog({
  open,
  onOpenChange,
  contract,
  link = null,
  onSaved,
  onShowLinks,
  onCloseAutoFocus,
}: ContractLinkDialogProps) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const register = useRegisterContractLink();
  const update = useUpdateContractLink();
  const pending = register.isPending || update.isPending;
  const [opening, setOpening] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpening((count) => count + 1);
  }

  const kind = contract ? kindOfContract(contract.kind) : "sale";

  return (
    <Dialog
      open={open && contract !== null}
      onOpenChange={(next) => {
        if (pending && !next) return;
        onOpenChange(next);
      }}
    >
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
        onSubmit={stopOuterSubmit}
      >
        {contract ? (
          <>
            <DialogHeader>
              <DialogTitle>{link ? LINK_TEXTS.editTitle : linkDialogTitle(kind)}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{linkDescription(contract)}</DialogDescription>
              <p className="text-sm tabular-nums">
                <SackAbbr
                  text={`Livre neste contrato: ${leftOfText(freeOf(contract.uncovered, link?.quantity ?? 0), contract.quantity)}.`}
                />
              </p>
            </DialogHeader>
            <LinkForm
              key={`${contract.id}-${link?.id ?? "new"}-${opening}`}
              contract={contract}
              link={link}
              mutations={{ register, update }}
              onDone={() => {
                onOpenChange(false);
                onSaved?.();
              }}
              onCancel={() => onOpenChange(false)}
              onShowLinks={() => {
                onOpenChange(false);
                onShowLinks?.();
              }}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
