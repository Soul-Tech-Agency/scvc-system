"use client";

import { Settings, Video } from "lucide-react";
import { useEffect, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { SectionNav } from "@/components/shared/section-nav";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { focusPageHeading } from "@/lib/focus-page-heading";

import { useCameraAccess } from "../api/access";
import { useCamera, useCamerasProbe, type Camera } from "../api/cameras";
import { CAMERAS_PATH, cameraConfigHref, cameraHref } from "../lib/paths";
import { cameraState, statusLine } from "../lib/status";
import { useFailureStreak } from "../lib/use-failure-streak";
import { useTickingNow } from "../lib/use-ticking-now";
import { CameraConfigTab } from "./camera-config-tab";
import { CameraLiveTab } from "./camera-live-tab";
import { CameraStatusBadge } from "./camera-status";
import { CamerasUnavailableState } from "./cameras-unavailable-state";
import type { PlayerConnectors } from "./live-player";

export const CAMERA_PAGE_TEXTS = {
  cameras: "Câmeras",
  listName: "câmeras",
  nav: "Páginas da câmera",
  live: "Ao vivo",
  config: "Configuração",
  online: "A câmera ficou online.",
  offline: "A câmera ficou offline.",
  removed: "Esta câmera foi removida.",
};

export type CameraTab = "live" | "config";

function is404(error: unknown): boolean {
  return isApiError(error) && error.status === 404;
}

function Breadcrumb({ current }: { current: string }) {
  return <PageBreadcrumb trail={[{ label: CAMERA_PAGE_TEXTS.cameras, href: CAMERAS_PATH }]} current={current} />;
}

function LoadingCamera() {
  return (
    <div aria-busy="true" className="flex flex-col gap-4">
      <Breadcrumb current="" />
      <Skeleton className="h-8 w-48" />
      <Skeleton className="h-5 w-24" />
      <Skeleton className="h-10 w-64" />
      <Skeleton className="aspect-video w-full" />
      <div className="flex flex-col gap-2">
        <Skeleton className="h-5 w-40" />
        <Skeleton className="h-5 w-40" />
        <Skeleton className="h-5 w-40" />
      </div>
    </div>
  );
}

function FirstReadNotFound() {
  const probe = useCamerasProbe(true);
  if (probe.isPending) return <LoadingCamera />;
  if (is404(probe.error)) return <CamerasUnavailableState />;
  return <NotFoundState listName={CAMERA_PAGE_TEXTS.listName} listHref={CAMERAS_PATH} />;
}

function RemovedWhileOpen() {
  useEffect(() => {
    focusPageHeading();
  }, []);
  return (
    <>
      <NotFoundState listName={CAMERA_PAGE_TEXTS.listName} listHref={CAMERAS_PATH} />
      <p aria-live="polite" className="sr-only">
        {CAMERA_PAGE_TEXTS.removed}
      </p>
    </>
  );
}

function useStatusAnnouncement(camera: Camera | undefined): string {
  const state = camera ? cameraState(camera.status) : null;
  const [seen, setSeen] = useState<{ state: string | null; text: string }>({ state, text: "" });
  if (state !== seen.state) {
    const text =
      seen.state === null || state === null ? "" : state === "online" ? CAMERA_PAGE_TEXTS.online : state === "offline" ? CAMERA_PAGE_TEXTS.offline : "";
    setSeen({ state, text });
    return text;
  }
  return seen.text;
}

function CameraContent({ id, tab, connectors }: { id: string; tab: CameraTab; connectors?: PlayerConnectors }) {
  const camera = useCamera(id);
  const streak = useFailureStreak(camera);
  const now = useTickingNow();
  const announcement = useStatusAnnouncement(camera.data);
  const refresh = () => void camera.refetch();
  const reload = async () => {
    const { data: fresh, error } = await camera.refetch();
    if (!error) return fresh;
    if (!is404(error)) notify.error(errorMessage(error));
  };

  if (camera.isLoadingError && isApiError(camera.error) && camera.error.status === 403) return <ForbiddenState />;
  if (is404(camera.error)) return camera.data ? <RemovedWhileOpen /> : <FirstReadNotFound />;
  if (!camera.data && camera.isPending) return <LoadingCamera />;
  if (!camera.data) {
    return (
      <div className="flex flex-col gap-4">
        <Breadcrumb current="" />
        <ErrorAlert message={errorMessage(camera.error)} onRetry={refresh} />
      </div>
    );
  }

  const data = camera.data;
  const line = statusLine(data.status, now);
  const description = [data.location, line].filter(Boolean).join(" · ");
  return (
    <div className="flex flex-col">
      <PageHeader
        title={data.name}
        badges={<CameraStatusBadge status={data.status} />}
        description={description || null}
        breadcrumb={<Breadcrumb current={data.name} />}
      />
      <SectionNav
        label={CAMERA_PAGE_TEXTS.nav}
        links={[
          { href: cameraHref(id), label: CAMERA_PAGE_TEXTS.live, icon: Video },
          { href: cameraConfigHref(id), label: CAMERA_PAGE_TEXTS.config, icon: Settings },
        ]}
      />
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      {tab === "live" ? (
        <CameraLiveTab
          camera={data}
          streak={streak}
          updatedAt={camera.dataUpdatedAt}
          onRemoved={refresh}
          onRefresh={refresh}
          connectors={connectors}
        />
      ) : (
        <CameraConfigTab camera={data} onRefresh={refresh} onReload={reload} />
      )}
    </div>
  );
}

export function CameraPage({ id, tab, connectors }: { id: string; tab: CameraTab; connectors?: PlayerConnectors }) {
  const access = useCameraAccess();
  return access.read || access.watch ? <CameraContent id={id} tab={tab} connectors={connectors} /> : <ForbiddenState />;
}
