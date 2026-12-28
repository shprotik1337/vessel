import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../../api/commands";
import type { TrackRef, WrappedResponse } from "../../api/types";
import { resolveArtworkUrl, trackKey } from "../../lib/utils";
import { usePlaybackState, useSession, useToastActions } from "../../store";
import { renderWrappedPosterBlob } from "./wrappedPosterCanvas";
import "./wrapped.css";

interface WrappedModalProps {
  year?: number;
  onClose: () => void;
}

type SlideId =
  | "minutes"
  | "genres"
  | "track3"
  | "track2"
  | "track1"
  | "top20"
  | "albums"
  | "topArtist"
  | "topArtists"
  | "poster";

const SLIDE_PALETTES: Record<SlideId, { aura: string; accent: string }> = {
  minutes: {
    aura: "radial-gradient(circle at 20% 12%, #47f0ff 0%, #8338ec 35%, transparent 62%), radial-gradient(circle at 82% 88%, #d9f99d 0%, #fb7185 38%, transparent 65%)",
    accent: "#d9f99d",
  },
  genres: {
    aura: "radial-gradient(circle at 30% 10%, #22c55e 0%, #3b82f6 32%, transparent 58%), radial-gradient(circle at 75% 92%, #f43f5e 0%, #f59e0b 38%, transparent 62%)",
    accent: "#fda4af",
  },
  track3: {
    aura: "radial-gradient(circle at 50% 20%, #dc2626 0%, #7f1d1d 40%, transparent 72%)",
    accent: "#fca5a5",
  },
  track2: {
    aura: "radial-gradient(circle at 25% 15%, #38bdf8 0%, #ec4899 42%, transparent 66%), radial-gradient(circle at 80% 80%, #a3e635 0%, transparent 55%)",
    accent: "#fda4af",
  },
  track1: {
    aura: "radial-gradient(circle at 50% 8%, #22d3ee 0%, #fb923c 34%, #a855f7 62%, transparent 80%)",
    accent: "#fda4af",
  },
  top20: {
    aura: "radial-gradient(circle at 20% 10%, #fb7185 0%, #6366f1 42%, transparent 68%)",
    accent: "#fda4af",
  },
  albums: {
    aura: "radial-gradient(circle at 78% 26%, #6366f1 0%, #38bdf8 36%, transparent 66%), radial-gradient(circle at 18% 72%, #a855f7 0%, transparent 55%)",
    accent: "#a5b4fc",
  },
  topArtist: {
    aura: "radial-gradient(circle at 50% 25%, #818cf8 0%, #4c1d95 48%, transparent 76%)",
    accent: "#c4b5fd",
  },
  topArtists: {
    aura: "radial-gradient(circle at 50% 22%, #6366f1 0%, #312e81 48%, transparent 76%)",
    accent: "#c4b5fd",
  },
  poster: {
    aura: "radial-gradient(circle at 30% 15%, #a855f7 0%, #f43f5e 40%, transparent 68%), radial-gradient(circle at 80% 85%, #4ade80 0%, transparent 60%)",
    accent: "#fda4af",
  },
};

function formatMonthName(tsMs: number, lang: "ru" | "en"): string {
  try {
    return new Intl.DateTimeFormat(lang === "ru" ? "ru-RU" : "en-US", {
      month: "long",
    }).format(new Date(tsMs));
  } catch {
    return lang === "ru" ? "этом году" : "this year";
  }
}

function useCountUp(target: number, triggerKey: string, durationMs = 1100): number {
  const [val, setVal] = useState(0);
  useEffect(() => {
    let raf = 0;
    const start = performance.now();
    const tick = (now: number) => {
      const p = Math.min(1, (now - start) / durationMs);
      const eased = 1 - Math.pow(1 - p, 3);
      setVal(Math.round(target * eased));
      if (p < 1) {
        raf = requestAnimationFrame(tick);
      }
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [target, triggerKey, durationMs]);
  return val;
}

export function WrappedModal({ year = 2026, onClose }: WrappedModalProps) {
  const { lang } = useSession();
  const { playTracks, player } = usePlaybackState();
  const { showToast } = useToastActions();

  const [data, setData] = useState<WrappedResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [slideIdx, setSlideIdx] = useState(0);
  const [muted, setMuted] = useState(false);
  const [activeGenreIdx, setActiveGenreIdx] = useState(0);
  const [activeSlideTrack, setActiveSlideTrack] = useState<TrackRef | null>(null);
  const [exporting, setExporting] = useState(false);
  const [holoTilt, setHoloTilt] = useState({ rx: 0, ry: 0 });

  const lastPlayedKeyRef = useRef<string | null>(null);
  const playDebounceRef = useRef<number | null>(null);
  const wasPlayingBeforeRef = useRef<boolean>(player?.status === "playing");

  useEffect(() => {
    let alive = true;
    setLoading(true);
    setError(null);
    api
      .getUserWrapped(year)
      .then((resp) => {
        if (!alive) return;
        setData(resp);
      })
      .catch((err) => {
        if (!alive) return;
        setError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [year]);

  const slides: SlideId[] = useMemo(() => {
    if (!data || !data.eligible) return [];
    const list: SlideId[] = ["minutes"];
    if (data.top_genres.length > 0) list.push("genres");
    if (data.top_tracks.length >= 3) list.push("track3");
    if (data.top_tracks.length >= 2) list.push("track2");
    if (data.top_tracks.length >= 1) list.push("track1");
    if (data.top_tracks.length >= 4) list.push("top20");
    if (data.top_albums.length > 0) list.push("albums");
    if (data.top_artists.length >= 1) list.push("topArtist");
    if (data.top_artists.length >= 2) list.push("topArtists");
    list.push("poster");
    return list;
  }, [data]);

  const currentSlide: SlideId = slides[slideIdx] ?? "minutes";
  const palette = SLIDE_PALETTES[currentSlide] ?? SLIDE_PALETTES.minutes;

  const desiredTrackForSlide = useMemo<TrackRef | null>(() => {
    if (!data || !data.eligible) return null;
    switch (currentSlide) {
      case "minutes":
        return data.top_tracks[0]?.track ?? null;
      case "genres":
        return (
          data.top_genres[activeGenreIdx]?.sample_track ??
          data.top_tracks[activeGenreIdx]?.track ??
          data.top_tracks[0]?.track ??
          null
        );
      case "track3":
        return data.top_tracks[2]?.track ?? null;
      case "track2":
        return data.top_tracks[1]?.track ?? null;
      case "track1":
      case "top20":
        return data.top_tracks[0]?.track ?? null;
      case "albums":
        return data.top_albums[0]?.sample_track ?? data.top_tracks[0]?.track ?? null;
      case "topArtist":
        return data.top_artists[0]?.sample_track ?? data.top_tracks[0]?.track ?? null;
      case "topArtists":
        return (
          data.top_artists[1]?.sample_track ??
          data.top_artists[0]?.sample_track ??
          data.top_tracks[0]?.track ??
          null
        );
      case "poster":
        return data.top_tracks[0]?.track ?? null;
    }
  }, [data, currentSlide, activeGenreIdx]);

  const triggerPlayTrack = useCallback(
    (track: TrackRef | null, force = false) => {
      if (!track) return;
      setActiveSlideTrack(track);
      if (muted) return;
      const k = trackKey(track);
      if (!force && lastPlayedKeyRef.current === k) return;
      if (playDebounceRef.current) {
        window.clearTimeout(playDebounceRef.current);
      }
      playDebounceRef.current = window.setTimeout(() => {
        lastPlayedKeyRef.current = k;
        void playTracks([track], 0, false);
      }, force ? 20 : 240);
    },
    [muted, playTracks],
  );

  useEffect(() => {
    triggerPlayTrack(desiredTrackForSlide, false);
  }, [desiredTrackForSlide, triggerPlayTrack]);

  // Аккуратно ставим паузу при закрытии Wrapped, если до открытия музыка не играла
  const handleClose = useCallback(() => {
    if (playDebounceRef.current) {
      window.clearTimeout(playDebounceRef.current);
    }
    if (!wasPlayingBeforeRef.current && lastPlayedKeyRef.current) {
      void api.stopPlayback().catch(() => {});
    }
    onClose();
  }, [onClose]);

  const handleToggleMute = useCallback(() => {
    setMuted((prev) => {
      const next = !prev;
      if (next) {
        void api.stopPlayback().catch(() => {});
      } else if (activeSlideTrack) {
        lastPlayedKeyRef.current = null;
        void playTracks([activeSlideTrack], 0, false);
      }
      return next;
    });
  }, [activeSlideTrack, playTracks]);

  const goNext = useCallback(() => {
    setSlideIdx((i) => (i + 1 < slides.length ? i + 1 : i));
  }, [slides.length]);

  const goPrev = useCallback(() => {
    setSlideIdx((i) => (i > 0 ? i - 1 : 0));
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        handleClose();
      } else if (e.key === "ArrowRight" || e.key === " ") {
        if ((e.target as HTMLElement)?.tagName !== "BUTTON") {
          e.preventDefault();
          goNext();
        }
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        goPrev();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [handleClose, goNext, goPrev]);

  const totalMinutes = data ? Math.max(1, Math.round(data.total_listened_ms / 60_000)) : 0;
  const animatedMinutes = useCountUp(totalMinutes, `${currentSlide}-${totalMinutes}`);

  const handleDownloadPoster = async () => {
    if (!data || exporting) return;
    setExporting(true);
    try {
      const blob = await renderWrappedPosterBlob(data, lang === "ru" ? "ru" : "en");
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `vessel-wrapped-${data.year}.png`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      showToast(lang === "ru" ? "Постер сохранён в PNG" : "Poster saved as PNG");
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setExporting(false);
    }
  };

  const handleCopyPoster = async () => {
    if (!data || exporting) return;
    setExporting(true);
    try {
      const blob = await renderWrappedPosterBlob(data, lang === "ru" ? "ru" : "en");
      if (typeof ClipboardItem !== "undefined" && navigator.clipboard?.write) {
        await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
        showToast(lang === "ru" ? "Картинка скопирована в буфер" : "Poster copied to clipboard");
      } else {
        await handleDownloadPoster();
      }
    } catch {
      await handleDownloadPoster();
    } finally {
      setExporting(false);
    }
  };

  const renderTrackFact = (item: WrappedResponse["top_tracks"][number], isFirst: boolean) => {
    if (isFirst) {
      const monthStr = item.first_played_ms
        ? formatMonthName(item.first_played_ms, lang === "ru" ? "ru" : "en")
        : null;
      return lang === "ru" ? (
        <p className="wrapped-subtext">
          {monthStr ? (
            <>
              Впервые включил в <strong>{monthStr}</strong> и послушал{" "}
              <strong>{item.play_count}</strong> раз.
            </>
          ) : (
            <>
              Ты прослушал этот трек <strong>{item.play_count}</strong> раз за год.
            </>
          )}
        </p>
      ) : (
        <p className="wrapped-subtext">
          {monthStr ? (
            <>
              First played in <strong>{monthStr}</strong> and listened{" "}
              <strong>{item.play_count}</strong> times.
            </>
          ) : (
            <>
              You listened to this track <strong>{item.play_count}</strong> times this year.
            </>
          )}
        </p>
      );
    }
    if (item.max_streak_days >= 3) {
      return lang === "ru" ? (
        <p className="wrapped-subtext">
          Слушал <strong>{item.max_streak_days} дней подряд</strong> — это уже ритуал.
        </p>
      ) : (
        <p className="wrapped-subtext">
          You played this <strong>{item.max_streak_days} days in a row</strong>.
        </p>
      );
    }
    if (item.max_plays_in_day >= 2) {
      return lang === "ru" ? (
        <p className="wrapped-subtext">
          Включал <strong>{item.max_plays_in_day} раз за один день</strong> — точно попало в настроение.
        </p>
      ) : (
        <p className="wrapped-subtext">
          You played this <strong>{item.max_plays_in_day} times in a single day</strong>.
        </p>
      );
    }
    return lang === "ru" ? (
      <p className="wrapped-subtext">
        Прослушан <strong>{item.play_count}</strong> раз в этом году.
      </p>
    ) : (
      <p className="wrapped-subtext">
        Played <strong>{item.play_count}</strong> times this year.
      </p>
    );
  };

  const renderSlide = () => {
    if (loading) {
      return (
        <div className="wrapped-slide">
          <div className="wrapped-kicker">VESSEL · {year}</div>
          <div className="wrapped-hero-unit">
            {lang === "ru" ? "Собираем твои итоги..." : "Building your Wrapped..."}
          </div>
        </div>
      );
    }

    if (error) {
      return (
        <div className="wrapped-slide">
          <div className="wrapped-kicker">VESSEL · {year}</div>
          <p className="wrapped-subtext">{error}</p>
        </div>
      );
    }

    if (!data || !data.eligible) {
      return (
        <div className="wrapped-slide">
          <div className="wrapped-kicker">VESSEL · {year}</div>
          <div className="wrapped-hero-unit">
            {lang === "ru" ? "Пока мало прослушиваний" : "Not enough listening history yet"}
          </div>
          <p className="wrapped-subtext">
            {lang === "ru"
              ? "Послушай ещё немного треков в Vessel — и твои персональные итоги года появятся здесь."
              : "Listen to a few more tracks in Vessel and your personal year in review will appear here."}
          </p>
        </div>
      );
    }

    if (currentSlide === "minutes") {
      return (
        <div className="wrapped-slide" key="minutes">
          <div className="wrapped-kicker" style={{ color: palette.accent }}>
            {lang === "ru" ? `Твой ${data.year} в Vessel` : `Your ${data.year} in Vessel`}
          </div>
          <div className="wrapped-hero-number" style={{ color: palette.accent }}>
            {animatedMinutes.toLocaleString(lang === "ru" ? "ru-RU" : "en-US")}
          </div>
          <div className="wrapped-hero-unit" style={{ color: palette.accent }}>
            {lang === "ru" ? "минут прослушано" : "minutes listened"}
          </div>
          <p className="wrapped-subtext">
            {data.listener_top_percent != null ? (
              lang === "ru" ? (
                <>
                  Ты в <strong>топ {data.listener_top_percent}%</strong> слушателей Vessel ·{" "}
                  <strong>{data.total_plays}</strong> прослушиваний и{" "}
                  <strong>{data.unique_artists}</strong> артистов.
                </>
              ) : (
                <>
                  You&apos;re in the <strong>top {data.listener_top_percent}%</strong> of Vessel listeners ·{" "}
                  <strong>{data.total_plays}</strong> plays across{" "}
                  <strong>{data.unique_artists}</strong> artists.
                </>
              )
            ) : lang === "ru" ? (
              <>
                <strong>{data.total_plays}</strong> прослушиваний и{" "}
                <strong>{data.unique_tracks}</strong> разных треков.
              </>
            ) : (
              <>
                <strong>{data.total_plays}</strong> plays across{" "}
                <strong>{data.unique_tracks}</strong> unique tracks.
              </>
            )}
          </p>
        </div>
      );
    }

    if (currentSlide === "genres") {
      return (
        <div className="wrapped-slide" key="genres">
          <div className="wrapped-kicker" style={{ color: palette.accent }}>
            {lang === "ru" ? "Твои главные жанры" : "Your top genres"}
          </div>
          <div className="wrapped-genre-list">
            {data.top_genres.map((g, idx) => {
              const isActive = idx === activeGenreIdx;
              return (
                <button
                  key={g.id}
                  type="button"
                  className={`wrapped-genre-row${isActive ? " is-active" : ""}`}
                  onClick={() => {
                    setActiveGenreIdx(idx);
                    triggerPlayTrack(g.sample_track ?? data.top_tracks[idx]?.track ?? null, true);
                  }}
                >
                  <span className="wrapped-genre-num">{idx + 1}</span>
                  <div style={{ flex: 1 }}>
                    <div
                      className="wrapped-genre-name"
                      style={{ color: isActive ? "#ffffff" : palette.accent }}
                    >
                      {g.label}
                    </div>
                    {idx === 0 && (
                      <div className="wrapped-genre-hint">
                        {lang === "ru" ? "Нажми на жанр, чтобы переключить трек" : "Tap a genre to switch tracks"}
                      </div>
                    )}
                  </div>
                  <span style={{ opacity: isActive ? 1 : 0.65, fontSize: 15 }}>
                    {isActive ? "❚❚" : "▶"}
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      );
    }

    if (currentSlide === "track3" || currentSlide === "track2" || currentSlide === "track1") {
      const idx = currentSlide === "track3" ? 2 : currentSlide === "track2" ? 1 : 0;
      const item = data.top_tracks[idx];
      if (!item) return null;
      const cover = item.track.artwork_url ? resolveArtworkUrl(item.track.artwork_url) : "";
      return (
        <div className="wrapped-slide" key={currentSlide}>
          <div className="wrapped-track-cover-wrap">
            {cover ? (
              <img className="wrapped-track-cover" src={cover} alt={item.track.title} />
            ) : (
              <div
                className="wrapped-track-cover"
                style={{ background: "rgba(255,255,255,0.08)" }}
              />
            )}
          </div>
          <div className="wrapped-track-rank" style={{ color: palette.accent }}>
            {idx === 0
              ? lang === "ru"
                ? "Твой главный трек года"
                : "Your top song"
              : `#${idx + 1}`}
          </div>
          <h2 className="wrapped-track-title" style={{ color: palette.accent }}>
            {item.track.title}
          </h2>
          <p className="wrapped-track-artist">{item.track.artists.join(", ")}</p>
          {renderTrackFact(item, idx === 0)}
        </div>
      );
    }

    if (currentSlide === "top20") {
      return (
        <div className="wrapped-slide" key="top20">
          <div className="wrapped-kicker" style={{ color: palette.accent }}>
            {lang === "ru" ? `Топ треков ${data.year}` : `Top songs · ${data.year}`}
          </div>
          <div className="wrapped-top20-scroll">
            {data.top_tracks.map((item) => {
              const cover = item.track.artwork_url ? resolveArtworkUrl(item.track.artwork_url) : "";
              return (
                <button
                  key={`${item.rank}-${item.track.id}`}
                  type="button"
                  className="wrapped-top20-row"
                  onClick={() => triggerPlayTrack(item.track, true)}
                >
                  <span className="wrapped-top20-rank">{item.rank}</span>
                  {cover ? (
                    <img className="wrapped-top20-art" src={cover} alt="" />
                  ) : (
                    <div
                      className="wrapped-top20-art"
                      style={{ background: "rgba(255,255,255,0.08)" }}
                    />
                  )}
                  <div className="wrapped-top20-meta">
                    <div className="wrapped-top20-name">{item.track.title}</div>
                    <div className="wrapped-top20-artist">{item.track.artists.join(", ")}</div>
                  </div>
                  <span className="wrapped-top20-plays">{item.play_count}</span>
                </button>
              );
            })}
          </div>
        </div>
      );
    }

    if (currentSlide === "albums") {
      return (
        <div className="wrapped-slide" key="albums">
          <div className="wrapped-kicker" style={{ color: palette.accent }}>
            {lang === "ru" ? "Твои главные альбомы" : "Your top albums"}
          </div>
          <div className="wrapped-albums-collage">
            {data.top_albums.slice(0, 5).map((alb, i) => {
              const cover = alb.artwork_url ? resolveArtworkUrl(alb.artwork_url) : "";
              return (
                <div key={`${alb.title}-${i}`} className={`wrapped-album-tile pos-${i}`}>
                  {cover ? (
                    <img src={cover} alt={alb.title} />
                  ) : (
                    <div style={{ width: "100%", height: "100%", background: "rgba(255,255,255,0.1)" }} />
                  )}
                </div>
              );
            })}
          </div>
          <div className="wrapped-albums-list">
            {data.top_albums.slice(0, 5).map((alb) => (
              <button
                key={`${alb.rank}-${alb.title}`}
                type="button"
                className="wrapped-album-row"
                onClick={() => triggerPlayTrack(alb.sample_track ?? null, true)}
              >
                <span className="wrapped-genre-num">{alb.rank}</span>
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontSize: 18, fontWeight: 900, color: palette.accent }}>{alb.title}</div>
                  <div style={{ fontSize: 13.5, opacity: 0.72 }}>{alb.artist_name}</div>
                </div>
              </button>
            ))}
          </div>
        </div>
      );
    }

    if (currentSlide === "topArtist") {
      const top = data.top_artists[0];
      if (!top) return null;
      const mins = Math.max(1, Math.round(top.total_played_ms / 60_000));
      const art = top.artwork_url ? resolveArtworkUrl(top.artwork_url) : "";
      return (
        <div className="wrapped-slide" key="topArtist">
          <div className="wrapped-kicker" style={{ color: palette.accent }}>
            {lang === "ru" ? "Твой главный исполнитель" : "Your top artist"}
          </div>
          <p className="wrapped-subtext">
            {lang === "ru" ? (
              <>
                Ты провёл с ним <strong>{mins.toLocaleString("ru-RU")} минут</strong>
                {top.top_fan_percent != null ? (
                  <>
                    {" "}
                    и попал в <strong>топ {top.top_fan_percent}%</strong> слушателей в Vessel.
                  </>
                ) : (
                  "."
                )}
              </>
            ) : (
              <>
                You spent <strong>{mins.toLocaleString("en-US")} minutes</strong> together
                {top.top_fan_percent != null ? (
                  <>
                    , putting you in the <strong>top {top.top_fan_percent}%</strong> on Vessel.
                  </>
                ) : (
                  "."
                )}
              </>
            )}
          </p>
          <div
            className="wrapped-holo-card"
            style={{
              transform: `perspective(900px) rotateX(${holoTilt.rx}deg) rotateY(${holoTilt.ry}deg)`,
            }}
            onMouseMove={(e) => {
              const r = e.currentTarget.getBoundingClientRect();
              const nx = (e.clientX - r.left) / r.width - 0.5;
              const ny = (e.clientY - r.top) / r.height - 0.5;
              setHoloTilt({ rx: -ny * 12, ry: nx * 12 });
            }}
            onMouseLeave={() => setHoloTilt({ rx: 0, ry: 0 })}
          >
            <div className="wrapped-holo-shine" />
            <div style={{ fontSize: 11, fontWeight: 800, letterSpacing: "0.1em", opacity: 0.72 }}>
              VESSEL · {data.year} · #1 ARTIST
            </div>
            {art ? (
              <img className="wrapped-holo-avatar" src={art} alt={top.display_name} />
            ) : (
              <div
                className="wrapped-holo-avatar"
                style={{ background: "rgba(255,255,255,0.12)" }}
              />
            )}
            <div className="wrapped-holo-name">{top.display_name}</div>
            <div className="wrapped-holo-stats">
              <div>
                <div className="wrapped-holo-stat-label">
                  {lang === "ru" ? "Топ фанатов" : "Top fan %"}
                </div>
                <div className="wrapped-holo-stat-val">
                  {top.top_fan_percent != null ? `${top.top_fan_percent}%` : "#1"}
                </div>
              </div>
              <div>
                <div className="wrapped-holo-stat-label">
                  {lang === "ru" ? "Место в Vessel" : "Vessel Fan #"}
                </div>
                <div className="wrapped-holo-stat-val">#{top.global_fan_rank ?? 1}</div>
              </div>
            </div>
          </div>
        </div>
      );
    }

    if (currentSlide === "topArtists") {
      return (
        <div className="wrapped-slide" key="topArtists">
          <div className="wrapped-kicker" style={{ color: palette.accent }}>
            {lang === "ru" ? "Топ-5 исполнителей" : "Your top artists"}
          </div>
          <div className="wrapped-artists-bubbles">
            {data.top_artists.slice(0, 5).map((art, idx) => {
              const img = art.artwork_url ? resolveArtworkUrl(art.artwork_url) : "";
              return (
                <button
                  key={art.artist_norm}
                  type="button"
                  className={`wrapped-artist-bubble size-${idx}`}
                  onClick={() => triggerPlayTrack(art.sample_track ?? null, true)}
                  title={art.display_name}
                >
                  {img ? (
                    <img src={img} alt={art.display_name} />
                  ) : (
                    <div style={{ width: "100%", height: "100%", background: "rgba(255,255,255,0.1)" }} />
                  )}
                </button>
              );
            })}
          </div>
          <div className="wrapped-albums-list" style={{ maxWidth: 360 }}>
            {data.top_artists.slice(0, 5).map((art) => (
              <button
                key={`${art.rank}-${art.artist_norm}`}
                type="button"
                className="wrapped-album-row"
                onClick={() => triggerPlayTrack(art.sample_track ?? null, true)}
              >
                <span className="wrapped-genre-num">{art.rank}</span>
                <div style={{ fontSize: 21, fontWeight: 900, color: palette.accent }}>
                  {art.display_name}
                </div>
              </button>
            ))}
          </div>
        </div>
      );
    }

    // poster
    const posterCoverRaw =
      data.top_artists[0]?.artwork_url || data.top_tracks[0]?.track.artwork_url || null;
    const posterCover = posterCoverRaw ? resolveArtworkUrl(posterCoverRaw) : "";
    return (
      <div className="wrapped-slide" key="poster">
        <div className="wrapped-poster-preview">
          {posterCover && (
            <img className="wrapped-poster-cover" src={posterCover} alt="" />
          )}
          <div className="wrapped-poster-cols">
            <div>
              <div className="wrapped-poster-col-title">
                {lang === "ru" ? "Топ артистов" : "Top Artists"}
              </div>
              {data.top_artists.slice(0, 5).map((a) => (
                <div key={a.artist_norm} className="wrapped-poster-col-item" style={{ color: palette.accent }}>
                  {a.rank} {a.display_name}
                </div>
              ))}
            </div>
            <div>
              <div className="wrapped-poster-col-title">
                {lang === "ru" ? "Топ треков" : "Top Songs"}
              </div>
              {data.top_tracks.slice(0, 5).map((t) => (
                <div key={t.track.id} className="wrapped-poster-col-item" style={{ color: palette.accent }}>
                  {t.rank} {t.track.title}
                </div>
              ))}
            </div>
          </div>
          <div className="wrapped-poster-footer">
            <div>
              <div className="wrapped-poster-col-title">
                {lang === "ru" ? "Минут" : "Minutes"}
              </div>
              <div style={{ fontSize: 22, fontWeight: 900, color: palette.accent }}>
                {totalMinutes.toLocaleString(lang === "ru" ? "ru-RU" : "en-US")}
              </div>
            </div>
            <div style={{ textAlign: "right" }}>
              <div className="wrapped-poster-col-title">
                {lang === "ru" ? "Главный жанр" : "Top Genre"}
              </div>
              <div style={{ fontSize: 18, fontWeight: 900, color: palette.accent }}>
                {data.top_genres[0]?.label || "Vessel"}
              </div>
            </div>
          </div>
        </div>
      </div>
    );
  };

  return createPortal(
    <div className="wrapped-overlay" role="dialog" aria-modal="true" aria-label={`Vessel Wrapped ${year}`}>
      <div className="wrapped-aura" style={{ background: palette.aura }} />
      <div className="wrapped-grain" />

      <div className="wrapped-topbar">
        {slides.length > 0 && (
          <div className="wrapped-progress-row">
            {slides.map((s, idx) => (
              <button
                key={s}
                type="button"
                className="wrapped-progress-seg"
                onClick={() => setSlideIdx(idx)}
                aria-label={`Slide ${idx + 1}`}
              >
                <div
                  className="wrapped-progress-fill"
                  style={{ width: idx <= slideIdx ? "100%" : "0%" }}
                />
              </button>
            ))}
          </div>
        )}
        <div className="wrapped-controls-row">
          <button
            type="button"
            className="wrapped-icon-btn"
            onClick={handleClose}
            aria-label={lang === "ru" ? "Закрыть" : "Close"}
          >
            ✕
          </button>

          {activeSlideTrack && (
            <div className="wrapped-now-pill">
              <div className={`wrapped-eq-bars${muted ? " is-muted" : ""}`}>
                <span />
                <span />
                <span />
              </div>
              <span className="wrapped-now-pill-text">
                {activeSlideTrack.title} · {activeSlideTrack.artists.join(", ")}
              </span>
            </div>
          )}

          <button
            type="button"
            className="wrapped-icon-btn"
            onClick={handleToggleMute}
            aria-label={muted ? "Unmute" : "Mute"}
            title={muted ? (lang === "ru" ? "Включить звук" : "Unmute") : (lang === "ru" ? "Без звука" : "Mute")}
          >
            {muted ? (
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
                <line x1="23" y1="9" x2="17" y2="15" />
                <line x1="17" y1="9" x2="23" y2="15" />
              </svg>
            ) : (
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" />
                <path d="M15.54 8.46a5 5 0 0 1 0 7.07" />
                <path d="M19.07 4.93a10 10 0 0 1 0 14.14" />
              </svg>
            )}
          </button>
        </div>
      </div>

      <div className="wrapped-stage">{renderSlide()}</div>

      <div className="wrapped-bottombar">
        <button
          type="button"
          className="wrapped-secondary-btn"
          onClick={goPrev}
          disabled={slideIdx === 0 || slides.length === 0}
          style={{ opacity: slideIdx === 0 || slides.length === 0 ? 0.35 : 1 }}
        >
          ← {lang === "ru" ? "Назад" : "Back"}
        </button>

        {currentSlide === "poster" && data?.eligible ? (
          <div style={{ display: "flex", gap: 10 }}>
            <button
              type="button"
              className="wrapped-secondary-btn"
              onClick={() => void handleCopyPoster()}
              disabled={exporting}
            >
              {lang === "ru" ? "Скопировать" : "Copy"}
            </button>
            <button
              type="button"
              className="wrapped-primary-btn"
              onClick={() => void handleDownloadPoster()}
              disabled={exporting}
            >
              {exporting
                ? lang === "ru"
                  ? "Создаём PNG..."
                  : "Rendering..."
                : lang === "ru"
                  ? "Сохранить PNG"
                  : "Save PNG"}
            </button>
          </div>
        ) : (
          <button
            type="button"
            className="wrapped-primary-btn"
            onClick={slideIdx + 1 >= slides.length ? handleClose : goNext}
          >
            {slideIdx + 1 >= slides.length
              ? lang === "ru"
                ? "Готово"
                : "Done"
              : lang === "ru"
                ? "Дальше →"
                : "Next →"}
          </button>
        )}
      </div>
    </div>,
    document.body,
  );
}
