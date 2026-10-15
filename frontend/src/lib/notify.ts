import { toast } from "sonner";

export const SUCCESS_TOAST_DURATION = 5_000;

export const notify = {
  success(message: string) {
    return toast.success(message, { duration: SUCCESS_TOAST_DURATION });
  },
  info(message: string) {
    return toast.info(message, { duration: SUCCESS_TOAST_DURATION });
  },
  error(message: string) {
    return toast.error(message, {
      duration: Number.POSITIVE_INFINITY,
      closeButton: true,
    });
  },
};
