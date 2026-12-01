import { useCallback, useState } from "react";
import type { ToastAction } from "./storeTypes";

let toastTimer: number | undefined;

export function useToastState() {
  const [toast, setToast] = useState<string | null>(null);
  const [toastError, setToastError] = useState(false);
  const [toastAction, setToastAction] = useState<ToastAction | null>(null);

  const dismissToast = useCallback(() => {
    if (toastTimer) window.clearTimeout(toastTimer);
    setToast(null);
    setToastAction(null);
  }, []);

  const showToast = useCallback(
    (message: string, error = false, durationMs = 3500, action?: ToastAction) => {
      setToast(message);
      setToastError(error);
      setToastAction(action ?? null);
      if (toastTimer) window.clearTimeout(toastTimer);
      toastTimer = window.setTimeout(() => {
        setToast(null);
        setToastAction(null);
      }, durationMs);
    },
    [],
  );

  return {
    toast,
    toastError,
    toastAction,
    showToast,
    dismissToast,
  };
}
