"use client";

import { SearchX } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { KindGate } from "@/components/shared/kind-gate";
import { LoadingState } from "@/components/shared/loading-state";
import { Button } from "@/components/ui/button";
import type { CompanyKind } from "@/lib/navigation";

import { cameraFeature, usePermissionCatalog } from "../api/access";
import { CamerasUnavailableState } from "./cameras-unavailable-state";

export const MONITORING_KINDS: readonly CompanyKind[] = ["farm", "grain_merchant"];

export const UNKNOWN_ROUTE_TEXTS = {
  title: "Página não encontrada",
  description: "Confira o endereço ou volte ao início.",
  home: "Ir para o início",
};

function UnknownRoute() {
  return (
    <EmptyState
      icon={SearchX}
      title={UNKNOWN_ROUTE_TEXTS.title}
      description={UNKNOWN_ROUTE_TEXTS.description}
      headingLevel={1}
      action={
        <Button asChild>
          <Link href="/">{UNKNOWN_ROUTE_TEXTS.home}</Link>
        </Button>
      }
    />
  );
}

function FeatureGate({ children }: { children: ReactNode }) {
  const catalog = usePermissionCatalog();
  if (catalog.isPending) return <LoadingState rows={3} mobileRows={2} />;
  if (catalog.isLoadingError) return <ErrorState onRetry={() => void catalog.refetch()} />;
  const feature = cameraFeature(catalog.data);
  if (feature === "off") return <UnknownRoute />;
  if (feature === "not_configured") return <CamerasUnavailableState />;
  return children;
}

export function CamerasGate({ children }: { children: ReactNode }) {
  return (
    <KindGate kinds={MONITORING_KINDS}>
      <FeatureGate>{children}</FeatureGate>
    </KindGate>
  );
}
