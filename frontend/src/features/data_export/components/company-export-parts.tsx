import { CheckCircle2, CircleAlert, FileX, Hourglass, type LucideIcon } from "lucide-react";

import { FileDownloadLink } from "@/components/shared/download-button";
import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";
import { formatDate } from "@/lib/formatters";
import { formatFileSize } from "@/lib/files";

import {
  companyExportDownloadPath,
  type CompanyExport,
  type CompanyExportStatus,
} from "../api/company-exports";
import {
  COMPANY_EXPORTS_TEXTS,
  COMPANY_EXPORT_BADGE_LABELS,
  downloadName,
  expiredText,
} from "./company-export-texts";

const BADGES: Readonly<
  Record<CompanyExportStatus | "refused", { variant: StatusBadgeVariant; icon: LucideIcon }>
> = {
  building: { variant: "info", icon: Hourglass },
  ready: { variant: "success", icon: CheckCircle2 },
  expired: { variant: "secondary", icon: FileX },
  refused: { variant: "destructive", icon: CircleAlert },
};

export function CompanyExportBadge({ item }: { item: CompanyExport }) {
  const situation = item.refusal ? "refused" : item.status;
  const { variant, icon } = BADGES[situation];
  return <StatusBadge variant={variant} icon={icon} label={COMPANY_EXPORT_BADGE_LABELS[situation]} />;
}

export function statusLine(item: CompanyExport): string | null {
  if (item.refusal) return item.refusal;
  if (item.status === "building") return COMPANY_EXPORTS_TEXTS.building;
  if (item.status === "expired" && item.expires_at) return expiredText(formatDate(item.expires_at));
  return null;
}

export function CompanyExportDownloadLink({
  item,
  className,
}: {
  item: CompanyExport;
  className?: string;
}) {
  const size = item.size_bytes == null ? null : formatFileSize(item.size_bytes);
  return (
    <FileDownloadLink path={companyExportDownloadPath(item.id)} size="sm" className={className}>
      <span aria-hidden="true">{COMPANY_EXPORTS_TEXTS.download}</span>
      <span className="sr-only">{downloadName(item.company_name, size)}</span>
    </FileDownloadLink>
  );
}
