import { CircleHelp, Wifi, WifiOff } from "lucide-react";

import { StatusBadge } from "@/components/shared/status-badge";
import { cn } from "@/lib/utils";

import type { CameraStatus } from "../api/cameras";
import { cameraState, spokenStatus, statusLine } from "../lib/status";

export const STATUS_TEXTS = {
  online: "Online",
  offline: "Offline",
  unknown: "Status desconhecido",
};

export function CameraStatusBadge({ status, className }: { status: CameraStatus; className?: string }) {
  const state = cameraState(status);
  if (state === "online") return <StatusBadge variant="success" icon={Wifi} label={STATUS_TEXTS.online} className={className} />;
  if (state === "offline") return <StatusBadge variant="destructive" icon={WifiOff} label={STATUS_TEXTS.offline} className={className} />;
  return <StatusBadge variant="outline" icon={CircleHelp} label={STATUS_TEXTS.unknown} className={className} />;
}

export function CameraStatusLine({ status, now, className }: { status: CameraStatus; now: number; className?: string }) {
  const line = statusLine(status, now);
  if (!line) return null;
  return <span className={cn("tabular-nums", className)}>{line}</span>;
}

export function CameraStatus({ status, now }: { status: CameraStatus; now: number }) {
  return (
    <div className="flex flex-col items-start gap-1">
      <span className="sr-only">{spokenStatus(status, now)}</span>
      <div aria-hidden="true" className="flex flex-col items-start gap-1">
        <CameraStatusBadge status={status} />
        <CameraStatusLine status={status} now={now} className="text-base sm:text-sm" />
      </div>
    </div>
  );
}
