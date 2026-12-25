import { useEffect, useEffectEvent, useRef } from "react";

import { useSidebar } from "@/components/ui/sidebar";

export function useFocusBackWhenMenuCloses(focusBack: () => void) {
  const { openMobile } = useSidebar();
  const wasOpen = useRef(false);
  const onClose = useEffectEvent(focusBack);

  useEffect(() => {
    if (openMobile) {
      wasOpen.current = true;
      return;
    }
    if (!wasOpen.current) return;
    wasOpen.current = false;
    onClose();
  }, [openMobile]);
}
