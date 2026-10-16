import type { Metadata } from "next";

import { AccountCreatePage } from "@/features/finance/components/account-form";

export const metadata: Metadata = { title: "Nova conta" };

export default function AccountCreateRoute() {
  return <AccountCreatePage />;
}
