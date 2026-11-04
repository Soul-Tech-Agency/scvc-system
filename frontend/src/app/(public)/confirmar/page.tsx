import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ConfirmCodeFromUrl } from "@/features/auth/components/confirm-code-form";

export const metadata: Metadata = { title: "Digite o código" };

export default function ConfirmPage() {
  return (
    <FreshPage>
      <ConfirmCodeFromUrl />
    </FreshPage>
  );
}
