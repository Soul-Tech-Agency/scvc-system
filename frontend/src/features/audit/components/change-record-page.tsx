"use client";

import { EyeOff } from "lucide-react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { errorMessage, isApiError } from "@/lib/api/api-error";

import { useChangeRecord } from "../api/change-records";
import type { ChangeRecord } from "../api/types";
import { recordName } from "../lib/audit-fields";
import { actionLabel, entityLabel } from "../lib/audit-labels";
import { CHANGE_RECORDS_PATH, CHANGE_RECORDS_TITLE, changeRecordsHref, requestChangesHref } from "../lib/audit-params";
import { ActorName } from "./actor-name";
import { AssistantDetail } from "./assistant-detail";
import { ChangeDiff } from "./change-diff";
import { RecordNameValue } from "./field-value";
import { SupportData } from "./support-data";
import { TextLink } from "@/components/shared/text-link";

const TRAIL = [{ label: CHANGE_RECORDS_TITLE, href: CHANGE_RECORDS_PATH }] as const;
const PAGE_TITLE = "Alteração";

function RecordValue({ record }: { record: ChangeRecord }) {
  const name = recordName(record.before, record.after);
  if (!name) return <>{entityLabel(record.entity, record.action)}</>;
  return (
    <>
      {entityLabel(record.entity, record.action)}
      {" · "}
      <RecordNameValue name={name} />
    </>
  );
}

function WhoAndWhen({ record, meId }: { record: ChangeRecord; meId: string | null }) {
  return (
    <section aria-labelledby="quem-e-quando" className="flex flex-col gap-4">
      <h2 id="quem-e-quando" className="text-lg font-semibold tracking-tight">
        Quem e quando
      </h2>
      <LabeledValueList>
        <LabeledValue label="Quando" value={<DateTime value={record.occurred_at} format="seconds" />} />
        <LabeledValue label="Quem fez" value={<ActorName actor={record} meId={meId} />} />
        <AssistantDetail connectionId={record.assistant_connection_id} listPath={CHANGE_RECORDS_PATH} />
        <LabeledValue label="Ação" value={actionLabel(record.action)} />
        <LabeledValue label="Registro" value={<RecordValue record={record} />} />
        {record.anonymized_at ? (
          <LabeledValue
            label="Dados pessoais"
            value={
              <span className="flex flex-col gap-1">
                <span className="inline-flex items-center gap-1">
                  <EyeOff aria-hidden="true" className="size-4 shrink-0" />
                  <span>
                    Anonimizados em <DateTime value={record.anonymized_at} format="seconds" />
                  </span>
                </span>
                <span className="text-sm text-muted-foreground">
                  A pessoa a quem esses dados pertencem foi apagada do sistema.
                </span>
              </span>
            }
          />
        ) : null}
      </LabeledValueList>
    </section>
  );
}

function Related({ record }: { record: ChangeRecord }) {
  return (
    <section aria-labelledby="relacionado" className="flex flex-col gap-3">
      <h2 id="relacionado" className="text-lg font-semibold tracking-tight">
        Relacionado
      </h2>
      <ul className="flex flex-col gap-2">
        {record.request_id ? (
          <li>
            <TextLink href={requestChangesHref(record.request_id, record.occurred_at)} className="inline-block max-md:py-3">
              Ver as outras alterações desta mesma requisição
            </TextLink>
          </li>
        ) : null}
        <li>
          <TextLink
            href={changeRecordsHref({ entidade: record.entity, registro: record.entity_id })}
            className="inline-block max-md:py-3"
          >
            Ver o histórico deste registro
          </TextLink>
        </li>
      </ul>
    </section>
  );
}

function DetailSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-8 w-64 max-w-full" />
      {Array.from({ length: 4 }, (_, index) => (
        <Skeleton key={index} className="h-6" />
      ))}
      <Skeleton className="h-32" />
    </div>
  );
}

function ChangeRecordDetail({ id }: { id: string }) {
  const meId = useMe().data?.id ?? null;
  const record = useChangeRecord(id);

  if (record.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current={PAGE_TITLE} />
        </div>
        <DetailSkeleton />
      </div>
    );
  }
  if (isApiError(record.error) && record.error.status === 403) return <ForbiddenState />;
  if (isApiError(record.error) && record.error.status === 404) {
    return <NotFoundState listName="o registro de alterações" listHref={CHANGE_RECORDS_PATH} />;
  }
  if (!record.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={PAGE_TITLE} breadcrumb={<PageBreadcrumb trail={TRAIL} current={PAGE_TITLE} />} />
        <ErrorAlert message={errorMessage(record.error)} onRetry={() => void record.refetch()} />
      </div>
    );
  }

  const data = record.data;
  const title = actionLabel(data.action);

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader title={title} className="pb-0" breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />} />
      <WhoAndWhen record={data} meId={meId} />
      <ChangeDiff before={data.before} after={data.after} />
      <Related record={data} />
      <SupportData record={data} />
    </div>
  );
}

export function ChangeRecordPage({ id }: { id: string }) {
  const canRead = useCan("change_record:read");
  return canRead ? <ChangeRecordDetail id={id} /> : <ForbiddenState />;
}
