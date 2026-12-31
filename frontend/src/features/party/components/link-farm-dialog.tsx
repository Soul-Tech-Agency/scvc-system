"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { queryOptions, useQuery, useQueryClient } from "@tanstack/react-query";
import { Tractor } from "lucide-react";
import { useCallback, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL, CLOSE_LABEL } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PICKER_PAGE_SIZE } from "@/components/shared/record-combobox";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCompanies, type Company } from "@/lib/account/queries";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { documentTypeLabel, formatDocument } from "@/lib/formatters";
import { onlyDigits } from "@/lib/masks";
import { notify } from "@/lib/notify";
import { fetchPartners, partnerKeys, type Partner, type PartnerPage } from "@/lib/records/partners";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRegisterCompanyLink } from "../api/company-links";
import {
  companyLinkSchema,
  type CompanyLinkInput,
  type CompanyLinkValues,
} from "../schemas/company-link-schema";

export const LINK_FARM_LABEL = "Vincular fazenda";
export const FARM_SEES = [
  "A fazenda vinculada vê o próprio grão nesta cerealista: o saldo, os tickets de entrada e as saídas (dia, produto, peso e número do ticket).",
  "Nada de outro produtor, nem comprador ou preço.",
] as const;
export const FARM_KEEPS =
  "Quando a fazenda escolhe um ticket numa colheita, o número, o dia e os pesos ficam lá, para quem vê as colheitas dela.";
export const LINK_FARM_TEXTS = {
  description: "Escolha uma fazenda da qual você é membro e o cadastro dela nesta cerealista.",
  farm: "Fazenda",
  partner: "Cadastro da fazenda nesta cerealista",
  alreadyLinked: "Já vinculada",
  allLinked: "Todas as suas fazendas já estão vinculadas a esta cerealista.",
  farmFirst: "Escolha a fazenda primeiro.",
  partnerHelp: "Precisa ter o mesmo CPF ou CNPJ da fazenda.",
  createPartner: "Cadastrar parceiro",
  pending: "Vinculando…",
  done: "Fazenda vinculada.",
  noFarmsTitle: "Você não é membro de nenhuma fazenda.",
  noFarmsText: "Para vincular, o dono da fazenda precisa adicionar você como membro dela.",
  forbidden: "Só o dono da cerealista que também é membro da fazenda pode vincular.",
  partnerGone: "Este cadastro não existe mais. Escolha outro.",
} as const;

export function noPartnerText(document: string): string {
  return `Nenhum cadastro desta cerealista tem o CPF ou CNPJ ${formatDocument(document)}. Cadastre a fazenda como parceiro antes.`;
}

export function foundByDocumentText(name: string): string {
  return `Cadastro encontrado pelo documento: ${name}.`;
}

const API_ERRORS: ApiErrorOptions<CompanyLinkInput> = {
  codes: {
    forbidden: "alert",
    invalid_company_kind: "alert",
    company_link_exists: "farm_company_id",
    link_partner_not_company: "partner_id",
    not_found: "partner_id",
  },
};

const SPEC_MESSAGES: Partial<Record<number, string>> = {
  403: LINK_FARM_TEXTS.forbidden,
  404: LINK_FARM_TEXTS.partnerGone,
};

function withSpecMessage(error: unknown): unknown {
  if (!isApiError(error)) return error;
  const message = SPEC_MESSAGES[error.status];
  return message ? new ApiError({ status: error.status, code: error.code, message }) : error;
}

function farmLabel(farm: Company): string {
  return `${farm.name} · ${documentTypeLabel(farm.document)} ${formatDocument(farm.document)}`;
}

function partnerMatchesOptions(companyId: string, document: string) {
  const params = { per_page: PICKER_PAGE_SIZE, search: onlyDigits(document) };
  const scope = { companyId };
  return queryOptions({
    queryKey: partnerKeys.list(params, scope),
    queryFn: ({ signal }) => fetchPartners(params, { ...scope, signal }),
  });
}

export function matchingPartners(page: PartnerPage, document: string): Partner[] {
  const digits = onlyDigits(document);
  return page.data.filter((partner) => partner.document !== null && onlyDigits(partner.document) === digits);
}

function LinkFarmForm({
  companyId,
  farms,
  linkedFarmIds,
  defaultFarm,
  defaultMatches,
  onCancel,
  onLinked,
}: {
  companyId: string;
  farms: Company[];
  linkedFarmIds: ReadonlySet<string>;
  defaultFarm: Company | null;
  defaultMatches: Partner[] | null;
  onCancel: () => void;
  onLinked: (linkId: string) => void;
}) {
  const register = useRegisterCompanyLink(companyId);
  const queryClient = useQueryClient();
  const form = useForm<CompanyLinkInput, unknown, CompanyLinkValues>({
    resolver: zodResolver(companyLinkSchema),
    defaultValues: {
      farm_company_id: defaultFarm?.id ?? null,
      partner_id: defaultMatches?.length === 1 ? (defaultMatches[0]?.id ?? null) : null,
    },
  });
  const farmId = useWatch({ control: form.control, name: "farm_company_id" });
  const farm = farms.find((candidate) => candidate.id === farmId) ?? null;
  const [matches, setMatches] = useState<Partner[] | null>(defaultMatches);
  const [found, setFound] = useState(
    defaultMatches?.length === 1 && defaultMatches[0] ? foundByDocumentText(defaultMatches[0].name) : "",
  );

  const handleFarmChange = async (next: string) => {
    form.setValue("partner_id", null);
    setMatches(null);
    setFound("");
    const chosen = farms.find((candidate) => candidate.id === next);
    if (!chosen) return;
    const options = partnerMatchesOptions(companyId, chosen.document);
    const page = await queryClient.fetchQuery(options).catch(() => null);
    if (!page || form.getValues("farm_company_id") !== next) return;
    const partners = matchingPartners(page, chosen.document);
    setMatches(partners);
    const only = partners.length === 1 ? partners[0] : undefined;
    if (only && form.getValues("partner_id") === null) {
      form.setValue("partner_id", only.id, { shouldValidate: form.formState.isSubmitted });
      setFound(foundByDocumentText(only.name));
    }
  };

  const onSubmit = async (values: CompanyLinkValues) => {
    let link;
    try {
      link = await register.mutateAsync(values);
    } catch (error) {
      throw withSpecMessage(error);
    }
    notify.success(LINK_FARM_TEXTS.done);
    onLinked(link.id);
  };

  const partnerHelp = !farm ? (
    LINK_FARM_TEXTS.farmFirst
  ) : matches && matches.length === 0 ? (
    <>
      {noPartnerText(farm.document)}{" "}
      <TextLink href="/parceiros/novo">{LINK_FARM_TEXTS.createPartner}</TextLink>
    </>
  ) : (
    LINK_FARM_TEXTS.partnerHelp
  );

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="farm_company_id"
        label={LINK_FARM_TEXTS.farm}
        description={farms.every((candidate) => linkedFarmIds.has(candidate.id)) ? LINK_FARM_TEXTS.allLinked : undefined}
        render={({ field, controlProps }) => (
          <Select
            value={field.value ?? ""}
            onValueChange={(next) => {
              field.onChange(next);
              void handleFarmChange(next);
            }}
          >
            <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="w-full max-md:h-11">
              <SelectValue />
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {farms.map((candidate) => {
                const linked = linkedFarmIds.has(candidate.id);
                return (
                  <SelectItem key={candidate.id} value={candidate.id} disabled={linked}>
                    <span className="flex flex-col items-start">
                      <span>{farmLabel(candidate)}</span>
                      {linked ? (
                        <span className="text-muted-foreground">{LINK_FARM_TEXTS.alreadyLinked}</span>
                      ) : null}
                    </span>
                  </SelectItem>
                );
              })}
            </SelectContent>
          </Select>
        )}
      />
      <FormField
        control={form.control}
        name="partner_id"
        label={LINK_FARM_TEXTS.partner}
        description={partnerHelp}
        render={({ field, controlProps }) => (
          <PartnerCombobox
            key={farm?.id ?? "none"}
            {...controlProps}
            ref={field.ref}
            companyId={companyId}
            value={field.value}
            initialSearch={farm ? onlyDigits(farm.document) : undefined}
            disabled={!farm}
            onChange={(next) => {
              field.onChange(next);
              setFound("");
            }}
            onBlur={field.onBlur}
          />
        )}
      />
      <p role="status" aria-live="polite" className="sr-only">
        {found}
      </p>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={LINK_FARM_TEXTS.pending}>
          {LINK_FARM_LABEL}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function LinkFarmBody({
  companyId,
  linkedFarmIds,
  onCancel,
  onLinked,
}: {
  companyId: string;
  linkedFarmIds: ReadonlySet<string>;
  onCancel: () => void;
  onLinked: (linkId: string) => void;
}) {
  const companies = useCompanies();
  const farms = (companies.data ?? []).filter((company) => company.kind === "farm" && !company.deleted_at);
  const open = farms.filter((farm) => !linkedFarmIds.has(farm.id));
  const defaultFarm = open.length === 1 ? (open[0] ?? null) : null;
  const defaultMatches = useQuery({
    ...partnerMatchesOptions(companyId, defaultFarm?.document ?? ""),
    enabled: defaultFarm !== null,
  });

  if (companies.isPending || (defaultFarm && defaultMatches.isPending)) {
    return (
      <div role="status" aria-busy="true" className="flex flex-col gap-3">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-10" />
        <Skeleton className="h-10" />
      </div>
    );
  }
  if (companies.isLoadingError) {
    return <ErrorAlert message={errorMessage(companies.error)} onRetry={() => void companies.refetch()} />;
  }

  if (farms.length === 0) {
    return (
      <>
        <EmptyState
          icon={Tractor}
          headingLevel={3}
          title={LINK_FARM_TEXTS.noFarmsTitle}
          description={LINK_FARM_TEXTS.noFarmsText}
          className="p-0 md:p-0"
        />
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onCancel}>
            {CLOSE_LABEL}
          </Button>
        </DialogFooter>
      </>
    );
  }

  return (
    <LinkFarmForm
      companyId={companyId}
      farms={farms}
      linkedFarmIds={linkedFarmIds}
      defaultFarm={defaultFarm}
      defaultMatches={
        defaultFarm && defaultMatches.data ? matchingPartners(defaultMatches.data, defaultFarm.document) : null
      }
      onCancel={onCancel}
      onLinked={onLinked}
    />
  );
}

export function LinkFarmDialog({
  companyId,
  linkedFarmIds,
  open,
  onOpenChange,
  onLinked,
}: {
  companyId: string;
  linkedFarmIds: ReadonlySet<string>;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onLinked: (linkId: string) => void;
}) {
  const linked = useRef<string | null>(null);
  const returnFocus = useReturnFocus(
    useCallback(
      (event: Event) => {
        if (!linked.current) return;
        event.preventDefault();
        onLinked(linked.current);
      },
      [onLinked],
    ),
  );

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        onOpenAutoFocus={() => {
          linked.current = null;
          returnFocus.onOpenAutoFocus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{LINK_FARM_LABEL}</DialogTitle>
          <DialogDescription asChild>
            <div className="flex flex-col gap-1">
              <p>{LINK_FARM_TEXTS.description}</p>
              <p>{[...FARM_SEES, FARM_KEEPS].join(" ")}</p>
            </div>
          </DialogDescription>
        </DialogHeader>
        <LinkFarmBody
          companyId={companyId}
          linkedFarmIds={linkedFarmIds}
          onCancel={() => onOpenChange(false)}
          onLinked={(linkId) => {
            linked.current = linkId;
            onOpenChange(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}
