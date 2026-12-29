import { useState, useCallback, useEffect, startTransition } from "react";
import { useLibrary, useNavigation, usePlaybackState, useSession } from "../store";
import { WaveSection, type WaveAmbientInfo } from "../components/WaveSection";
import { PageAmbientBackdrop } from "../components/PageAmbientBackdrop";
import { ThemeSlot } from "../themes/ThemeSlot";
import { trackKey } from "../lib/utils";
import type { MixItem } from "../api/types";
import {
  RecommendationsBlockContent,
  ChartsSection,
  CurrentlyListeningSection,
  MixesBlockContent,
  ExploreBlockContent,
  HomeMixPageView,
} from "./home_sections";

export function Home() {
  const { playbackLoaded, player, nowPlaying } = usePlaybackState();
  const { library, playlists } = useLibrary();
  const { lang } = useSession();
  const { navigateTo } = useNavigation();
  const [selectedMix, setSelectedMix] = useState<MixItem | null>(null);
  const [waveAmbient, setWaveAmbient] = useState<WaveAmbientInfo | null>(null);
  const [belowFoldReady, setBelowFoldReady] = useState(false);

  useEffect(() => {
    let raf1 = 0;
    let raf2 = 0;
    raf1 = window.requestAnimationFrame(() => {
      raf2 = window.requestAnimationFrame(() => {
        startTransition(() => setBelowFoldReady(true));
      });
    });
    return () => {
      window.cancelAnimationFrame(raf1);
      window.cancelAnimationFrame(raf2);
    };
  }, []);

  const handleWaveAmbientChange = useCallback((info: WaveAmbientInfo) => {
    setWaveAmbient((prev) => {
      if (
        prev &&
        prev.artworkUrl === info.artworkUrl &&
        prev.palette[0] === info.palette[0] &&
        prev.palette[1] === info.palette[1]
      ) {
        return prev;
      }
      return info;
    });
  }, []);

  if (!playbackLoaded) return null;

  const nowKey = nowPlaying ? trackKey(nowPlaying) : null;
  const isLive =
    player?.status === "playing" || player?.status === "buffering";

  if (selectedMix) {
    return (
      <HomeMixPageView
        mix={selectedMix}
        onBack={() => setSelectedMix(null)}
        lang={lang}
        nowKey={nowKey}
        isLive={isLive}
      />
    );
  }

  return (
    <div className="view home-view-container">
      <PageAmbientBackdrop
        url={waveAmbient?.artworkUrl ?? null}
        fallbackColors={waveAmbient?.palette ?? null}
        className="page-ambient-home"
        disableInLight
      />
      <ThemeSlot name="home.masthead" />
      <div className="home-rows-container">
        {/* 1. Wave Section */}
        <div className="home-row-line">
          <div className="home-block-wrapper" data-block-id="wave" data-width="full">
            <WaveSection onAmbientChange={handleWaveAmbientChange} />
          </div>
        </div>

        {/* 2. Recommendations Section */}
        <div className="home-row-line">
          <div className="home-block-wrapper" data-block-id="recommendations" data-width="full">
            <RecommendationsBlockContent
              nowKey={nowKey}
              isLive={isLive}
              lang={lang}
            />
          </div>
        </div>

        {/* 3. Personal Mixes Section */}
        {(library.length > 0 || playlists.length > 0) && (
          <div className="home-row-line">
            <div className="home-block-wrapper" data-block-id="mixes" data-width="full">
              <MixesBlockContent
                lang={lang}
                onOpenMix={(mix: MixItem) => setSelectedMix(mix)}
              />
            </div>
          </div>
        )}

        {/* 4–6. Ниже первого экрана — монтируем после первого кадра без пролага при переключении вкладки */}
        {belowFoldReady && (
          <>
            {/* 4. Persistent 4-column Platform Charts — immediately after Personal Mixes */}
            <div className="home-row-line">
              <div className="home-block-wrapper" data-block-id="charts" data-width="full">
                <ChartsSection
                  nowKey={nowKey}
                  isLive={isLive}
                  lang={lang}
                />
              </div>
            </div>

            {/* 5. Weekly Popular in Vessel ("Сейчас слушают в Vessel") */}
            <div className="home-row-line">
              <div className="home-block-wrapper" data-block-id="currently-listening" data-width="full">
                <CurrentlyListeningSection
                  nowKey={nowKey}
                  isLive={isLive}
                  lang={lang}
                />
              </div>
            </div>

            {/* 6. Explore Section ("You might like") */}
            {(library.length > 0 || playlists.length > 0) && (
              <div className="home-row-line">
                <div className="home-block-wrapper" data-block-id="explore" data-width="full">
                  <ExploreBlockContent
                    nowKey={nowKey}
                    isLive={isLive}
                    navigateTo={navigateTo}
                    lang={lang}
                  />
                </div>
              </div>
            )}
          </>
        )}
        <div className="content-safe-bottom-spacer" />
      </div>
    </div>
  );
}
