import { useRouter } from "next/navigation";

import { useRegisterOutcome } from "@/lib/use-register-outcome";

export function useFormRouter() {
  const router = useRouter();
  const { hasLeft } = useRegisterOutcome();
  return {
    push: (href: string) => {
      if (!hasLeft()) router.push(href);
    },
  };
}
