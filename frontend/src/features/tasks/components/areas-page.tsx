"use client";

import { Info, Plus } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan, useCanAny } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCount } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { useAreas, useSectors, type Area, type Sector } from "../api/areas";
import { NEW_SECTOR_PATH, OBSERVATIONS_PATH, auditHref, frequencyText, personName, sectorHref } from "../lib/labels";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { AreaDialog, RemoveAreaDialog, RemoveSectorDialog } from "./area-dialog";
import { AreaFirstUse } from "./area-first-use";
import { TextLink } from "@/components/shared/text-link";

export const AREAS_DESCRIPTION =
  "As áreas organizam as tarefas e a vistoria. Cada setor diz quem cuida dele e de quantos em quantos dias é visitado.";
export const AREAS_READ_ONLY = "Você pode ver as áreas e os setores, mas não pode alterá-los.";
export const NO_CARETAKER = "Sem responsável";
export const NO_SECTOR_IN_AREA = "Nenhum setor nesta área.";

const SECTOR_PERMISSIONS = ["sector:create", "sector:update", "sector:delete"] as const;

function areaCountText(count: number): string {
  return count === 1 ? "1 área" : `${formatCount(count)} áreas`;
}

function sectorCountText(count: number): string {
  return count === 1 ? "1 setor" : `${formatCount(count)} setores`;
}

function newSectorHref(areaId?: string): string {
  return areaId ? `${NEW_SECTOR_PATH}?area=${areaId}` : NEW_SECTOR_PATH;
}

function Caretakers({ sector }: { sector: Sector }) {
  if (sector.caretakers.length === 0) return <span className="text-muted-foreground">{NO_CARETAKER}</span>;
  return <>{sector.caretakers.map(personName).join(", ")}</>;
}

function useSectorEntries() {
  const canUpdate = useCan("sector:update");
  const canSeeObservations = useCan("observation:read");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("sector:delete");
  return (sector: Sector, onRemove: () => void): MenuEntry[] => [
    { kind: "link", label: canUpdate ? "Editar" : "Ver", href: sectorHref(sector.id) },
    ...(canSeeObservations
      ? [{ kind: "link" as const, label: "Ver observações", href: `${OBSERVATIONS_PATH}?setor=${sector.id}` }]
      : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("sector", sector.id) }] : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: onRemove }] : []),
  ];
}

function useAreaEntries() {
  const canCreate = useCan("sector:create");
  const canUpdate = useCan("sector:update");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("sector:delete");
  return (area: Area, open: (dialog: "rename" | "remove") => void): MenuEntry[] => [
    ...(canUpdate ? [{ kind: "action" as const, label: "Renomear", onSelect: () => open("rename") }] : []),
    ...(canCreate ? [{ kind: "link" as const, label: "Cadastrar setor", href: newSectorHref(area.id) }] : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("area", area.id) }] : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: () => open("remove") }] : []),
  ];
}

function AreaSection({
  area,
  sectors,
  areaEntries,
  sectorEntries,
}: {
  area: Area;
  sectors: Sector[];
  areaEntries: MenuEntry[];
  sectorEntries: (sector: Sector) => MenuEntry[];
}) {
  const canCreate = useCan("sector:create");
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const headingId = `area-${area.id}`;
  const count = sectors.length === 0 ? "Nenhum setor" : sectorCountText(sectors.length);
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-3">
        <h2 id={headingId} className="flex flex-wrap items-baseline gap-x-3 text-lg font-semibold">
          {area.name}
          <span className="text-sm font-normal text-muted-foreground">{count}</span>
        </h2>
        <ActionsMenu label={`Ações da área ${area.name}`} entries={areaEntries} />
      </div>
      {sectors.length === 0 ? (
        <div className="flex flex-wrap items-center gap-x-3 text-sm text-muted-foreground">
          <p>{NO_SECTOR_IN_AREA}</p>
          {canCreate ? (
            <Button asChild variant="link" className="px-0 max-md:h-11">
              <Link href={newSectorHref(area.id)}>Cadastrar setor</Link>
            </Button>
          ) : null}
        </div>
      ) : isDesktop ? (
        <div className="rounded-lg border">
          <Table>
            <TableCaption className="sr-only">{`Setores de ${area.name}`}</TableCaption>
            <TableHeader>
              <TableRow>
                <TableHead>Setor</TableHead>
                <TableHead>Responsáveis</TableHead>
                <TableHead>Vistoria</TableHead>
                <TableHead>O que olhar</TableHead>
                <TableHead className="text-right">
                  <span className="sr-only">Ações</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {sectors.map((sector) => (
                <TableRow key={sector.id}>
                  <TableCell className="whitespace-normal">
                    <TextLink href={sectorHref(sector.id)}>{sector.name}</TextLink>
                  </TableCell>
                  <TableCell className="whitespace-normal">
                    <Caretakers sector={sector} />
                  </TableCell>
                  <TableCell>{frequencyText(sector.frequency_days)}</TableCell>
                  <TableCell className="max-w-80 whitespace-normal">
                    <span className="line-clamp-2">{sector.what_to_look_at ?? ""}</span>
                  </TableCell>
                  <TableCell className="text-right">
                    <ActionsMenu label={`Ações do setor ${sector.name}`} entries={sectorEntries(sector)} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label={`Setores de ${area.name}`} className="flex flex-col divide-y rounded-lg border">
          {sectors.map((sector) => (
            <li key={sector.id} className="flex items-start justify-between gap-3 p-3">
              <div className="flex min-w-0 flex-col gap-1">
                <TextLink href={sectorHref(sector.id)} className="self-start">
                  {sector.name}
                </TextLink>
                <span className="text-sm text-muted-foreground">
                  Responsáveis: <Caretakers sector={sector} />
                </span>
                <span className="text-sm text-muted-foreground">{frequencyText(sector.frequency_days)}</span>
              </div>
              <ActionsMenu label={`Ações do setor ${sector.name}`} entries={sectorEntries(sector)} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function AreasSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-8">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: 2 }, (_, section) => (
        <div key={section} className="flex flex-col gap-3">
          <Skeleton className="h-6 w-48" />
          {Array.from({ length: 3 }, (_, row) => (
            <Skeleton key={row} className="h-10" />
          ))}
        </div>
      ))}
    </div>
  );
}

type AreaDialogState = { kind: "new" } | { kind: "rename" | "remove"; area: Area } | null;

export function AreasPage() {
  const canCreate = useCan("sector:create");
  const canChange = useCanAny(SECTOR_PERMISSIONS);
  const areas = useAreas();
  const sectors = useSectors();
  const areaEntriesFor = useAreaEntries();
  const sectorEntriesFor = useSectorEntries();
  const [areaDialog, setAreaDialog] = useState<AreaDialogState>(null);
  const [sectorTarget, setSectorTarget] = useState<Sector | null>(null);
  const [removingSector, setRemovingSector] = useState(false);
  const [removed, setRemoved] = useState(false);

  const areaRows = areas.data?.data ?? [];
  const sectorRows = sectors.data?.data ?? [];
  const loaded = areas.data !== undefined && sectors.data !== undefined;
  const hasAreas = areaRows.length > 0;
  const error = areas.error ?? sectors.error;
  const fetching = areas.isFetching || sectors.isFetching;

  const afterRemoval = (event: Event) => {
    if (!removed) return;
    event.preventDefault();
    setRemoved(false);
    focusPageHeading();
  };

  const newArea = canCreate && loaded ? (
    <Button type="button" variant={hasAreas ? "outline" : "default"} onClick={() => setAreaDialog({ kind: "new" })} className="max-sm:h-11 max-sm:w-full">
      {hasAreas ? null : <Plus aria-hidden="true" data-icon="inline-start" />}
      Nova área
    </Button>
  ) : null;
  const newSector =
    canCreate && hasAreas ? (
      <Button asChild className="max-sm:h-11 max-sm:w-full">
        <Link href={NEW_SECTOR_PATH}>
          <Plus aria-hidden="true" data-icon="inline-start" />
          Novo setor
        </Link>
      </Button>
    ) : null;

  let body;
  if (!loaded && error) {
    body = (
      <ErrorAlert
        message={errorMessage(error)}
        onRetry={() => {
          void areas.refetch();
          void sectors.refetch();
        }}
      />
    );
  } else if (!loaded) {
    body = <AreasSkeleton />;
  } else if (!hasAreas) {
    body = <AreaFirstUse />;
  } else {
    body = (
      <div aria-busy={fetching || undefined} className={cn("flex flex-col gap-8", fetching && "opacity-60")}>
        {areaRows.map((area) => (
          <AreaSection
            key={area.id}
            area={area}
            sectors={sectorRows.filter((sector) => sector.area.id === area.id)}
            areaEntries={areaEntriesFor(area, (kind) => setAreaDialog({ kind, area }))}
            sectorEntries={(sector) =>
              sectorEntriesFor(sector, () => {
                setRemoved(false);
                setSectorTarget(sector);
                setRemovingSector(true);
              })
            }
          />
        ))}
      </div>
    );
  }

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Áreas e setores"
        count={loaded && hasAreas ? `${areaCountText(areaRows.length)} · ${sectorCountText(sectorRows.length)}` : undefined}
        description={AREAS_DESCRIPTION}
        actions={hasAreas ? newArea : null}
        primaryAction={hasAreas ? newSector : newArea}
      />
      {loaded && hasAreas && !canChange ? (
        <Alert variant="info" role="status" className="mb-6">
          <Info aria-hidden="true" />
          <AlertDescription>{AREAS_READ_ONLY}</AlertDescription>
        </Alert>
      ) : null}
      {body}
      <AreaDialog
        open={areaDialog?.kind === "new" || areaDialog?.kind === "rename"}
        onOpenChange={(open) => {
          if (!open) setAreaDialog(null);
        }}
        area={areaDialog?.kind === "rename" ? areaDialog.area : null}
      />
      <RemoveAreaDialog
        area={areaDialog?.kind === "remove" ? areaDialog.area : null}
        open={areaDialog?.kind === "remove"}
        onOpenChange={(open) => {
          if (!open) setAreaDialog(null);
        }}
        onRemoved={() => setRemoved(true)}
        onCloseAutoFocus={afterRemoval}
      />
      <RemoveSectorDialog
        sector={sectorTarget}
        open={removingSector}
        onOpenChange={setRemovingSector}
        onRemoved={() => setRemoved(true)}
        onCloseAutoFocus={afterRemoval}
      />
    </div>
  );
}
