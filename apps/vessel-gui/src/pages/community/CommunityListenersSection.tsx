import {
  UserAvatar,
  formatDurationBadge,
  formatPlays,
} from "../../components/UserAvatar";
import { TierBadge } from "../../components/AccountPlanBadge";
import { StyledUserName } from "../../components/StyledUserName";
import type { Lang } from "../../i18n";
import type { ListenerEntry } from "../../api/types";
import { CommunityListenersSkeleton } from "./CommunitySkeletons";
import anim from "../RoomTransitions.module.css";

export interface CommunityListenersSectionProps {
  loading: boolean;
  hasOverview: boolean;
  allTime: ListenerEntry[];
  monthly: ListenerEntry[];
  myAllTime: ListenerEntry | null;
  myMonthly: ListenerEntry | null;
  myUserId: string | null;
  lang: Lang;
  onOpenUserProfile: (userId: string) => void;
}

export function CommunityListenersSection({
  loading,
  hasOverview,
  allTime,
  monthly,
  myAllTime,
  myMonthly,
  myUserId,
  lang,
  onOpenUserProfile,
}: CommunityListenersSectionProps) {
  const showMyAllTimePinned = Boolean(
    myAllTime && !allTime.some((e) => e.user.id === myAllTime.user.id),
  );
  const showMyMonthlyPinned = Boolean(
    myMonthly && !monthly.some((e) => e.user.id === myMonthly.user.id),
  );

  const renderLeaderboardRow = (entry: ListenerEntry, isPinnedSelf = false) => (
    <button
      key={`${entry.user.id}${isPinnedSelf ? "-self" : ""}`}
      type="button"
      className={`comm-listener-row${isPinnedSelf ? " pinned-self" : ""}`}
      onClick={() => onOpenUserProfile(entry.user.id)}
    >
      <span className="comm-listener-rank">{entry.rank}</span>
      <UserAvatar user={entry.user} size={38} showOnline />
      <div className="comm-listener-info">
        <div className="comm-listener-name">
          <StyledUserName user={entry.user} />
          {entry.user.id === myUserId && (
            <span className="comm-you-badge">{lang === "ru" ? "Вы" : "You"}</span>
          )}
          <TierBadge badge={entry.user.plan_badge} compact />
        </div>
        <div className="comm-listener-sub">
          {isPinnedSelf
            ? lang === "ru"
              ? `Вы на ${entry.rank} месте, ${formatPlays(entry.play_count, lang)}`
              : `Ranked #${entry.rank}, ${formatPlays(entry.play_count, lang)}`
            : formatPlays(entry.play_count, lang)}
        </div>
      </div>
      <span className="comm-listener-hours">
        {formatDurationBadge(entry.total_played_ms, lang)}
      </span>
    </button>
  );

  return (
    <section className="comm-section">
      <div className="comm-section-head">
        <h2 className="comm-section-title">
          {lang === "ru" ? "Слушатели" : "Listeners"}
        </h2>
      </div>

      <div className="comm-listeners-card">
        <div className="comm-listeners-col">
          <div className="comm-listeners-col-title">
            {lang === "ru" ? "За всё время" : "All time"}
          </div>
          {loading && !hasOverview ? (
            <CommunityListenersSkeleton />
          ) : allTime.length === 0 ? (
            <div className="comm-listeners-empty">
              {lang === "ru" ? "Пока нет данных" : "No stats yet"}
            </div>
          ) : (
            <div className={anim.commSectionIn}>
              {allTime.map((entry) => renderLeaderboardRow(entry, false))}
              {showMyAllTimePinned && myAllTime && renderLeaderboardRow(myAllTime, true)}
            </div>
          )}
        </div>

        <div className="comm-listeners-col">
          <div className="comm-listeners-col-title">
            {lang === "ru" ? "Месячные слушатели" : "Monthly listeners"}
          </div>
          {loading && !hasOverview ? (
            <CommunityListenersSkeleton />
          ) : monthly.length === 0 ? (
            <div className="comm-listeners-empty">
              {lang === "ru" ? "Пока нет данных" : "No stats yet"}
            </div>
          ) : (
            <div className={anim.commSectionIn}>
              {monthly.map((entry) => renderLeaderboardRow(entry, false))}
              {showMyMonthlyPinned && myMonthly && renderLeaderboardRow(myMonthly, true)}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
