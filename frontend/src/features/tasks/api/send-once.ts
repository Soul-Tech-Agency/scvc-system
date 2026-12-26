import { isApiError } from "@/lib/api/api-error";
import { isEarlierRecordError, type useRegisterKey } from "@/lib/api/register-key";

export type RetryKey = ReturnType<typeof useRegisterKey>;

export async function sendOnce<T>(
  { send, renew }: RetryKey,
  request: (header: { "Idempotency-Key": string }) => Promise<T>,
): Promise<T> {
  try {
    return await send((key) => request({ "Idempotency-Key": key }));
  } catch (error) {
    if (isApiError(error) && isEarlierRecordError(error.code)) renew();
    throw error;
  }
}
