import type { Metadata } from "next";

import { SignInFromUrl } from "@/features/auth/components/sign-in-form";

export const metadata: Metadata = { title: "Entrar" };

export default function SignInPage() {
  return <SignInFromUrl />;
}
