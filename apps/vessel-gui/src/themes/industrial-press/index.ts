import type { ThemeSlots } from "../types";
import { ArtistHead } from "./slots/ArtistHead";
import { ChartEntryNote, ChartsMasthead } from "./slots/Charts";
import { EditionHead } from "./slots/EditionHead";
import { EqualizerHead, EqualizerPanel, EqualizerScale } from "./slots/EqualizerHead";
import { LibraryEntry, LibraryRecord, LibrarySummary } from "./slots/Library";
import { LyricsHead } from "./slots/LyricsHead";
import { Masthead } from "./slots/Masthead";
import { PlayerSignal } from "./slots/PlayerSignal";
import { RecommendationKicker } from "./slots/RecommendationKicker";
import { RoomBill, RoomTicket } from "./slots/Room";
import { Cutout } from "./components/Cutout";
import { Wall } from "./slots/Wall";
import { RecentlyIndexed, SearchCount, SearchMasthead } from "./slots/Search";

export const INDUSTRIAL_PRESS_SLOTS: ThemeSlots = {
  "app.backdrop": Wall,
  title: Cutout,
  "home.masthead": Masthead,
  "home.recommendation": RecommendationKicker,
  "charts.masthead": ChartsMasthead,
  "charts.entry": ChartEntryNote,
  "search.masthead": SearchMasthead,
  "search.count": SearchCount,
  "search.recent": RecentlyIndexed,
  "library.summary": LibrarySummary,
  "library.entry": LibraryEntry,
  "library.record": LibraryRecord,
  "edition.head": EditionHead,
  "artist.head": ArtistHead,
  "player.signal": PlayerSignal,
  "lyrics.head": LyricsHead,
  "room.bill": RoomBill,
  "room.ticket": RoomTicket,
  "equalizer.head": EqualizerHead,
  "equalizer.panel": EqualizerPanel,
  "equalizer.scale": EqualizerScale,
};
