import type { Lang } from "../../i18n";
import type { RoomTrackSuggestion } from "../../api/types";

export function RoomSuggestionActions({
  suggestion,
  canControl,
  lang,
  onDecide,
}: {
  suggestion: RoomTrackSuggestion;
  canControl: boolean;
  lang: Lang;
  onDecide: (suggestion: RoomTrackSuggestion, approve: boolean, playImmediately: boolean) => Promise<void>;
}) {
  if (suggestion.status === "approved") {
    return (
      <span className="room-sugg-status approved">
        {lang === "ru" ? "Одобрен" : "Approved"}
      </span>
    );
  }
  if (suggestion.status === "rejected") {
    return (
      <span className="room-sugg-status rejected">
        {lang === "ru" ? "Отклонён" : "Rejected"}
      </span>
    );
  }
  if (!canControl) {
    return (
      <span className="room-sugg-status pending">
        {lang === "ru" ? "Ожидает" : "Pending"}
      </span>
    );
  }
  const isCollection = Boolean(
    suggestion.collection_title || (suggestion.tracks && suggestion.tracks.length > 1),
  );
  return (
    <div className="room-sugg-actions">
      <button
        type="button"
        className="comm-mini-btn accept"
        onClick={() => void onDecide(suggestion, true, false)}
        title={
          isCollection
            ? lang === "ru"
              ? "Добавить альбом в очередь воспроизведения"
              : "Add album to playback queue"
            : lang === "ru"
              ? "Добавить следующим в очередь"
              : "Play next"
        }
      >
        {lang === "ru" ? "Одобрить" : "Approve"}
      </button>
      <button
        type="button"
        className="comm-mini-btn"
        onClick={() => void onDecide(suggestion, true, true)}
        title={
          isCollection
            ? lang === "ru"
              ? "Включить альбом прямо сейчас"
              : "Play album now"
            : lang === "ru"
              ? "Включить прямо сейчас"
              : "Play now"
        }
      >
        {lang === "ru" ? "Сейчас" : "Play now"}
      </button>
      <button
        type="button"
        className="comm-mini-btn decline"
        onClick={() => void onDecide(suggestion, false, false)}
      >
        ✕
      </button>
    </div>
  );
}
