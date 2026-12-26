import type { Lang } from "../i18n";

/** Сбой загрузки: отличается от «пусто», чтобы человек не решил, что данных нет. */
export function LoadError({ lang, onRetry }: { lang: Lang; onRetry: () => void }) {
  const ru = lang === "ru";
  return (
    <div className="empty" role="alert">
      <div className="t1">{ru ? "Не удалось загрузить" : "Couldn't load"}</div>
      <div className="t2">
        {ru ? "Проверьте подключение и попробуйте ещё раз." : "Check your connection and try again."}
      </div>
      <button type="button" className="sett-btn-secondary" style={{ marginTop: 12 }} onClick={onRetry}>
        {ru ? "Повторить" : "Retry"}
      </button>
    </div>
  );
}
