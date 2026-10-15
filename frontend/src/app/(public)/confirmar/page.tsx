import type { Metadata } from "next";

import { ConfirmCodeFromUrl } from "@/features/auth/components/confirm-code-form";

export const metadata: Metadata = { title: "Digite o código" };

export default function ConfirmPage() {
  return <ConfirmCodeFromUrl />;
}
