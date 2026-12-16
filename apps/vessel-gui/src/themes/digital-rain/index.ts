import type { ThemeSlots } from "../types";
import { ArtistHead } from "./slots/ArtistHead";
import { Backdrop } from "./slots/Backdrop";
import { ChartEntry, ChartsHead } from "./slots/Charts";
import { EditionHead } from "./slots/EditionHead";
import { EqualizerHead, EqualizerPanel, EqualizerScale } from "./slots/Equalizer";
import { LibraryEntry, LibraryRecord, LibrarySummary } from "./slots/Library";
import { LyricsHead } from "./slots/LyricsHead";
import { RoomBill, RoomTicket } from "./slots/Room";
import { Scene } from "./slots/Scene";
import { RecentIndex, SearchCount, SearchHead } from "./slots/Search";

export const DIGITAL_RAIN_SLOTS: ThemeSlots = {
  "app.backdrop": Backdrop,
  "home.masthead": Scene,
  "charts.masthead": ChartsHead,
  "charts.entry": ChartEntry,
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
  "equalizer.scale": EqualizerScale,
  "room.bill": RoomBill,
  "room.ticket": RoomTicket,
};
