import type { ThemeSlots } from "../types";
import { ArtistHead } from "./slots/ArtistHead";
import { ChartDelta, ChartsHead } from "./slots/Charts";
import { EditionHead } from "./slots/EditionHead";
import { EqualizerHead, EqualizerPanel } from "./slots/Equalizer";
import { Glaze } from "./slots/Glaze";
import { LibraryEntry, LibraryRecord, LibrarySummary } from "./slots/Library";
import { LyricsHead } from "./slots/LyricsHead";
import { RoomBill } from "./slots/Room";
import { RecentIndex, SearchCount, SearchHead } from "./slots/Search";

export const SUGAR_KITTY_SLOTS: ThemeSlots = {
  "home.masthead": Glaze,
  "charts.masthead": ChartsHead,
  "charts.entry": ChartDelta,
  "search.masthead": SearchHead,
  "search.count": SearchCount,
  "search.recent": RecentIndex,
  "library.summary": LibrarySummary,
  "library.entry": LibraryEntry,
  "library.record": LibraryRecord,
  "edition.head": EditionHead,
  "artist.head": ArtistHead,
  "lyrics.head": LyricsHead,
  "equalizer.head": EqualizerHead,
  "equalizer.panel": EqualizerPanel,
  "room.bill": RoomBill,
};
