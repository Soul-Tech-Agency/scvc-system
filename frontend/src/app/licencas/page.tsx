import { readFileSync } from "node:fs";
import { join } from "node:path";

import type { Metadata } from "next";

import { ThirdPartyLicensesPage } from "@/features/finance/documents/components/third-party-licenses-page";
import { LICENSES_PAGE_TITLE } from "@/features/finance/documents/lib/third-party-licenses";

export const metadata: Metadata = { title: LICENSES_PAGE_TITLE };

function licenseFile(name: string): string {
  return readFileSync(join(process.cwd(), "public", "licenses", name), "utf8");
}

export default function LicensesRoute() {
  return <ThirdPartyLicensesPage lgplText={licenseFile("lgpl-3.0.txt")} gplText={licenseFile("gpl-3.0.txt")} />;
}
