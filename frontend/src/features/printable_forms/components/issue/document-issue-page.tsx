"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, FilePen, FileSearch, FileText, Info, TriangleAlert, X } from "lucide-react";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { useForm, useWatch, type FieldValues } from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PendingButton } from "@/components/shared/pending-button";
import { StatusBadge } from "@/components/shared/status-badge";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";
import { fetchPartners } from "@/lib/records/partners";
import { useMediaQuery } from "@/lib/use-media-query";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { ISSUE_DOCUMENT_PATH, fetchContractPicks, fetchIssuePreview, useIsContractByValue, useIssueDocument } from "../../api/issued";
import { formsKeys } from "../../api/keys";
import { reactivateTemplate, useTemplate, useTemplateAction, useCatalog, useLimits } from "../../api/templates";
import type { DocumentDefinition, DocumentLimits, FreeField, PartnerRole, Template } from "../../api/types";
import { CONTRACTS_PATH, ISSUED_PATH, PARTNERS_PATH, TEMPLATES_PATH, contractHref, editorHref, fillHref, issuedHref, partnerHref, uuidOrNull } from "../../lib/paths";
import { TEXTS } from "../../lib/texts";
import { fieldError, issueDefaults, issueSchema, toFreeValues, type IssueValues } from "../../schemas/issue-form";
import { PagesPreview } from "@/components/shared/pages-preview";
import { detailsOf, usePreviewQuery } from "../preview/use-preview-query";
import { ContractCombobox } from "./contract-combobox";
import { counterText } from "./free-field-input";
import { FreeFieldInput } from "./free-field-input";
import { useLeaveGuard } from "../use-leave-guard";
import { ChooseRecordFirst, MissingDataAlert, NoRecordPermission } from "./issue-states";

export const ISSUE_PAGE_TEXTS = {
  pageTitle: (name: string) => `Emitir documento: ${name}`,
  version: (n: number) => `Versão ${n} · Nº ____ (o número sai ao emitir)`,
  contract: "Contrato",
  chooseContract: "Escolha o contrato",
  chooseRole: (role: string) => `Escolha o ${role.toLowerCase()}`,
  chooseContractError: "Escolha o contrato.",
  chooseRoleError: (role: string) => `Escolha o ${role.toLowerCase()}.`,
  contractUnavailable: "Este contrato não está mais disponível. Escolha outro.",
  freeFields: "Dados para preencher",
  required: " (obrigatório)",
  nothing: "Este documento não precisa de dados. Confira a prévia e emita.",
  previewInfo: "A prévia usa os dados de agora. Ao emitir, eles ficam gravados no documento.",
  close: "Fechar",
  pagesFirst: (noun: string) => `Escolha o ${noun.toLowerCase()} para ver as páginas.`,
  tooLong: "O documento passa de 10 páginas. Encurte os campos livres ou o texto do modelo.",
  tooLongShort: "O documento passa de 10 páginas.",
  alt: (page: number, total: number) => `Prévia da página ${page} de ${total} com os dados escolhidos`,
  issue: "Emitir",
  issuing: "Emitindo…",
  issued: (number: string) => `Documento ${number} emitido.`,
  fix: (n: number) => (n === 1 ? "Corrija 1 campo para emitir." : `Corrija ${n} campos para emitir.`),
  blanks: (n: number) => (n === 1 ? "1 dado em branco no cadastro." : `${n} dados em branco no cadastro.`),
  see: "Ver",
  byValue: "Este contrato é por valor. A quantidade de sacas vai sair como “—”.",
  invalid: "Corrija os campos marcados.",
  versionChanged: "O modelo foi atualizado. Confira a prévia e emita de novo.",
  dropped: (fields: string) => `Mudaram no modelo e não foram mantidos: ${fields}.`,
  tabData: "Dados",
  tabPreview: "Prévia",
  notPublishedTitle: "Este modelo ainda não foi publicado",
  notPublishedText: "Só dá para emitir depois que ele for publicado.",
  openEditor: "Abrir o editor",
  reactivate: "Reativar modelo",
  reactivating: "Reativando…",
  reactivated: "Modelo reativado.",
  noContractsPurchase: "Nenhum contrato de compra",
  noContractsSale: "Nenhum contrato de venda",
  noPartners: "Nenhum parceiro",
  registerOne: "Cadastre um para emitir este documento.",
  seeContracts: "Ver contratos",
  seePartners: "Ver parceiros",
  leaveTitle: "Descartar o que você preencheu?",
  leaveBody: "O que você digitou será perdido.",
  leaveStay: "Continuar preenchendo",
  leave: "Descartar",
};

const ROLE_LABELS: Record<PartnerRole, string> = { seller: "Vendedor", buyer: "Comprador", producer: "Produtor", partner: "Parceiro" };

const NOT_SENT = new Error("not sent");

const SHOWN_AT_THE_TOP = { ...REGISTER_KEY_ERRORS, render_busy: "alert", too_many_requests: "alert" } as const;

const ISSUE_FORM_ERRORS = { codes: { invalid: "none" as const, ...SHOWN_AT_THE_TOP }, fallback: "none" as const };

function isDocument(value: unknown): value is DocumentDefinition {
  return typeof value === "object" && value !== null && (value as { kind?: unknown }).kind === "document";
}

type Banner = { variant: "destructive" | "warning"; title: string; text?: string; focused?: boolean } | null;

function LeaveDialog({ open, onCancel, onLeave }: { open: boolean; onCancel: () => void; onLeave: () => void }) {
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={(next) => !next && onCancel()}
      variant="default"
      title={ISSUE_PAGE_TEXTS.leaveTitle}
      description={ISSUE_PAGE_TEXTS.leaveBody}
      cancelLabel={ISSUE_PAGE_TEXTS.leaveStay}
      confirmLabel={ISSUE_PAGE_TEXTS.leave}
      onConfirm={onLeave}
    />
  );
}

function IssueForm({ template, definition, version, limits }: { template: Template; definition: DocumentDefinition; version: number; limits: DocumentLimits }) {
  const router = useRouter();
  const search = useSearchParams();
  const id = useId();
  const canContracts = useCan("contract:read");
  const canPartners = useCan("partner:read");
  const desktop = useMediaQuery("(min-width: 1024px)", true);
  const catalog = useCatalog();
  const source = definition.data_source;
  const isContract = source === "purchase_contract" || source === "sale_contract";
  const role = source === "purchase_contract" ? "seller" : source === "sale_contract" ? "buyer" : (definition.partner_role ?? "partner");
  const roleLabel = catalog.data?.partner_roles.find((each) => each.key === role)?.label ?? ROLE_LABELS[role];
  const recordNoun = isContract ? ISSUE_PAGE_TEXTS.contract : roleLabel;
  const contractParam = uuidOrNull(search.get("contrato"));
  const partnerParam = uuidOrNull(search.get("parceiro"));
  const fromUrl = isContract ? contractParam : source === "partner" ? partnerParam : null;

  const [recordId, setRecordId] = useState<string | null>(fromUrl);
  const [recordError, setRecordError] = useState<string | null>(null);
  const [recordLabel, setRecordLabel] = useState<string | null>(null);
  const [fields, setFields] = useState<FreeField[]>(definition.free_fields);
  const [banner, setBanner] = useState<Banner>(null);
  const notice = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (banner?.focused) notice.current?.focus();
  }, [banner]);
  const [currentVersion, setCurrentVersion] = useState(version);
  if (version !== currentVersion) {
    setCurrentVersion(version);
    const next = definition.free_fields;
    const dropped = fields.filter((field) => !next.some((each) => each.id === field.id && each.type === field.type));
    setFields(next);
    setBanner({
      variant: "warning",
      title: ISSUE_PAGE_TEXTS.versionChanged,
      text: dropped.length > 0 ? ISSUE_PAGE_TEXTS.dropped(dropped.map((field) => field.label).join(", ")) : undefined,
    });
  }
  const [forbidden, setForbidden] = useState(false);
  const [infoOpen, setInfoOpen] = useState(true);
  const [attempted, setAttempted] = useState(false);
  const [tab, setTab] = useState<"data" | "preview">("data");
  const [statusText, setStatusText] = useState("");
  const issue = useIssueDocument(template.id);
  const { renew: renewKey } = useRegisterKey(ISSUE_DOCUMENT_PATH, template.id);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const queryClient = useQueryClient();
  const pickerRef = useRef<HTMLButtonElement>(null);

  const fieldsRef = useRef(fields);
  useEffect(() => {
    fieldsRef.current = fields;
  }, [fields]);
  const form = useForm<FieldValues>({
    resolver: (values, context, options) => zodResolver(issueSchema(fieldsRef.current, limits))(values, context, options),
    mode: "onTouched",
    defaultValues: issueDefaults(fields),
  });
  const watched = useWatch({ control: form.control }) as IssueValues;
  const freeValues = toFreeValues(fields, watched, limits);
  const needsRecord = source !== "none";
  const typed = Object.values(freeValues).some((value) => value !== null);
  const leaveGuard = useLeaveGuard(() => (typed && !issue.isPending && !issue.isSuccess ? "ask" : "leave"));

  const [previewValues, setPreviewValues] = useState(freeValues);
  const freeKey = JSON.stringify(freeValues);
  useEffect(() => {
    const timer = setTimeout(() => setPreviewValues(JSON.parse(freeKey) as typeof freeValues), 600);
    return () => clearTimeout(timer);
  }, [freeKey]);

  const anyRecord = useQuery({
    queryKey: formsKeys.anyRecord(template.id, source),
    queryFn: async ({ signal }) => {
      if (isContract) return (await fetchContractPicks(template.id, "", 1, signal)).total;
      return (await fetchPartners({ per_page: 1 }, { signal })).meta.total;
    },
    enabled: needsRecord && (isContract ? canContracts : canPartners),
  });
  const [anyRecordError, setAnyRecordError] = useState<unknown>(null);
  if (anyRecord.error && anyRecord.error !== anyRecordError) {
    setAnyRecordError(anyRecord.error);
    if (isApiError(anyRecord.error) && anyRecord.error.status === 403) setForbidden(true);
  }

  const input = needsRecord && recordId === null ? null : { template_version: currentVersion, record_id: needsRecord ? recordId : null, free_values: previewValues };
  const latest = needsRecord && recordId === null ? null : { template_version: currentVersion, record_id: needsRecord ? recordId : null, free_values: freeValues };
  const preview = usePreviewQuery({
    scope: `issue:${template.id}`,
    input,
    latest,
    fetcher: (body, signal) => fetchIssuePreview(template.id, body, signal),
    enabled: !forbidden,
  });

  const previewError = preview.error;
  const [handledError, setHandledError] = useState<unknown>(null);
  if (previewError && previewError !== handledError) {
    setHandledError(previewError);
    if (isApiError(previewError) && previewError.status === 403) setForbidden(true);
    if (isApiError(previewError) && (previewError.code === "record_unavailable" || previewError.status === 404) && recordId !== null) {
      setRecordId(null);
      setRecordLabel(null);
      setRecordError(previewError.code === "record_unavailable" ? previewError.message : ISSUE_PAGE_TEXTS.contractUnavailable);
    }
  }
  const previewLabel = preview.data?.record_label ?? null;
  if (previewLabel && previewLabel !== recordLabel && recordId !== null) setRecordLabel(previewLabel);

  const previewInvalid: Record<string, string> = {};
  for (const detail of [...(preview.data?.invalid ?? []), ...detailsOf(previewError)]) {
    const match = /^free_values\.(f_[a-z2-7]{8})$/.exec(detail.path);
    if (match) previewInvalid[match[1]] = detail.message;
  }


  const byValue = useIsContractByValue(recordId, { enabled: isContract && template.uses_quantity === true });
  const missing = preview.data?.missing ?? [];
  const tooLong = preview.data?.too_long ?? false;
  const wrongFields = Object.keys(form.formState.errors).filter((key) => key !== "root").length;
  const errorCount = wrongFields + (recordError ? 1 : 0);
  const blanksLinks = [
    ...(source === "partner" && recordId && canPartners ? [{ href: partnerHref(recordId), label: "Abrir o parceiro" }] : []),
    ...(isContract && recordId && canContracts ? [{ href: contractHref(recordId), label: "Abrir o contrato" }] : []),
  ];

  const chooseError = isContract ? ISSUE_PAGE_TEXTS.chooseContractError : ISSUE_PAGE_TEXTS.chooseRoleError(roleLabel);

  const refuse = (refusal: NonNullable<Banner>) => {
    setTab("data");
    setBanner({ ...refusal, focused: true });
    return NOT_SENT;
  };

  const submit = async (values: FieldValues) => {
    setAttempted(true);
    setBanner(null);
    setStatusText("");
    if (needsRecord && recordId === null) {
      setRecordError(chooseError);
      setStatusText(ISSUE_PAGE_TEXTS.fix(1));
      setTab("data");
      window.setTimeout(() => pickerRef.current?.focus(), 0);
      throw NOT_SENT;
    }
    if (tooLong) {
      document.getElementById(`${id}-too-long`)?.focus();
      throw NOT_SENT;
    }
    const body = { template_version: currentVersion, record_id: needsRecord ? recordId : null, free_values: toFreeValues(fields, values as IssueValues, limits) };
    try {
      const { form: issued, alreadySaved } = await issue.mutateAsync({ ...body, answerLost: answerLost.current });
      answerLost.current = false;
      if (alreadySaved || outcome.hasLeft()) outcome.saved(alreadySaved, ISSUE_PAGE_TEXTS.issued(issued.number_text));
      if (outcome.hasLeft()) return;
      const params = new URLSearchParams(alreadySaved ? undefined : { emitida: "1" });
      if (contractParam && isContract) params.set("contrato", contractParam);
      router.push([issuedHref(issued.id), params.toString()].filter(Boolean).join("?"));
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (outcome.refusedAfterLeaving(error)) throw NOT_SENT;
      if (isApiError(error) && error.code in SHOWN_AT_THE_TOP) throw error;
      if (!isApiError(error)) throw refuse({ variant: "warning", title: errorMessage(error) });
      if (error.status === 403) {
        setForbidden(true);
        throw NOT_SENT;
      }
      if (error.code === "record_unavailable") {
        setRecordId(null);
        setRecordLabel(null);
        throw refuse({ variant: "destructive", title: error.message });
      }
      if (error.code === "document_too_long") {
        throw refuse({ variant: "destructive", title: error.message || ISSUE_PAGE_TEXTS.tooLong });
      }
      if (error.code === "template_version_changed") {
        void queryClient.invalidateQueries({ queryKey: formsKeys.template(template.id) });
        throw refuse({ variant: "warning", title: ISSUE_PAGE_TEXTS.versionChanged });
      }
      if (error.status === 422 && error.code === "invalid") {
        const details = detailsOf(error);
        for (const detail of details) {
          const match = /^free_values\.(f_[a-z2-7]{8})$/.exec(detail.path);
          if (match) form.setError(match[1], { type: "server", message: detail.message });
          else if (detail.path === "record_id") setRecordError(detail.message);
        }
        const register = details.find((detail) => detail.path.startsWith("variables."));
        throw refuse({ variant: "destructive", title: register ? register.message : error.message || ISSUE_PAGE_TEXTS.invalid });
      }
      throw refuse({ variant: "warning", title: error.message });
    }
  };

  const submitCount = form.formState.submitCount;
  const [seenSubmits, setSeenSubmits] = useState(0);
  if (submitCount !== seenSubmits) {
    setSeenSubmits(submitCount);
    if (wrongFields > 0) {
      setAttempted(true);
      setTab("data");
      const missingRecord = needsRecord && recordId === null;
      if (missingRecord) setRecordError(chooseError);
      setStatusText(ISSUE_PAGE_TEXTS.fix(wrongFields + (missingRecord ? 1 : 0)));
    }
  }

  const noRecords = needsRecord && fromUrl === null && anyRecord.data === 0;
  const recordSection = needsRecord ? (
    <section aria-labelledby={`${id}-record`} className="flex flex-col gap-2">
      <h2 id={`${id}-record`} className="text-base font-semibold">
        {recordNoun}
      </h2>
      {noRecords ? (
        <EmptyState
          icon={FileSearch}
          headingLevel={3}
          title={isContract ? (source === "purchase_contract" ? ISSUE_PAGE_TEXTS.noContractsPurchase : ISSUE_PAGE_TEXTS.noContractsSale) : ISSUE_PAGE_TEXTS.noPartners}
          description={ISSUE_PAGE_TEXTS.registerOne}
          action={
            <Button asChild variant="link">
              <Link href={isContract ? CONTRACTS_PATH : PARTNERS_PATH}>{isContract ? ISSUE_PAGE_TEXTS.seeContracts : ISSUE_PAGE_TEXTS.seePartners}</Link>
            </Button>
          }
        />
      ) : (
        <div className="flex flex-col gap-1">
          <label htmlFor={`${id}-picker`} className="text-sm font-medium">
            {isContract ? ISSUE_PAGE_TEXTS.chooseContract : ISSUE_PAGE_TEXTS.chooseRole(roleLabel)}
          </label>
          {isContract ? (
            <ContractCombobox
              id={`${id}-picker`}
              ref={pickerRef}
              templateId={template.id}
              knownLabel={recordLabel}
              labelUnavailable={preview.status === "error"}
              value={recordId}
              aria-invalid={recordError !== null}
              aria-describedby={recordError ? `${id}-record-error` : undefined}
              onChange={(value) => {
                setRecordId(value);
                setRecordLabel(null);
                setRecordError(null);
              }}
            />
          ) : (
            <PartnerCombobox
              id={`${id}-picker`}
              ref={pickerRef}
              value={recordId}
              aria-invalid={recordError !== null}
              aria-describedby={recordError ? `${id}-record-error` : undefined}
              onChange={(value) => {
                setRecordId(value);
                setRecordError(null);
              }}
            />
          )}
          {recordError ? (
            <p id={`${id}-record-error`} className="text-sm text-destructive">
              {recordError}
            </p>
          ) : null}
        </div>
      )}
    </section>
  ) : null;

  const fieldsSection =
    fields.length > 0 ? (
      <section aria-labelledby={`${id}-fields`} className="flex flex-col gap-4">
        <h2 id={`${id}-fields`} className="text-base font-semibold">
          {ISSUE_PAGE_TEXTS.freeFields}
        </h2>
        {fields.map((field, index) => (
          <FormField
            key={field.id}
            control={form.control}
            name={field.id}
            label={
              <>
                {field.label}
                {field.required ? <span className="font-normal text-muted-foreground">{ISSUE_PAGE_TEXTS.required}</span> : null}
              </>
            }
            note={counterText(field, watched[field.id], limits) ?? undefined}
            description={
              attempted || form.getFieldState(field.id).isTouched
                ? previewInvalid[field.id] && !form.getFieldState(field.id).error && !fieldError(field, watched[field.id], limits)
                  ? previewInvalid[field.id]
                  : undefined
                : undefined
            }
            render={({ field: rhf, controlProps }) => (
              <FreeFieldInput field={field} input={rhf} controlProps={controlProps} last={index === fields.length - 1} />
            )}
          />
        ))}
      </section>
    ) : null;

  const pagesPane =
    needsRecord && recordId === null ? (
      <ChooseRecordFirst text={ISSUE_PAGE_TEXTS.pagesFirst(recordNoun)} />
    ) : (
      <PagesPreview
        pages={preview.data?.pages ?? null}
        pageCount={preview.data?.page_count ?? null}
        tooLong={tooLong}
        tooLongMessage={ISSUE_PAGE_TEXTS.tooLong}
        tooLongId={`${id}-too-long`}
        status={preview.status}
        notice={preview.notice}
        onRefresh={preview.refresh}
        altFor={ISSUE_PAGE_TEXTS.alt}
        before={
          <>
            {infoOpen ? (
              <Alert variant="info">
                <Info aria-hidden="true" />
                <AlertDescription className="flex items-start justify-between gap-2">
                  {ISSUE_PAGE_TEXTS.previewInfo}
                  <Button type="button" variant="ghost" size="icon" className="size-8 max-md:size-11" aria-label={ISSUE_PAGE_TEXTS.close} onClick={() => setInfoOpen(false)}>
                    <X aria-hidden="true" />
                  </Button>
                </AlertDescription>
              </Alert>
            ) : null}
            {missing.length > 0 ? <MissingDataAlert missing={missing} onRefresh={preview.refresh} links={blanksLinks} /> : null}
          </>
        }
      />
    );

  const statusLine =
    attempted && errorCount > 0 ? ISSUE_PAGE_TEXTS.fix(errorCount) : tooLong ? ISSUE_PAGE_TEXTS.tooLongShort : missing.length > 0 ? ISSUE_PAGE_TEXTS.blanks(missing.length) : null;

  const formContent = (
    <div className="flex max-w-xl flex-col gap-6">
      {banner ? (
        <Alert ref={notice} variant={banner.variant} role="alert" tabIndex={-1}>
          {banner.variant === "destructive" ? <CircleAlert aria-hidden="true" /> : <TriangleAlert aria-hidden="true" />}
          <AlertTitle>{banner.title}</AlertTitle>
          {banner.text ? <AlertDescription>{banner.text}</AlertDescription> : null}
        </Alert>
      ) : null}
      {recordSection}
      {fieldsSection}
      {!needsRecord && fields.length === 0 ? <p className="text-sm">{ISSUE_PAGE_TEXTS.nothing}</p> : null}
    </div>
  );

  const actions = noRecords ? null : (
    <div data-bottom-actions className="sticky bottom-0 z-10 flex flex-col gap-2 border-t bg-background py-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] lg:flex-row lg:flex-wrap lg:items-center lg:justify-between">
      {byValue ? (
        <Alert id={`${id}-by-value`} variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{ISSUE_PAGE_TEXTS.byValue}</AlertDescription>
        </Alert>
      ) : null}
      <Button asChild variant="outline" className="max-lg:hidden">
        <Link href={TEMPLATES_PATH}>{CANCEL_LABEL}</Link>
      </Button>
      {statusLine ? (
        <p className="flex items-center gap-2 text-sm">
          {statusLine}
          {!desktop && missing.length > 0 && !(attempted && errorCount > 0) && !tooLong ? (
            <Button type="button" variant="link" size="sm" className="h-11" onClick={() => setTab("preview")}>
              {ISSUE_PAGE_TEXTS.see}
            </Button>
          ) : null}
        </p>
      ) : null}
      <SubmitButton
        pendingLabel={ISSUE_PAGE_TEXTS.issuing}
        aria-disabled={tooLong || undefined}
        aria-describedby={tooLong ? `${id}-too-long` : byValue ? `${id}-by-value` : undefined}
        className="max-lg:w-full"
      >
        {ISSUE_PAGE_TEXTS.issue}
      </SubmitButton>
    </div>
  );

  if (forbidden) {
    return <NoRecordPermission kind={isContract && canContracts ? "partners" : isContract ? "contracts" : "partners"} contractPartner={isContract && canContracts} />;
  }

  return (
    <Form form={form} onSubmit={submit} apiErrors={ISSUE_FORM_ERRORS} errorSummary={false} className="flex flex-col gap-4">
      <p className="sr-only" role="status">
        {statusText}
      </p>
      <EarlierRecordActions
        href={ISSUED_PATH}
        label="Ver formulários emitidos"
        onRegisterAsNew={() => {
          renewKey();
          answerLost.current = false;
        }}
      />
      {desktop ? (
        <div className="grid grid-cols-[minmax(0,36rem)_minmax(0,1fr)] gap-6">
          <div>{formContent}</div>
          <section aria-label={ISSUE_PAGE_TEXTS.tabPreview} aria-busy={preview.status === "updating" || undefined} className="sticky top-4 max-h-[calc(100dvh-2rem)] overflow-auto">
            <h2 className="sr-only">{ISSUE_PAGE_TEXTS.tabPreview}</h2>
            {pagesPane}
          </section>
        </div>
      ) : (
        <Tabs value={tab} onValueChange={(value) => setTab(value as "data" | "preview")}>
          <TabsList className="w-full">
            <TabsTrigger value="data" className="h-11">
              {ISSUE_PAGE_TEXTS.tabData}
            </TabsTrigger>
            <TabsTrigger value="preview" className="h-11">
              {ISSUE_PAGE_TEXTS.tabPreview}
            </TabsTrigger>
          </TabsList>
          <TabsContent value="data" forceMount className="data-[state=inactive]:hidden">
            {formContent}
          </TabsContent>
          <TabsContent value="preview" forceMount className="data-[state=inactive]:hidden">
            {pagesPane}
          </TabsContent>
        </Tabs>
      )}
      {actions}
      <LeaveDialog open={leaveGuard.open} onCancel={leaveGuard.cancel} onLeave={leaveGuard.leave} />
    </Form>
  );
}

function IssuePageContent({ id }: { id: string }) {
  const router = useRouter();
  const canManage = useCan("printable_form_template:manage");
  const canContracts = useCan("contract:read");
  const canPartners = useCan("partner:read");
  const template = useTemplate(id);
  const limits = useLimits();
  const reactivate = useTemplateAction(reactivateTemplate);
  const data = template.data;

  useEffect(() => {
    if (data?.kind === "form") router.replace(fillHref(id));
  }, [data?.kind, id, router]);

  const error = (template.isLoadingError ? template.error : null) ?? (limits.isLoadingError ? limits.error : null);
  if (isApiError(error) && error.status === 404) return <NotFoundState listName={TEXTS.templates} listHref={TEMPLATES_PATH} />;
  if (isApiError(error) && error.status === 403) return <ForbiddenState />;
  if (error) return <ErrorState onRetry={() => void Promise.all([template.refetch(), limits.refetch()])} />;
  if (!data || !limits.data) {
    return (
      <div className="flex flex-col gap-4" aria-busy="true">
        {data ? <h1 className="text-xl font-semibold">{data.name}</h1> : <Skeleton className="h-7 w-64" />}
        <div className="grid gap-6 lg:grid-cols-2">
          <div className="flex flex-col gap-3">
            <Skeleton className="h-10" />
            <Skeleton className="h-10" />
            <Skeleton className="h-10" />
          </div>
          <Skeleton className="aspect-[210/297]" />
        </div>
      </div>
    );
  }
  if (data.kind !== "document") return null;

  const definition = data.published?.definition;
  const header = (
    <div className="flex flex-col gap-1">
      <DocumentTitle title={ISSUE_PAGE_TEXTS.pageTitle(data.name)} />
      <PageBreadcrumb trail={[{ label: TEXTS.areaGroup }, { label: TEXTS.templates, href: TEMPLATES_PATH }]} current={data.name} />
      <div className="flex flex-wrap items-center gap-2">
        <h1 className="text-xl font-semibold wrap-anywhere">{data.name}</h1>
        <StatusBadge variant="outline" icon={FileText} label={TEXTS.documentBadge} />
      </div>
      {data.published ? <p className="text-sm text-muted-foreground">{ISSUE_PAGE_TEXTS.version(data.published.number)}</p> : null}
    </div>
  );

  if (!data.published || !isDocument(definition)) {
    return (
      <div className="flex flex-col gap-4">
        {header}
        <EmptyState
          icon={FilePen}
          headingLevel={2}
          title={ISSUE_PAGE_TEXTS.notPublishedTitle}
          description={ISSUE_PAGE_TEXTS.notPublishedText}
          action={
            canManage ? (
              <Button asChild>
                <Link href={editorHref(id)}>{ISSUE_PAGE_TEXTS.openEditor}</Link>
              </Button>
            ) : undefined
          }
        />
      </div>
    );
  }

  if (data.archived) {
    return (
      <div className="flex flex-col gap-4">
        {header}
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            {TEXTS.archivedForIssue}
            {canManage ? (
              <PendingButton
                type="button"
                variant="outline"
                pending={reactivate.isPending}
                pendingLabel={ISSUE_PAGE_TEXTS.reactivating}
                onClick={() =>
                  reactivate.mutate(id, {
                    onSuccess: () => notify.success(ISSUE_PAGE_TEXTS.reactivated),
                    onError: (failure) => notify.error(errorMessage(failure)),
                  })
                }
              >
                {ISSUE_PAGE_TEXTS.reactivate}
              </PendingButton>
            ) : (
              <Button asChild variant="outline">
                <Link href={TEMPLATES_PATH}>{TEXTS.backToTemplates}</Link>
              </Button>
            )}
          </AlertDescription>
        </Alert>
      </div>
    );
  }

  const required = data.required_permissions ?? (definition.data_source === "partner" ? ["partner:read"] : definition.data_source === "none" ? [] : ["contract:read"]);
  const isContract = definition.data_source === "purchase_contract" || definition.data_source === "sale_contract";
  let blocked: ReactNode = null;
  if (required.includes("contract:read") && !canContracts) blocked = <NoRecordPermission kind="contracts" />;
  else if (required.includes("partner:read") && !canPartners) blocked = <NoRecordPermission kind="partners" contractPartner={isContract} />;

  return (
    <div className="flex min-w-0 flex-col gap-4">
      {header}
      {blocked ?? <IssueForm template={data} definition={definition} version={data.published.number} limits={limits.data.document} />}
    </div>
  );
}

export function DocumentIssuePage({ id }: { id: string }) {
  const canIssue = useCan("printable_form:issue");
  return canIssue ? <IssuePageContent id={id} /> : <ForbiddenState />;
}
