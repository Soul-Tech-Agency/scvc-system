import type { Metadata } from "next";

import { SignUpFromUrl } from "@/features/party/components/sign-up-form";

export const metadata: Metadata = { title: "Criar conta" };

export default function SignUpPage() {
  return <SignUpFromUrl />;
}
