import Link from "next/link";

import { LinkedText } from "@/components/shared/external-link";
import { TextLink } from "@/components/shared/text-link";
import { formatCalendarDate } from "@/lib/formatters";

import type { TimelineEntry } from "../api/timeline";
import { observationHref, taskHref } from "../lib/labels";
import { SmallPreview } from "./attachment-preview";
import { ObservationSituationBadge } from "./task-badges";

const SEE = "Ver";
const PREVIEWS = 4;

export function ObservationOf({
  id,
  observation,
  linksTask = true,
}: {
  id: string;
  observation: NonNullable<TimelineEntry["observation"]>;
  linksTask?: boolean;
}) {
  const place = [observation.sector?.name, observation.point].filter(Boolean).join(" · ");
  const files = observation.attachments.length;
  const opened = observation.opened_task;
  const openedText = opened ? `Abriu a tarefa nº ${opened.number}` : null;
  return (
    <>
      <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
        <ObservationSituationBadge situation={observation.situation} />
        {place ? <span className="wrap-anywhere">{place}</span> : null}
      </div>
      <p className="line-clamp-3">
        <LinkedText text={observation.text} />
      </p>
      {files > 0 ? (
        <>
          <p className="text-sm text-muted-foreground">{`Fotos e vídeos (${files})`}</p>
          <Link href={observationHref(id)} aria-hidden="true" tabIndex={-1} className="flex gap-2 self-start">
            {observation.attachments.slice(0, PREVIEWS).map((attachment) => (
              <SmallPreview key={attachment.id} observationId={id} attachment={attachment} />
            ))}
          </Link>
        </>
      ) : null}
      {opened && linksTask ? (
        <TextLink href={taskHref(opened.id)} className="self-start text-sm">
          {openedText}
        </TextLink>
      ) : null}
      {opened && !linksTask ? <p className="text-sm">{openedText}</p> : null}
      <TextLink
        href={observationHref(id)}
        aria-label={`${SEE} a observação de ${formatCalendarDate(observation.date)}`}
        className="self-start text-sm"
      >
        {SEE}
      </TextLink>
    </>
  );
}
