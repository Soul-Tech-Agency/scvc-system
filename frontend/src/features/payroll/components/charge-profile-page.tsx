"use client";

import { Info, Percent, TriangleAlert } from "lucide-react";
import { parseAsString, useQueryState } from "nuqs";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";

import { useChargeProfiles, useConfirmChargeProfile, type ChargeProfile } from "../api/charge-profiles";
import { formatCompetence, monthOf } from "../lib/competence";
import { EMPLOYER_TYPE_LABELS, TAX_REGIME_LABELS, THIRD_PARTY_LABELS } from "../lib/labels";
import { PAYROLL_CREATE, PAYROLL_READ, PAYROLL_UPDATE } from "../lib/permissions";
import { formatFap, formatRate } from "../lib/rates";
import { REFRESH_LABEL } from "../lib/conflict";
import { ChargeProfileDialog } from "./charge-profile-dialog";
import { CompetenceSelect } from "./competence-select";
import { ProfileBadge, ValidityBadge, type ValidityState } from "./payroll-badges";
import { SettingsNav } from "./settings-nav";
import { ScrollTable } from "./scroll-table";

export const CHARGE_PROFILE_TEXTS = {
  title: "Folha",
  newVersion: "Nova vigência",
  edit: "Editar",
  confirm: "Marcar como confirmado",
  unconfirmed: "Estes valores ainda não foram confirmados pelo contador.",
  confirmedLine: "Para mudar uma taxa, crie uma nova vigência.",
  historyTitle: "Histórico de vigências",
  historyNote: "Mudar uma taxa não altera folhas já lançadas.",
  historyCaption: "Vigências do perfil de encargos",
  emptyTitle: "Nenhum perfil de encargos",
  emptyDescription: "Cadastre as taxas do empregador para estimar os encargos.",
  confirmTitle: (month: string) => `Marcar a vigência de ${month} como confirmada?`,
  confirmBody:
    "O contador confirmou estes valores. Depois disso eles não podem mais ser editados; para mudar, crie uma nova vigência.",
  confirmBack: "Voltar",
  confirmed: "Vigência marcada como confirmada.",
  inssReplaced: "Substituído pelo Funrural",
  ratMissing: "Não preenchido",
  noProfile: (month: string, first: string) =>
    `Nenhum perfil vale em ${month}. A primeira vigência começa em ${first}.`,
  inEffect: (month: string, from: string) => `Em vigor em ${month} (desde ${from})`,
  validIn: (month: string, from: string, to: string | null) =>
    to ? `Vigente em ${month}: ${from} a ${to}` : `Vigente em ${month}: ${from} em diante`,
  period: (from: string, to: string | null) => (to ? `${from} a ${to}` : `${from} em diante`),
  ratFormula: (rat: string, fap: string, adjusted: string) => `${rat} × ${fap} = ${adjusted}`,
};

function covers(profile: ChargeProfile, month: string): boolean {
  const from = monthOf(profile.valid_from);
  const to = profile.valid_to ? monthOf(profile.valid_to) : null;
  return from <= month && (to === null || month <= to);
}

function validityOf(profile: ChargeProfile, today: string): ValidityState {
  if (monthOf(profile.valid_from) > today) return "future";
  return covers(profile, today) ? "current" : "ended";
}

function periodText(profile: ChargeProfile): string {
  return CHARGE_PROFILE_TEXTS.period(
    formatCompetence(profile.valid_from),
    profile.valid_to ? formatCompetence(profile.valid_to) : null,
  );
}

function ProfileDetails({ profile }: { profile: ChargeProfile }) {
  return (
    <LabeledValueList className="md:grid md:grid-cols-2 md:gap-x-8">
      <LabeledValue label="Tipo de empregador" value={EMPLOYER_TYPE_LABELS[profile.employer_type]} />
      <LabeledValue label="Regime tributário" value={TAX_REGIME_LABELS[profile.tax_regime]} />
      <LabeledValue label="FPAS" value={<span className="tabular-nums">{profile.fpas}</span>} />
      <LabeledValue
        label="INSS patronal"
        value={
          <span className="tabular-nums">
            {formatRate(profile.employer_inss_rate)}
            {profile.inss_substitution === "funrural" ? (
              <span className="ml-2 text-muted-foreground">{CHARGE_PROFILE_TEXTS.inssReplaced}</span>
            ) : null}
          </span>
        }
      />
      <LabeledValue
        label="RAT"
        value={
          <span className="tabular-nums">
            {formatRate(profile.rat_rate)}
            {profile.rat_rate === 0 ? (
              <span className="ml-2 text-muted-foreground">{CHARGE_PROFILE_TEXTS.ratMissing}</span>
            ) : null}
          </span>
        }
      />
      <LabeledValue label="Fator FAP" value={<span className="tabular-nums">{formatFap(profile.fap_factor)}</span>} />
      <LabeledValue
        label="RAT ajustado (RAT × FAP)"
        value={
          <span className="flex flex-col tabular-nums">
            <span>{formatRate(profile.rat_adjusted)}</span>
            <span className="text-sm text-muted-foreground">
              {CHARGE_PROFILE_TEXTS.ratFormula(
                formatRate(profile.rat_rate),
                formatFap(profile.fap_factor),
                formatRate(profile.rat_adjusted),
              )}
            </span>
          </span>
        }
      />
      <LabeledValue
        label="Terceiros"
        value={
          <span className="flex flex-col gap-1 tabular-nums">
            <span>{formatRate(profile.third_parties_total)}</span>
            <ul aria-label="Entidades de terceiros" className="flex flex-col text-sm text-muted-foreground">
              {profile.third_parties.map((line) => (
                <li key={line.entity}>
                  {THIRD_PARTY_LABELS[line.entity]} {formatRate(line.rate)}
                </li>
              ))}
            </ul>
          </span>
        }
      />
      <LabeledValue label="FGTS" value={<span className="tabular-nums">{formatRate(profile.fgts_rate)}</span>} />
    </LabeledValueList>
  );
}

function History({ profiles, today }: { profiles: ChargeProfile[]; today: string }) {
  return (
    <section aria-labelledby="charge-profile-history" className="flex flex-col gap-3">
      <h2 id="charge-profile-history" className="text-lg font-semibold">
        {CHARGE_PROFILE_TEXTS.historyTitle}
      </h2>
      <div className="hidden md:block">
        <ScrollTable label={CHARGE_PROFILE_TEXTS.historyCaption}>
          <TableCaption className="sr-only">{CHARGE_PROFILE_TEXTS.historyCaption}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Vigência</TableHead>
              <TableHead scope="col" className="text-right">INSS</TableHead>
              <TableHead scope="col" className="text-right">RAT×FAP</TableHead>
              <TableHead scope="col" className="text-right">Terceiros</TableHead>
              <TableHead scope="col" className="text-right">FGTS</TableHead>
              <TableHead scope="col">Situação</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {profiles.map((profile) => (
              <TableRow key={profile.id}>
                <TableCell>{periodText(profile)}</TableCell>
                <TableCell className="text-right tabular-nums">{formatRate(profile.employer_inss_rate)}</TableCell>
                <TableCell className="text-right tabular-nums">{formatRate(profile.rat_adjusted)}</TableCell>
                <TableCell className="text-right tabular-nums">{formatRate(profile.third_parties_total)}</TableCell>
                <TableCell className="text-right tabular-nums">{formatRate(profile.fgts_rate)}</TableCell>
                <TableCell>
                  <span className="flex flex-wrap gap-2">
                    <ValidityBadge state={validityOf(profile, today)} />
                    <ProfileBadge confirmed={profile.confirmed} />
                  </span>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </ScrollTable>
      </div>
      <ul aria-label={CHARGE_PROFILE_TEXTS.historyCaption} className="flex flex-col gap-3 md:hidden">
        {profiles.map((profile) => (
          <li key={profile.id} className="flex flex-col gap-2 surface p-3">
            <span className="font-medium">{periodText(profile)}</span>
            <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm tabular-nums">
              <dt className="text-muted-foreground">INSS</dt>
              <dd>{formatRate(profile.employer_inss_rate)}</dd>
              <dt className="text-muted-foreground">RAT×FAP</dt>
              <dd>{formatRate(profile.rat_adjusted)}</dd>
              <dt className="text-muted-foreground">Terceiros</dt>
              <dd>{formatRate(profile.third_parties_total)}</dd>
              <dt className="text-muted-foreground">FGTS</dt>
              <dd>{formatRate(profile.fgts_rate)}</dd>
            </dl>
            <span className="flex flex-wrap gap-2">
              <ValidityBadge state={validityOf(profile, today)} />
              <ProfileBadge confirmed={profile.confirmed} />
            </span>
          </li>
        ))}
      </ul>
      <p className="text-sm text-muted-foreground">{CHARGE_PROFILE_TEXTS.historyNote}</p>
    </section>
  );
}

function LoadingBlock() {
  return (
    <div className="flex flex-col gap-3" aria-busy="true">
      {Array.from({ length: 10 }, (_, index) => (
        <Skeleton key={`line-${index}`} className="h-5 w-full max-w-xl" />
      ))}
      {Array.from({ length: 2 }, (_, index) => (
        <Skeleton key={`row-${index}`} className="h-10 w-full" />
      ))}
    </div>
  );
}

function ChargeProfileContent() {
  const canCreate = useCan(PAYROLL_CREATE);
  const canUpdate = useCan(PAYROLL_UPDATE);
  const today = currentMonthInBrasilia();
  const [competenceParam, setCompetence] = useQueryState("competencia", parseAsString);
  const competence = isYearMonth(competenceParam) ? competenceParam : today;
  const profiles = useChargeProfiles();
  const confirm = useConfirmChargeProfile();
  const [dialog, setDialog] = useState<{ open: boolean; editing: ChargeProfile | null }>({ open: false, editing: null });
  const [confirming, setConfirming] = useState<ChargeProfile | null>(null);

  if (profiles.isLoadingError && isApiError(profiles.error) && profiles.error.status === 403) return <ForbiddenState />;

  const live = (profiles.data ?? [])
    .filter((profile) => !profile.superseded)
    .sort((a, b) => b.valid_from.localeCompare(a.valid_from));
  const latest = live[0] ?? null;
  const first = live[live.length - 1] ?? null;
  const shown = live.find((profile) => covers(profile, competence)) ?? null;
  const inEffectToday = live.find((profile) => covers(profile, today)) ?? null;
  const openCreate = () => setDialog({ open: true, editing: null });

  const header = (
    <>
      <PageHeader
        title={CHARGE_PROFILE_TEXTS.title}
        primaryAction={
          canCreate && profiles.data ? (
            <Button type="button" className="max-sm:w-full" onClick={openCreate}>
              {CHARGE_PROFILE_TEXTS.newVersion}
            </Button>
          ) : null
        }
      />
      <SettingsNav />
    </>
  );

  if (profiles.isPending) {
    return (
      <div className="flex flex-col">
        {header}
        <LoadingBlock />
      </div>
    );
  }

  if (profiles.isLoadingError) {
    return (
      <div className="flex flex-col">
        {header}
        <ErrorAlert message={errorMessage(profiles.error)} onRetry={() => void profiles.refetch()} />
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-col">{header}</div>
      {live.length === 0 ? (
        <EmptyState
          icon={Percent}
          title={CHARGE_PROFILE_TEXTS.emptyTitle}
          description={CHARGE_PROFILE_TEXTS.emptyDescription}
          action={
            canCreate ? (
              <Button type="button" onClick={openCreate}>
                {CHARGE_PROFILE_TEXTS.newVersion}
              </Button>
            ) : null
          }
        />
      ) : (
        <>
          {inEffectToday && !inEffectToday.confirmed ? (
            <Alert variant="warning">
              <TriangleAlert aria-hidden="true" />
              <AlertDescription className="flex flex-col items-start gap-3">
                <p>{CHARGE_PROFILE_TEXTS.unconfirmed}</p>
                {canUpdate ? (
                  <Button type="button" variant="outline" className="text-foreground" onClick={() => setConfirming(inEffectToday)}>
                    {CHARGE_PROFILE_TEXTS.confirm}
                  </Button>
                ) : null}
              </AlertDescription>
            </Alert>
          ) : null}
          <section aria-labelledby="charge-profile-current" className="flex flex-col gap-4">
            <div className="flex flex-col gap-3 md:flex-row md:items-center md:justify-between">
              <div className="flex flex-wrap items-center gap-3">
                <h2 id="charge-profile-current" className="text-lg font-semibold">
                  {shown
                    ? competence === today
                      ? CHARGE_PROFILE_TEXTS.inEffect(formatCompetence(`${competence}-01`), formatCompetence(shown.valid_from))
                      : CHARGE_PROFILE_TEXTS.validIn(
                          formatCompetence(`${competence}-01`),
                          formatCompetence(shown.valid_from),
                          shown.valid_to ? formatCompetence(shown.valid_to) : null,
                        )
                    : formatCompetence(`${competence}-01`)}
                </h2>
                {shown ? (
                  <span className="flex flex-wrap gap-2">
                    <ValidityBadge state={validityOf(shown, today)} />
                    <ProfileBadge confirmed={shown.confirmed} />
                  </span>
                ) : null}
              </div>
              <CompetenceSelect value={competence} onChange={(month) => void setCompetence(month)} />
            </div>
            {shown ? (
              <>
                <div className="surface p-4">
                  <ProfileDetails profile={shown} />
                </div>
                {shown.confirmed ? (
                  <p className="text-sm text-muted-foreground">{CHARGE_PROFILE_TEXTS.confirmedLine}</p>
                ) : canUpdate ? (
                  <div className="flex justify-end">
                    <Button
                      type="button"
                      variant="outline"
                      className="max-sm:w-full"
                      onClick={() => setDialog({ open: true, editing: shown })}
                    >
                      {CHARGE_PROFILE_TEXTS.edit}
                    </Button>
                  </div>
                ) : null}
              </>
            ) : first ? (
              <Alert variant="info" role="status">
                <Info aria-hidden="true" />
                <AlertDescription>
                  {CHARGE_PROFILE_TEXTS.noProfile(formatCompetence(`${competence}-01`), formatCompetence(first.valid_from))}
                </AlertDescription>
              </Alert>
            ) : null}
          </section>
          <History profiles={live} today={today} />
        </>
      )}
      <ChargeProfileDialog
        open={dialog.open}
        onOpenChange={(open) => setDialog((current) => ({ ...current, open }))}
        editing={dialog.editing}
        source={latest}
        latestStart={latest ? monthOf(latest.valid_from) : null}
      />
      <ConfirmDialog
        open={confirming !== null}
        onOpenChange={(open) => {
          if (!open) setConfirming(null);
        }}
        variant="default"
        title={CHARGE_PROFILE_TEXTS.confirmTitle(confirming ? formatCompetence(confirming.valid_from) : "")}
        description={CHARGE_PROFILE_TEXTS.confirmBody}
        cancelLabel={CHARGE_PROFILE_TEXTS.confirmBack}
        confirmLabel={CHARGE_PROFILE_TEXTS.confirm}
        pendingLabel="Salvando…"
        codes={["profile_confirmed", "profile_superseded", "conflict"]}
        codeHints={{
          profile_superseded: (
            <Button type="button" variant="outline" className="mt-2 text-foreground" onClick={() => void profiles.refetch()}>
              {REFRESH_LABEL}
            </Button>
          ),
          conflict: (
            <Button type="button" variant="outline" className="mt-2 text-foreground" onClick={() => void profiles.refetch()}>
              {REFRESH_LABEL}
            </Button>
          ),
        }}
        onConfirm={async () => {
          if (!confirming) return;
          const target =
            profiles.data?.find((profile) => !profile.superseded && profile.valid_from === confirming.valid_from) ?? confirming;
          await confirm.mutateAsync(target.id);
          notify.success(CHARGE_PROFILE_TEXTS.confirmed);
        }}
      />
    </div>
  );
}

export function ChargeProfilePage() {
  const canRead = useCan(PAYROLL_READ);
  return canRead ? <ChargeProfileContent /> : <ForbiddenState />;
}
