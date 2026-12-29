import { useCallback, useState } from "react";
import { createPortal } from "react-dom";
import { useSession } from "../store";
import { t } from "../i18n";

/** «Назад» над страницей: стоит на месте, а страница растворяется под ним.
 *  Живёт рядом с .content, а не внутри: иначе маска .content растворила бы и саму кнопку. */
export function PageBackButton({ onClick }: { onClick: () => void }) {
  const { lang } = useSession();
  const [host, setHost] = useState<Element | null>(null);
  const spaceRef = useCallback((el: HTMLDivElement | null) => setHost(el?.closest(".app-main") ?? null), []);

  return (
    <>
      <div ref={spaceRef} className="page-back-space" />
      {host &&
        createPortal(
          <div className="page-back">
            <button type="button" className="btn-back-pill" onClick={onClick} title={t(lang, "common.back")}>
              {t(lang, "common.back")}
            </button>
          </div>,
          host,
        )}
    </>
  );
}
