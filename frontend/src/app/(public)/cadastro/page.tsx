import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { SignUpFromUrl } from "@/features/party/components/sign-up-form";

export const metadata: Metadata = { title: "Criar conta" };

export default function SignUpPage() {
  return (
    <FreshPage>
      <SignUpFromUrl />
    </FreshPage>
  );
}
