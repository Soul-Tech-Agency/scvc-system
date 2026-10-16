import type { Metadata } from "next";

import { CodesRedirect } from "@/features/weighing/components/codes-redirect";

export const metadata: Metadata = { title: "Códigos da balança" };

export default function CodesRoute() {
  return <CodesRedirect />;
}
