"use client";

import { EllipsisVertical, KeyRound, Mic, Play, TriangleAlert, type LucideIcon } from "lucide-react";
import Link from "next/link";

import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useMediaQuery } from "@/lib/use-media-query";

import type { Camera } from "../api/cameras";
import { codecLabel } from "../lib/status";
import { cameraConfigHref, cameraHref } from "../lib/paths";
import { CameraStatus } from "./camera-status";

export const TILE_TEXTS = {
  watch: "Assistir",
  watchName: (name: string) => `Assistir ${name}`,
  menuName: (name: string) => `Mais ações da câmera ${name}`,
  config: "Configuração",
  viewConfig: "Ver configuração",
  rotate: "Gerar nova chave",
  remove: "Remover câmera",
  noLocation: "local não informado",
  codecRefused: (codec: string) => `Envio recusado: ${codec}`,
  keyRefused: "Envio recusado: chave errada",
  refused: "Envio recusado",
  microphone: "Microfone ligado",
};

export type TileAccess = { watch: boolean; update: boolean; remove: boolean };

type Notice = { icon: LucideIcon; text: string };

export function tileNotices(camera: Camera): Notice[] {
  const notices: Notice[] = [];
  const rejection = camera.last_rejection;
  if (rejection) {
    if (rejection.reason === "codec_not_supported") {
      notices.push({ icon: TriangleAlert, text: rejection.codec ? TILE_TEXTS.codecRefused(codecLabel(rejection.codec)) : TILE_TEXTS.refused });
    } else if (rejection.reason === "invalid_credential") {
      notices.push({ icon: KeyRound, text: TILE_TEXTS.keyRefused });
    } else {
      notices.push({ icon: TriangleAlert, text: TILE_TEXTS.refused });
    }
  }
  if (camera.audio_detected) notices.push({ icon: Mic, text: TILE_TEXTS.microphone });
  return notices;
}

export function menuTriggerId(id: string): string {
  return `camera-menu-${id}`;
}

function TileMenu({
  camera,
  access,
  onRotate,
  onRemove,
}: {
  camera: Camera;
  access: TileAccess;
  onRotate: () => void;
  onRemove: () => void;
}) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button id={menuTriggerId(camera.id)} type="button" variant="ghost" size="icon" aria-label={TILE_TEXTS.menuName(camera.name)} className="max-md:size-11">
          <EllipsisVertical aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto min-w-52">
        <DropdownMenuItem asChild className="max-md:min-h-11">
          <Link href={cameraConfigHref(camera.id)}>{access.update ? TILE_TEXTS.config : TILE_TEXTS.viewConfig}</Link>
        </DropdownMenuItem>
        {access.update ? (
          <DropdownMenuItem className="max-md:min-h-11" onSelect={onRotate}>
            {TILE_TEXTS.rotate}
          </DropdownMenuItem>
        ) : null}
        {access.remove ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem variant="destructive" className="max-md:min-h-11" onSelect={onRemove}>
              {TILE_TEXTS.remove}
            </DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

export function CameraTile({
  camera,
  now,
  access,
  onRotate,
  onRemove,
}: {
  camera: Camera;
  now: number;
  access: TileAccess;
  onRotate: () => void;
  onRemove: () => void;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const notices = tileNotices(camera);
  const menu = <TileMenu camera={camera} access={access} onRotate={onRotate} onRemove={onRemove} />;
  return (
    <li className="flex flex-col gap-3 rounded-lg border p-4">
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 flex-col gap-1">
          <h2 className="text-base font-semibold">
            <Link href={cameraHref(camera.id)} title={camera.name} className="line-clamp-2 wrap-anywhere hover:underline focus-visible:rounded-sm focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
              {camera.name}
            </Link>
          </h2>
          {camera.location ? (
            <p className="truncate text-sm text-muted-foreground">{camera.location}</p>
          ) : (
            <p className="text-sm text-muted-foreground">
              <span aria-hidden="true">—</span>
              <span className="sr-only">{TILE_TEXTS.noLocation}</span>
            </p>
          )}
        </div>
        {isDesktop ? null : menu}
      </div>
      <CameraStatus status={camera.status} now={now} />
      {notices.length > 0 ? (
        <ul className="flex flex-col gap-1">
          {notices.map((notice) => (
            <li key={notice.text} className="flex items-start gap-2 text-sm">
              <notice.icon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warning" />
              <span>{notice.text}</span>
            </li>
          ))}
        </ul>
      ) : null}
      <div className="mt-auto flex items-center gap-2">
        {access.watch ? (
          <Button asChild variant="outline" className="h-11 flex-1 md:h-9">
            <Link href={cameraHref(camera.id)} aria-label={TILE_TEXTS.watchName(camera.name)}>
              <Play aria-hidden="true" data-icon="inline-start" />
              {TILE_TEXTS.watch}
            </Link>
          </Button>
        ) : null}
        {isDesktop ? menu : null}
      </div>
    </li>
  );
}
