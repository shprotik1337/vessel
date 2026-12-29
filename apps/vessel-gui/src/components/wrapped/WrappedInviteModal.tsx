import { useEffect } from "react";
import { createPortal } from "react-dom";
import { useSession } from "../../store";
import { KawarpBackground } from "../fullscreen/KawarpBackground";
import "./wrapped.css";

interface WrappedInviteModalProps {
  year: number;
  coverUrl?: string | null;
  onOpenWrapped: () => void;
  onDismiss: () => void;
}

export function WrappedInviteModal({
  year,
  coverUrl,
  onOpenWrapped,
  onDismiss,
}: WrappedInviteModalProps) {
  const { lang } = useSession();

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onDismiss();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [onDismiss]);

  return createPortal(
    <div
      className="wrapped-invite-backdrop"
      role="dialog"
      aria-modal="true"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onDismiss();
      }}
    >
      <div className="wrapped-invite-card">
        {coverUrl && (
          <div className="wrapped-invite-kawarp">
            <KawarpBackground coverUrl={coverUrl} deferMs={40} />
          </div>
        )}
        <div className="wrapped-invite-scrim" />
        <div style={{ position: "relative", zIndex: 2 }}>
          <div
            style={{
              display: "inline-block",
              padding: "5px 13px",
              borderRadius: 999,
              background: "rgba(255,255,255,0.12)",
              backdropFilter: "blur(20px)",
              fontSize: 11.5,
              fontWeight: 800,
              letterSpacing: "0.09em",
              marginBottom: 16,
            }}
          >
            VESSEL · ИТОГИ {year}
          </div>
          <h2 style={{ fontSize: 28, fontWeight: 900, margin: "0 0 10px", letterSpacing: "-0.03em" }}>
            {lang === "ru"
              ? `Хочешь посмотреть итоги ${year}?`
              : `Ready for your ${year} Wrapped?`}
          </h2>
          <p
            style={{
              fontSize: 14.5,
              lineHeight: 1.52,
              color: "rgba(255,255,255,0.76)",
              margin: "0 0 24px",
            }}
          >
            {lang === "ru"
              ? "Мы собрали твои главные треки, исполнителей, жанры и минуты в Vessel — всё под твою музыку."
              : "We gathered your top songs, artists, genres, and minutes listened in Vessel — set to your music."}
          </p>
          <div style={{ display: "flex", gap: 10, justifyContent: "center" }}>
            <button type="button" className="wrapped-secondary-btn" onClick={onDismiss}>
              {lang === "ru" ? "Позже" : "Later"}
            </button>
            <button type="button" className="wrapped-primary-btn" onClick={onOpenWrapped}>
              {lang === "ru" ? "Смотреть итоги" : "Open Wrapped"}
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body,
  );
}
