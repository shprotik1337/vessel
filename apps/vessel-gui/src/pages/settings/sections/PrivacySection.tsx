import { useEffect, useState } from "react";
import { useSession, useToastActions } from "../../../store";
import * as api from "../../../api/commands";
import type { ProfilePrivacySettings } from "../../../api/types";
import styles from "./PrivacySection.module.css";

const DEFAULT_PRIVACY: ProfilePrivacySettings = {
  online_status: "everyone",
  activity: "everyone",
  friends_count: "everyone",
  profile_stats: "everyone",
  activity_dates: "everyone",
  friend_requests: "everyone",
  showcase: "everyone",
};

type PrivacyKey = keyof ProfilePrivacySettings;

interface PrivacyRowConfig {
  key: PrivacyKey;
  titleRu: string;
  titleEn: string;
  descRu: string;
  descEn: string;
  options: ReadonlyArray<{ value: string; labelRu: string; labelEn: string }>;
}

const STANDARD_OPTIONS = [
  { value: "everyone", labelRu: "Все", labelEn: "Everyone" },
  { value: "friends", labelRu: "Друзья", labelEn: "Friends" },
  { value: "nobody", labelRu: "Никто", labelEn: "Nobody" },
] as const;

const FRIEND_REQUEST_OPTIONS = [
  { value: "everyone", labelRu: "Все", labelEn: "Everyone" },
  { value: "friends_of_friends", labelRu: "Друзья друзей", labelEn: "Friends of friends" },
  { value: "nobody", labelRu: "Никто", labelEn: "Nobody" },
] as const;

const PRIVACY_ROWS: readonly PrivacyRowConfig[] = [
  {
    key: "online_status",
    titleRu: "Онлайн статус",
    titleEn: "Online status",
    descRu: "Видно ли другим, что вы сейчас в сети",
    descEn: "Whether others can see when you are online",
    options: STANDARD_OPTIONS,
  },
  {
    key: "activity",
    titleRu: "Активность",
    titleEn: "Activity",
    descRu: "Статус и текущий трек",
    descEn: "Your status and currently playing track",
    options: STANDARD_OPTIONS,
  },
  {
    key: "friends_count",
    titleRu: "Количество друзей",
    titleEn: "Friends count",
    descRu: "Кто видит, сколько у вас друзей",
    descEn: "Who can see how many friends you have",
    options: STANDARD_OPTIONS,
  },
  {
    key: "profile_stats",
    titleRu: "Статистика профиля",
    titleEn: "Profile statistics",
    descRu: "Что и сколько вы слушали",
    descEn: "Your listening hours, top tracks and artists",
    options: STANDARD_OPTIONS,
  },
  {
    key: "showcase",
    titleRu: "Витрина и любимые артисты",
    titleEn: "Showcase & favorite artists",
    descRu: "Закреплённые треки, плейлисты и любимые артисты в профиле",
    descEn: "Pinned tracks, playlists and favorite artists on your profile",
    options: STANDARD_OPTIONS,
  },
  {
    key: "activity_dates",
    titleRu: "Даты активности",
    titleEn: "Activity dates",
    descRu: "Когда вы зарегистрировались на платформе",
    descEn: "When you joined Vessel",
    options: STANDARD_OPTIONS,
  },
  {
    key: "friend_requests",
    titleRu: "Заявки в друзья",
    titleEn: "Friend requests",
    descRu: "Кто может позвать вас в друзья",
    descEn: "Who can send you a friend request",
    options: FRIEND_REQUEST_OPTIONS,
  },
];

export function PrivacySection() {
  const { accountState, lang } = useSession();
  const { showToast } = useToastActions();
  const ru = lang === "ru";

  const isAuth = accountState?.kind === "authenticated";
  const [settings, setSettings] = useState<ProfilePrivacySettings>(DEFAULT_PRIVACY);
  const [loading, setLoading] = useState(false);
  const [savingKey, setSavingKey] = useState<PrivacyKey | null>(null);

  useEffect(() => {
    if (!isAuth) return;
    let cancelled = false;
    setLoading(true);
    api
      .authGetPrivacy()
      .then((res) => {
        if (!cancelled) setSettings({ ...DEFAULT_PRIVACY, ...res });
      })
      .catch((err) => {
        if (!cancelled) {
          const msg = String(err);
          if (!msg.includes("[404]")) {
            showToast(msg, true);
          }
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [isAuth, showToast]);

  const handleSelect = async (key: PrivacyKey, value: string) => {
    if (!isAuth || savingKey) return;
    if (settings[key] === value) return;
    const prev = settings;
    const next: ProfilePrivacySettings = { ...settings, [key]: value };
    setSettings(next);
    setSavingKey(key);
    try {
      const confirmed = await api.authUpdatePrivacy(next);
      setSettings({ ...DEFAULT_PRIVACY, ...confirmed });
      window.dispatchEvent(new CustomEvent("vessel:profile-updated"));
    } catch (err) {
      setSettings(prev);
      showToast(String(err), true);
    } finally {
      setSavingKey(null);
    }
  };

  return (
    <div>
      <div className="sett-page-header">
        <h1 className="sett-page-title">{ru ? "Приватность" : "Privacy"}</h1>
        <p className="sett-page-sub">
          {ru
            ? "Управляйте тем, что видят другие пользователи в вашем профиле и сообществе."
            : "Control what other users can see on your profile and in community."}
        </p>
      </div>

      {!isAuth ? (
        <div className="sett-group-card">
          <div className={styles.emptyState}>
            {ru
              ? "Войдите в аккаунт Vessel, чтобы управлять настройками приватности."
              : "Sign in to your Vessel account to manage privacy settings."}
          </div>
        </div>
      ) : (
        <div className="sett-group-card">
          <div className={styles.privacyList}>
            {PRIVACY_ROWS.map((row) => {
              const current = settings[row.key];
              return (
                <div key={row.key} className={styles.privacyRow}>
                  <div className={styles.privacyInfo}>
                    <div className={styles.privacyTitle}>{ru ? row.titleRu : row.titleEn}</div>
                    <div className={styles.privacyDesc}>{ru ? row.descRu : row.descEn}</div>
                  </div>
                  <div className={styles.pillGroup} role="radiogroup" aria-label={ru ? row.titleRu : row.titleEn}>
                    {row.options.map((opt) => {
                      const active = current === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          role="radio"
                          aria-checked={active}
                          disabled={loading || savingKey !== null}
                          className={`${styles.pillBtn} ${active ? styles.pillBtnActive : ""}`}
                          onClick={() => void handleSelect(row.key, opt.value)}
                        >
                          {ru ? opt.labelRu : opt.labelEn}
                        </button>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
