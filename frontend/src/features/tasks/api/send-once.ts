import { useRef } from "react";

import { isApiError } from "@/lib/api/api-error";
import { isEarlierRecordError, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";

type Header = { "Idempotency-Key": string };

export type SendOnce = <T extends { alreadySaved: boolean }>(
  text: string,
  request: (header: Header) => Promise<T>,
) => Promise<T>;

export function useSendOnce(path: string, taskId: string) {
  const { send, renew } = useRegisterKey(path, taskId);
  const refusedText = useRef<string | null>(null);

  const registerAsNew = () => {
    refusedText.current = null;
    renew();
  };

  const sendOnce: SendOnce = async (text, request) => {
    if (refusedText.current !== null && refusedText.current !== text) registerAsNew();
    try {
      const saved = await send(async (key) => refuseUnexpectedRepeat(await request({ "Idempotency-Key": key })));
      refusedText.current = null;
      return saved;
    } catch (error) {
      if (isApiError(error) && isEarlierRecordError(error.code)) refusedText.current = text;
      throw error;
    }
  };

  return { sendOnce, registerAsNew };
}
