import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { SignInFromUrl } from "@/features/auth/components/sign-in-form";

export const metadata: Metadata = { title: "Entrar" };

export default function SignInPage() {
  return (
    <FreshPage>
      <SignInFromUrl />
    </FreshPage>
  );
}
