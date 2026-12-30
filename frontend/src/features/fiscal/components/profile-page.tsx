"use client";

import { useQueryClient } from "@tanstack/react-query";
import { Info, TriangleAlert, XCircle } from "lucide-react";
import { parseAsStringLiteral, useQueryState } from "nuqs";
import { useId, useRef, useState, type ReactNode, type Ref } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatDate } from "@/lib/formatters";
import { fiscalProfileKeys, type FiscalProfile } from "@/lib/records/fiscal-profile";
import { useNow } from "@/lib/use-now";

import { useFiscalProfile } from "../api/fiscal-profile";
import { certificateState } from "../lib/certificate";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { PRODUCTION_ISSUING_OPEN } from "../lib/production-issuing";
import type { IssuerDocumentKind } from "../schemas/fiscal-profile-schema";
import { CertificateDialog } from "./certificate-dialog";
import { CertificateBadge, EnvironmentBadge } from "./fiscal-badges";
import { HOMOLOGATION_TEXTS, HomologationDialog } from "./homologation-dialog";
import { IssuerDetails } from "./issuer-details";
import { IssuerForm } from "./issuer-form";
import { ProductionDialog } from "./production-dialog";
import { StatusBlock } from "./status-block";

export const PROFILE_TEXTS = {
  title: "Perfil fiscal",
  description: "Os dados com que a companhia emite notas fiscais.",
  issuer: "Dados do emitente",
  certificate: "Certificado digital",
  environment: "Ambiente das notas",
  saveFirst: "Salve os dados do emitente primeiro.",
  noCertificate: "Nenhum certificado enviado.",
  holder: "Titular",
  expiresOn: "Vence em",
  sealed: "O arquivo e a senha ficam guardados com criptografia e não aparecem em nenhuma tela.",
  sendCertificate: "Enviar certificado",
  sendNewCertificate: "Enviar novo certificado",
  replaceCertificate: "Trocar certificado",
  testIssuing:
    "A emissão de notas de teste está disponível para companhias do regime normal, com a regra fiscal, os produtos e o comprador preenchidos. Elas não têm valor fiscal. A emissão real ainda não está disponível.",
  realIssuingClosed: "A emissão real ainda não está disponível, e em produção nenhuma nota sai. As notas de teste são emitidas em homologação.",
  currentEnvironment: "Ambiente atual",
  homologation:
    "As notas vão para o ambiente de testes da SEFAZ e não têm valor fiscal. Antes de passar para produção, preencha as regras fiscais com o seu contador.",
  production: "As notas vão para a SEFAZ de produção e têm valor fiscal.",
  productionStillClosed: "Nenhuma nota sai em produção, porque a emissão ainda não está liberada neste sistema.",
  toProduction: "Passar para produção",
  productionClosed: "A emissão em produção ainda não está liberada neste sistema.",
  needsCertificate: "Envie o certificado digital para passar para produção.",
  certificateExpired: "O certificado venceu. Envie um novo para passar para produção.",
  environmentStatus: "Ambiente: Produção.",
  homologationStatus: "Ambiente: Homologação.",
  readOnly: "Você pode ver estes dados, mas só um dono pode alterá-los.",
  notFilledYet: "O perfil fiscal ainda não foi preenchido. Só um dono pode preencher.",
} as const;

type Situation =
  | "missing_profile"
  | "missing_certificate"
  | "expired"
  | "missing_payment_means"
  | "homologation" | "production";

function situationOf(profile: FiscalProfile | null, now: number): Situation {
  if (!profile) return "missing_profile";
  if (!profile.certificate) return "missing_certificate";
  if (certificateState(profile.certificate.expires_at, now).kind === "expired") return "expired";
  if (!profile.payment_means) return "missing_payment_means";
  return profile.environment === "production" ? "production" : "homologation";
}

function documentKindOf(profile: FiscalProfile | null, companyDocument: string): IssuerDocumentKind {
  if (profile?.document_kind === "cpf" || profile?.document_kind === "cnpj") return profile.document_kind;
  return companyDocument.length > 11 ? "cnpj" : "cpf";
}

function ProfileStatus({
  situation,
  profile,
  onSendCertificate,
}: {
  situation: Situation;
  profile: FiscalProfile | null;
  onSendCertificate: () => void;
}) {
  const sendButton = (label: string) => (
    <Button
      type="button"
      variant="outline"
      onClick={onSendCertificate}
      className="text-foreground max-md:w-full"
    >
      {label}
    </Button>
  );
  switch (situation) {
    case "missing_profile":
      return (
        <StatusBlock variant="info" icon={Info} title="Perfil fiscal ainda não preenchido">
          <p>Para emitir notas, preencha os dados do emitente e envie o certificado digital.</p>
          <div>
            <p className="mb-1">O que falta:</p>
            <ul className="list-disc pl-5">
              <li>Os dados do emitente.</li>
              <li>O certificado digital.</li>
            </ul>
          </div>
        </StatusBlock>
      );
    case "missing_certificate":
      return (
        <StatusBlock variant="warning" icon={TriangleAlert} title="Falta o certificado digital">
          <p>Sem um certificado válido, não é possível emitir notas fiscais.</p>
          {sendButton(PROFILE_TEXTS.sendCertificate)}
        </StatusBlock>
      );
    case "expired":
      return (
        <StatusBlock variant="destructive" icon={XCircle} title="O certificado digital venceu">
          <p>{`Venceu em ${formatDate(profile?.certificate?.expires_at)}. Envie um novo para voltar a emitir notas.`}</p>
          {sendButton(PROFILE_TEXTS.sendNewCertificate)}
        </StatusBlock>
      );
    case "missing_payment_means":
      return (
        <StatusBlock variant="warning" icon={TriangleAlert} title="Falta o meio de pagamento na nota">
          <p>Sem ele, nenhuma nota é emitida. Escolha em Dados do emitente, no campo Meio de pagamento na nota.</p>
        </StatusBlock>
      );
    case "homologation":
      return (
        <StatusBlock variant="info" icon={Info} title="Pronto para emitir notas de teste">
          <p>{PROFILE_TEXTS.testIssuing}</p>
        </StatusBlock>
      );
    case "production":
      return (
        <StatusBlock variant="info" icon={Info} title="Emissão em produção ainda não liberada">
          <p>{PROFILE_TEXTS.realIssuingClosed}</p>
        </StatusBlock>
      );
  }
}

function Section({
  id,
  title,
  headingRef,
  children,
}: {
  id: string;
  title: string;
  headingRef?: Ref<HTMLHeadingElement>;
  children: ReactNode;
}) {
  return (
    <section aria-labelledby={id} className="flex flex-col gap-4">
      <h2 id={id} ref={headingRef} tabIndex={-1} className="text-lg font-semibold tracking-tight outline-none">
        {title}
      </h2>
      {children}
    </section>
  );
}

function ProfileSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-8">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-24" />
      {Array.from({ length: 3 }, (_, index) => (
        <div key={index} className="flex flex-col gap-3">
          <Skeleton className="h-6 w-48" />
          <Skeleton className="h-10" />
          <Skeleton className="h-10" />
        </div>
      ))}
    </div>
  );
}

function ProfileContent({ canChange }: { canChange: boolean }) {
  const queryClient = useQueryClient();
  const companyDocument = useActiveCompany()?.company.document ?? "";
  const now = useNow();
  const profileQuery = useFiscalProfile();
  const [certificateParam, setCertificateParam] = useQueryState(
    "certificado",
    parseAsStringLiteral(["enviar"] as const),
  );
  const [sending, setSending] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [goingBack, setGoingBack] = useState(false);
  const [changed, setChanged] = useState(false);
  const focusCertificateHeading = useRef(false);
  const [announcement, setAnnouncement] = useState("");
  const certificateHeading = useRef<HTMLHeadingElement>(null);
  const environmentHeading = useRef<HTMLHeadingElement>(null);
  const productionInput = useRef<HTMLInputElement>(null);
  const ids = { issuer: useId(), certificate: useId(), environment: useId(), reason: useId() };

  if (profileQuery.isLoadingError && isForbidden(profileQuery.error)) return <ForbiddenState />;

  const header = <PageHeader title={PROFILE_TEXTS.title} description={PROFILE_TEXTS.description} />;

  if (profileQuery.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        {header}
        <ProfileSkeleton />
      </div>
    );
  }

  const missing = profileQuery.isLoadingError && isNotFound(profileQuery.error);
  if (profileQuery.isLoadingError && !missing) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        {header}
        <ErrorAlert message={errorMessage(profileQuery.error)} onRetry={() => void profileQuery.refetch()} />
      </div>
    );
  }

  const profile = missing ? null : (profileQuery.data ?? null);
  if (!profile && !canChange) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        {header}
        <Alert variant="info" role="note">
          <Info aria-hidden="true" />
          <AlertDescription>{PROFILE_TEXTS.notFilledYet}</AlertDescription>
        </Alert>
      </div>
    );
  }
  const situation = situationOf(profile, now);
  const documentKind = documentKindOf(profile, companyDocument);
  const certificate = profile?.certificate ?? null;
  const state = certificate && now > 0 ? certificateState(certificate.expires_at, now) : null;
  const dialogOpen = canChange && profile !== null && (sending || certificateParam === "enviar");
  const certificateBlock =
    !certificate ? PROFILE_TEXTS.needsCertificate : state?.kind === "expired" ? PROFILE_TEXTS.certificateExpired : null;
  const productionBlock = PRODUCTION_ISSUING_OPEN ? certificateBlock : PROFILE_TEXTS.productionClosed;

  const openCertificate = () => {
    focusCertificateHeading.current = false;
    setSending(true);
  };

  const closeCertificate = (open: boolean) => {
    if (open) return;
    if (certificateParam) focusCertificateHeading.current = true;
    setSending(false);
    if (certificateParam) void setCertificateParam(null);
  };

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <PageHeader title={PROFILE_TEXTS.title} description={PROFILE_TEXTS.description} className="pb-0" />
      {canChange ? (
        <ProfileStatus situation={situation} profile={profile} onSendCertificate={openCertificate} />
      ) : (
        <Alert variant="info" role="note">
          <Info aria-hidden="true" />
          <AlertDescription>{PROFILE_TEXTS.readOnly}</AlertDescription>
        </Alert>
      )}
      <Section id={ids.issuer} title={PROFILE_TEXTS.issuer}>
        {profile && !canChange ? (
          <IssuerDetails profile={profile} documentKind={documentKind} />
        ) : (
          <IssuerForm
            profile={profile}
            companyDocument={profile?.document ?? companyDocument}
            documentKind={documentKind}
            productionInputRef={productionInput}
          />
        )}
      </Section>
      <Separator />
      <Section id={ids.certificate} title={PROFILE_TEXTS.certificate} headingRef={certificateHeading}>
        {!profile ? (
          <p className="text-muted-foreground">{PROFILE_TEXTS.saveFirst}</p>
        ) : certificate ? (
          <>
            <LabeledValueList>
              <LabeledValue label={PROFILE_TEXTS.holder} value={certificate.owner} />
              <LabeledValue
                label={PROFILE_TEXTS.expiresOn}
                value={
                  <span className="flex flex-wrap items-center gap-2">
                    <span className="tabular-nums">{formatDate(certificate.expires_at)}</span>
                    {state ? <CertificateBadge state={state} /> : null}
                  </span>
                }
              />
            </LabeledValueList>
            <p className="text-sm text-muted-foreground">{PROFILE_TEXTS.sealed}</p>
            {canChange ? (
              <div className="flex md:justify-end">
                <Button type="button" variant="outline" onClick={openCertificate} className="max-md:w-full">
                  {PROFILE_TEXTS.replaceCertificate}
                </Button>
              </div>
            ) : null}
          </>
        ) : (
          <>
            <p className="text-muted-foreground">{PROFILE_TEXTS.noCertificate}</p>
            {canChange ? (
              <div className="flex md:justify-end">
                <Button type="button" variant="outline" onClick={openCertificate} className="max-md:w-full">
                  {PROFILE_TEXTS.sendCertificate}
                </Button>
              </div>
            ) : null}
          </>
        )}
      </Section>
      <Separator />
      <Section id={ids.environment} title={PROFILE_TEXTS.environment} headingRef={environmentHeading}>
        {!profile ? (
          <p className="text-muted-foreground">{PROFILE_TEXTS.saveFirst}</p>
        ) : (
          <>
            <LabeledValueList>
              <LabeledValue
                label={PROFILE_TEXTS.currentEnvironment}
                value={<EnvironmentBadge environment={profile.environment} />}
              />
            </LabeledValueList>
            {profile.environment === "production" ? (
              <>
                <p className="max-w-prose">
                  {PRODUCTION_ISSUING_OPEN ? PROFILE_TEXTS.production : PROFILE_TEXTS.productionStillClosed}
                </p>
                {canChange && !PRODUCTION_ISSUING_OPEN ? (
                  <div className="flex md:justify-end">
                    <Button
                      type="button"
                      variant="outline"
                      onClick={() => {
                        setChanged(false);
                        setGoingBack(true);
                      }}
                      className="max-md:w-full"
                    >
                      {HOMOLOGATION_TEXTS.confirm}
                    </Button>
                  </div>
                ) : null}
              </>
            ) : (
              <>
                <p className="max-w-prose">{PROFILE_TEXTS.homologation}</p>
                {canChange ? (
                  <div className="flex flex-col gap-2 md:items-end">
                    <Button
                      type="button"
                      variant="outline"
                      disabled={productionBlock !== null}
                      aria-describedby={productionBlock ? ids.reason : undefined}
                      onClick={() => {
                        setChanged(false);
                        setConfirming(true);
                      }}
                      className="max-md:w-full"
                    >
                      {PROFILE_TEXTS.toProduction}
                    </Button>
                    {productionBlock ? (
                      <p id={ids.reason} className="text-sm text-muted-foreground">
                        {productionBlock}
                      </p>
                    ) : null}
                  </div>
                ) : null}
              </>
            )}
          </>
        )}
      </Section>
      <p role="status" className="sr-only">
        {announcement}
      </p>
      {profile ? (
        <CertificateDialog
          open={dialogOpen}
          onOpenChange={closeCertificate}
          replacing={certificate !== null}
          documentKind={documentKind}
          onSent={() => {
            focusCertificateHeading.current = true;
          }}
          onCloseAutoFocus={(event) => {
            if (!focusCertificateHeading.current) return;
            focusCertificateHeading.current = false;
            event.preventDefault();
            certificateHeading.current?.focus();
          }}
        />
      ) : null}
      <HomologationDialog
        open={goingBack}
        onOpenChange={setGoingBack}
        onChanged={() => {
          setChanged(true);
          setAnnouncement(PROFILE_TEXTS.homologationStatus);
        }}
        onCloseAutoFocus={(event) => {
          if (!changed) return;
          event.preventDefault();
          environmentHeading.current?.focus();
        }}
      />
      <ProductionDialog
        open={confirming}
        onOpenChange={setConfirming}
        nextProductionNumber={profile?.next_production_number ?? null}
        onChanged={() => {
          setChanged(true);
          setAnnouncement(PROFILE_TEXTS.environmentStatus);
        }}
        onIncomplete={() => void queryClient.invalidateQueries({ queryKey: fiscalProfileKeys.all })}
        onCloseAutoFocus={(event) => {
          if (!changed) return;
          event.preventDefault();
          environmentHeading.current?.focus();
        }}
        onFillProductionNumber={(event) => {
          event.preventDefault();
          productionInput.current?.focus();
        }}
      />
    </div>
  );
}

export function ProfilePage() {
  const isOwner = useIsOwner();
  const canRead = useCan("fiscal_profile:read");
  return canRead ? <ProfileContent canChange={isOwner} /> : <ForbiddenState />;
}
