"use client";

import { Cctv, Plus, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { DataTablePagination } from "@/components/shared/data-table-pagination";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { usePaginationParams } from "@/lib/list-params";

import { useCameraAccess } from "../api/access";
import { CAMERAS_PAGE_SIZE, useCameras, type Camera } from "../api/cameras";
import { NEW_CAMERA_PATH } from "../lib/paths";
import { clockTime } from "../lib/status";
import { FAILURES_BEFORE_ERROR, useFailureStreak } from "../lib/use-failure-streak";
import { useTickingNow } from "../lib/use-ticking-now";
import { CameraTile, menuTriggerId } from "./camera-tile";
import { CamerasUnavailableState } from "./cameras-unavailable-state";
import { RemoveCameraDialog } from "./remove-camera-dialog";
import { RotateKeyFlow } from "./rotate-key-dialog";

export const CAMERAS_TEXTS = {
  title: "Câmeras",
  description: "O status de cada câmera atualiza sozinho.",
  create: "Cadastrar câmera",
  gridName: "Câmeras da companhia",
  emptyTitle: "Nenhuma câmera cadastrada",
  emptyCreate: "Cadastre uma câmera para ver a imagem dela ao vivo aqui. O sistema mostra a URL para colar no painel da câmera.",
  emptyRead: "Nenhuma câmera foi cadastrada nesta companhia ainda.",
  retrying: "Não foi possível atualizar o status. Tentando de novo…",
  updatedAt: (time: string) => `Atualizado às ${time}`,
};

const PAGE_SIZES = [CAMERAS_PAGE_SIZE] as const;

function CreateCameraLink({ className }: { className?: string }) {
  return (
    <Button asChild className={className}>
      <Link href={NEW_CAMERA_PATH}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        {CAMERAS_TEXTS.create}
      </Link>
    </Button>
  );
}

function SkeletonTiles() {
  return (
    <ul aria-hidden="true" className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3 2xl:grid-cols-4">
      {[0, 1, 2].map((index) => (
        <li key={index} className={index === 2 ? "flex flex-col gap-3 rounded-lg border p-4 max-sm:hidden" : "flex flex-col gap-3 rounded-lg border p-4"}>
          <Skeleton className="h-5 w-2/3" />
          <Skeleton className="h-4 w-1/2" />
          <Skeleton className="h-5 w-20" />
          <Skeleton className="h-9 w-full" />
        </li>
      ))}
    </ul>
  );
}

function CamerasGrid() {
  const access = useCameraAccess();
  const pagination = usePaginationParams();
  const cameras = useCameras(pagination.page);
  const streak = useFailureStreak(cameras);
  const now = useTickingNow();
  const [rotating, setRotating] = useState<Camera | null>(null);
  const [removing, setRemoving] = useState<Camera | null>(null);
  const [rotatedId, setRotatedId] = useState<string | null>(null);

  const error = cameras.error;
  if (isApiError(error) && error.status === 403) return <ForbiddenState />;
  if (isApiError(error) && error.status === 404) return <CamerasUnavailableState />;

  const data = cameras.data;
  const stale = data !== undefined && streak >= FAILURES_BEFORE_ERROR;
  const primary = access.create ? <CreateCameraLink className="max-sm:h-11 max-sm:w-full" /> : null;
  const refetch = () => void cameras.refetch();

  let body;
  if (!data && cameras.isPending) {
    body = <SkeletonTiles />;
  } else if (!data) {
    body = <ErrorAlert message={errorMessage(error)} onRetry={refetch} />;
  } else if (data.data.length === 0 && data.meta.total === 0) {
    body = (
      <EmptyState
        icon={Cctv}
        headingLevel={2}
        title={CAMERAS_TEXTS.emptyTitle}
        description={access.create ? CAMERAS_TEXTS.emptyCreate : CAMERAS_TEXTS.emptyRead}
        action={access.create ? <CreateCameraLink className="max-sm:h-11 max-sm:w-full" /> : null}
      />
    );
  } else {
    body = (
      <div className="flex flex-col gap-4">
        {stale ? (
          <ErrorAlert message={errorMessage(error)} onRetry={refetch} />
        ) : streak > 0 ? (
          <Alert variant="warning" role="status">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{CAMERAS_TEXTS.retrying}</AlertDescription>
          </Alert>
        ) : null}
        <ul aria-label={CAMERAS_TEXTS.gridName} className="grid items-start gap-4 sm:grid-cols-2 lg:grid-cols-3 2xl:grid-cols-4">
          {data.data.map((camera) => (
            <CameraTile
              key={camera.id}
              camera={camera}
              now={now}
              access={{ watch: access.watch, update: access.update, remove: access.remove }}
              onRotate={() => {
                setRotatedId(camera.id);
                setRotating(camera);
              }}
              onRemove={() => setRemoving(camera)}
            />
          ))}
        </ul>
        {data.meta.total > CAMERAS_PAGE_SIZE ? (
          <DataTablePagination
            page={pagination.page}
            perPage={CAMERAS_PAGE_SIZE}
            total={data.meta.total}
            pageSizes={PAGE_SIZES}
            onPageChange={pagination.setPage}
            onPerPageChange={() => undefined}
          />
        ) : null}
      </div>
    );
  }

  return (
    <div className="flex flex-col">
      <PageHeader
        title={CAMERAS_TEXTS.title}
        count={data ? <span className="tabular-nums">{data.meta.total}</span> : null}
        description={
          <>
            {CAMERAS_TEXTS.description}
            {stale ? <span className="block text-sm">{CAMERAS_TEXTS.updatedAt(clockTime(cameras.dataUpdatedAt))}</span> : null}
          </>
        }
        primaryAction={primary}
      />
      {body}
      <RotateKeyFlow
        camera={rotating}
        open={rotating !== null}
        onOpenChange={(open) => {
          if (!open) setRotating(null);
        }}
        onRemoved={refetch}
        onRefresh={refetch}
        returnFocus={() => (rotatedId ? document.getElementById(menuTriggerId(rotatedId)) : null)}
      />
      <RemoveCameraDialog
        camera={removing}
        open={removing !== null}
        onOpenChange={(open) => {
          if (!open) setRemoving(null);
        }}
        onRemoved={refetch}
        onRefresh={refetch}
      />
    </div>
  );
}

export function CamerasPage() {
  const access = useCameraAccess();
  return access.read || access.watch ? <CamerasGrid /> : <ForbiddenState />;
}
