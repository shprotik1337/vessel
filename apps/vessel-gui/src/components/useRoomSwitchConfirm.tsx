import { useState } from "react";
import { useRoom, useSession } from "../store";
import { ConfirmModal } from "./Modal";

/**
 * Вход в чужую комнату закрывает свою для всех гостей, поэтому хозяину сначала задаём вопрос.
 * `guard(join, target)` — target это id или код комнаты, куда идут (свою не переспрашиваем).
 */
export function useRoomSwitchConfirm() {
  const { activeRoom } = useRoom();
  const { accountState, lang } = useSession();
  const [pending, setPending] = useState<(() => void | Promise<void>) | null>(null);
  const ru = lang === "ru";
  const myUserId = accountState?.kind === "authenticated" ? String(accountState.user_id) : null;

  const guard = (join: () => void | Promise<void>, target: string) => {
    const own = activeRoom?.summary;
    const hosting = Boolean(own && myUserId !== null && String(own.owner.id) === myUserId);
    if (!hosting || target === own?.id || target === own?.code) {
      void join();
      return;
    }
    setPending(() => join);
  };

  const modal = pending ? (
    <ConfirmModal
      lang={lang}
      title={ru ? "Закрыть свою комнату?" : "Close your room?"}
      text={
        ru
          ? `Комната «${activeRoom?.summary.title ?? ""}» закроется для всех гостей.`
          : `Your room "${activeRoom?.summary.title ?? ""}" will close for all guests.`
      }
      confirmText={ru ? "Закрыть и войти" : "Close and join"}
      onConfirm={async () => {
        await pending();
        setPending(null);
      }}
      onClose={() => setPending(null)}
    />
  ) : null;

  return { guard, modal };
}
